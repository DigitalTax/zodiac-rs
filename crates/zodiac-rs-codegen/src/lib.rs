//! Generates Rust from the JSON IR that the `@digitaltax/zodiac-rs` npm package exports from Zod schemas.
//!
//! For each IR module it produces `<module>.rs` (a struct or enum per object or enum, plus the validation
//! built on the `zodiac-rs` runtime) and a `mod.rs` that lists the modules and a `conformance` dispatcher.
//! Zod's `refine`, `transform` and `preprocess` call hand-written *hooks* in `<hooks_path>::<module>`;
//! a missing hook is a compile error.
//!
//! The IR format is documented in `docs/ir.md`.
#![warn(missing_docs)]
#![allow(
    clippy::too_many_lines,
    reason = "the generator is one match per IR node type"
)]

use serde_json::{Map, Value};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// The IR version this generator understands.
pub const IR_VERSION: u64 = 1;

/// A generation error: unsupported schema, malformed IR, I/O or rustfmt trouble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

type Res<T> = Result<T, Error>;

fn err<T>(message: impl Into<String>) -> Res<T> {
    Err(Error(message.into()))
}

/// What the generated code depends on.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Rust path of the module that holds the hooks, e.g. `crate::hooks`. The hooks of IR module `m` must
    /// be in `<hooks_path>::m`.
    pub hooks_path: String,
    /// Hook name -> Rust type returned by a `transform` that changes the type. Without an entry the
    /// transform returns the type it receives.
    pub overrides: Map<String, Value>,
}

// ---- IR access helpers ------------------------------------------------------------------------------------

fn field<'a>(v: &'a Value, key: &str, ctx: &str) -> Res<&'a Value> {
    v.get(key)
        .ok_or_else(|| Error(format!("{ctx}: missing `{key}`")))
}

fn str_of<'a>(v: &'a Value, key: &str, ctx: &str) -> Res<&'a str> {
    field(v, key, ctx)?
        .as_str()
        .ok_or_else(|| Error(format!("{ctx}: `{key}` must be a string")))
}

fn arr_of<'a>(v: &'a Value, key: &str, ctx: &str) -> Res<&'a Vec<Value>> {
    field(v, key, ctx)?
        .as_array()
        .ok_or_else(|| Error(format!("{ctx}: `{key}` must be an array")))
}

fn num_of(v: &Value, key: &str, ctx: &str) -> Res<f64> {
    field(v, key, ctx)?
        .as_f64()
        .ok_or_else(|| Error(format!("{ctx}: `{key}` must be a number")))
}

// ---- naming -----------------------------------------------------------------------------------------------

fn pascal(s: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            if upper {
                out.extend(c.to_uppercase());
            } else {
                out.push(c);
            }
            upper = false;
        } else {
            upper = true;
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'V');
    }
    out
}

fn snake(s: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            if prev_lower {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_lower = true;
        } else {
            out.push('_');
            prev_lower = false;
        }
    }
    out
}

const KEYWORDS: [&str; 12] = [
    "type", "match", "ref", "mod", "move", "fn", "impl", "loop", "self", "static", "use", "where",
];

fn field_ident(key: &str) -> String {
    let s = snake(key);
    if KEYWORDS.contains(&s.as_str()) {
        format!("r#{s}")
    } else {
        s
    }
}

fn opt_msg(v: &Value) -> String {
    match v.as_str() {
        Some(s) => format!("Some({s:?})"),
        None => "None".into(),
    }
}

/// A JS regular expression to a Rust one with the same meaning: in JS `\d`, `\w`, `\s` and `\b` are ASCII.
fn js_regex(source: &str, flags: &str) -> Res<String> {
    let mut out = String::new();
    for f in flags.chars() {
        if !"iu".contains(f) {
            return err(format!(
                "regex /{source}/{flags}: flag `{f}` is not supported"
            ));
        }
    }
    if flags.contains('i') {
        // shortcut: Rust's (?i) folds Unicode case, JS without `u` only ASCII. Fine while classes are ASCII.
        out.push_str("(?i)");
    }
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => out.push_str("[0-9]"),
            Some('D') => out.push_str("[^0-9]"),
            Some('w') => out.push_str("[0-9A-Za-z_]"),
            Some('W') => out.push_str("[^0-9A-Za-z_]"),
            Some('s') => out.push_str(
                r"[\t\n\v\f\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]",
            ),
            Some('b') => out.push_str(r"(?-u:\b)"),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    // Fail at generation time, not when the generated crate first runs.
    regex::Regex::new(&out).map_err(|e| {
        Error(format!(
            "regex /{source}/{flags} has no Rust equivalent: {e}"
        ))
    })?;
    Ok(out)
}

/// What a node produces: its Rust type, an `Option<type>` expression (with `ctx` and `v` in scope) and when
/// it is not serialized (so the output matches Zod: an absent optional field does not appear).
struct Out {
    ty: String,
    expr: String,
    skip: Option<&'static str>,
}

struct Generator<'a> {
    module: String,
    overrides: &'a Map<String, Value>,
    items: Vec<String>,
    statics: Vec<String>,
    hooks: Vec<String>,
    defs: Map<String, Value>,
    def_types: Map<String, Value>,
}

/// Generates the files for a set of IR documents.
///
/// Returns `(file name, contents)` pairs: one `<module>.rs` per IR plus `mod.rs`. The contents are not
/// formatted; run them through [`format_rust`].
///
/// # Errors
/// Fails on a malformed or unsupported IR (with the schema path in the message) or on an
/// unsupported regular expression.
pub fn generate(irs: &[Value], options: &Options) -> Res<Vec<(String, String)>> {
    let mut files = Vec::new();
    let mut modules = Vec::new();
    for ir in irs {
        let version = field(ir, "irVersion", "IR")?.as_u64();
        if version != Some(IR_VERSION) {
            return err(format!(
                "IR: irVersion {version:?} is not supported, expected {IR_VERSION}"
            ));
        }
        let module = str_of(ir, "module", "IR")?.to_string();
        let code = Generator::new(&module, options).module(ir, &options.hooks_path)?;
        files.push((format!("{module}.rs"), code));
        modules.push(module);
    }
    let mut mod_rs = String::from("// @generated by zodiac-rs-codegen. Do not edit.\n");
    for m in &modules {
        let _ = writeln!(mod_rs, "pub mod {m};");
    }
    mod_rs.push_str(
        "\n/// Validates `input` with schema `module.schema` and returns `{\"ok\"}` or `{\"fieldErrors\"}` (conformance tests).\n#[must_use]\npub fn conformance(module: &str, schema: &str, input: &serde_json::Value) -> Option<serde_json::Value> {\n    match module {\n",
    );
    for m in &modules {
        let _ = writeln!(mod_rs, "        {m:?} => {m}::conformance(schema, input),");
    }
    mod_rs.push_str("        _ => None,\n    }\n}\n");
    files.push(("mod.rs".into(), mod_rs));
    Ok(files)
}

/// Formats Rust source with `rustfmt` (edition 2024), using the `rustfmt.toml` found from `config_dir`.
///
/// # Errors
/// Fails if `rustfmt` cannot be run or rejects the code.
pub fn format_rust(code: &str, config_dir: &Path) -> Res<String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .current_dir(config_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error(format!("cannot run rustfmt: {e}")))?;
    child
        .stdin
        .take()
        .ok_or_else(|| Error("rustfmt has no stdin".into()))?
        .write_all(code.as_bytes())
        .map_err(|e| Error(format!("rustfmt: {e}")))?;
    let output = child
        .wait_with_output()
        .map_err(|e| Error(format!("rustfmt: {e}")))?;
    if !output.status.success() {
        return err(format!(
            "rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| Error(format!("rustfmt: {e}")))
}

impl<'a> Generator<'a> {
    fn new(module: &str, options: &'a Options) -> Self {
        Self {
            module: module.into(),
            overrides: &options.overrides,
            items: vec![],
            statics: vec![],
            hooks: vec![],
            defs: Map::new(),
            def_types: Map::new(),
        }
    }

    fn module(mut self, ir: &Value, hooks_path: &str) -> Res<String> {
        let ctx = format!("module {}", self.module);
        self.defs = field(ir, "defs", &ctx)?
            .as_object()
            .cloned()
            .unwrap_or_default();
        let defs: Vec<(String, Value)> = self.defs.clone().into_iter().collect();
        for (name, node) in &defs {
            self.def(name, node)?;
        }
        let mut publics = String::new();
        let mut dispatch = String::new();
        for s in arr_of(ir, "schemas", &ctx)? {
            let name = str_of(s, "name", &ctx)?;
            let ty = self.def(name, field(s, "node", name)?)?;
            let f = snake(name);
            let _ = writeln!(
                publics,
                "/// Validates a `{name}` like `{name}.safeParse` in Node.\npub fn parse_{f}(input: &Value) -> Result<{ty}, Errors> {{\n    let mut ctx = Ctx::new();\n    let out = p_{f}(&mut ctx, Some(input));\n    ctx.finish(out)\n}}\n"
            );
            let _ = writeln!(
                dispatch,
                "        {name:?} => Some(outcome(parse_{f}(input))),"
            );
        }
        let mut code = format!(
            "// @generated by zodiac-rs-codegen from the `{m}` IR. Do not edit: change the Zod schema and regenerate.\n//\n// Hooks that `{hooks_path}::{m}` must define:\n",
            m = self.module
        );
        for h in &self.hooks {
            let _ = writeln!(code, "//   {h}");
        }
        let _ = write!(
            code,
            "#![allow(clippy::all, clippy::pedantic, clippy::unwrap_used, clippy::expect_used, clippy::panic, unused_variables, unused_imports, missing_docs)]\nuse {hooks_path}::{m} as hooks;\nuse regex::Regex;\nuse serde::Serialize;\nuse serde_json::Value;\nuse std::sync::LazyLock;\nuse zodiac_rs::*;\n\n",
            m = self.module
        );
        for s in &self.statics {
            code.push_str(s);
        }
        for item in &self.items {
            code.push_str(item);
            code.push('\n');
        }
        code.push_str(&publics);
        let _ = writeln!(
            code,
            "/// Dispatches to the `parse_*` function of `schema`; `None` if it is unknown.\npub fn conformance(schema: &str, input: &Value) -> Option<Value> {{\n    match schema {{\n{dispatch}        _ => None,\n    }}\n}}"
        );
        Ok(code)
    }

    /// A named schema: generates `p_<name>` and returns its type. Each one is generated once.
    fn def(&mut self, name: &str, node: &Value) -> Res<String> {
        if let Some(ty) = self.def_types.get(name).and_then(Value::as_str) {
            return Ok(ty.to_string());
        }
        let out = self.node(node, name)?;
        self.def_types
            .insert(name.into(), Value::String(out.ty.clone()));
        let f = snake(name);
        self.items.push(format!(
            "fn p_{f}(ctx: &mut Ctx, v: Option<&Value>) -> Option<{ty}> {{\n    {expr}\n}}\n",
            ty = out.ty,
            expr = out.expr
        ));
        Ok(out.ty)
    }

    fn node(&mut self, n: &Value, name: &str) -> Res<Out> {
        let t = str_of(n, "t", name)?;
        match t {
            "string" => self.string(n, name),
            "number" => Self::number(n, name),
            "boolean" => Ok(Out {
                ty: "bool".into(),
                expr: format!("boolean(ctx, v, {})", field(n, "coerce", name)?),
                skip: None,
            }),
            "enum" => {
                let values = str_list(field(n, "values", name)?, name, "enum values")?;
                let ty = self.enum_type(name, &values)?;
                let variants: Vec<String> = values
                    .iter()
                    .map(|x| format!("{ty}::{}", pascal(x)))
                    .collect();
                Ok(Out {
                    expr: format!(
                        "enumeration(ctx, v, &{values:?}).map(|i| [{}][i])",
                        variants.join(", ")
                    ),
                    ty,
                    skip: None,
                })
            }
            "union" => {
                let mut values = Vec::new();
                for o in arr_of(n, "options", name)? {
                    match (
                        o.get("t").and_then(Value::as_str),
                        o.get("value").and_then(Value::as_str),
                    ) {
                        (Some("literal"), Some(s)) => values.push(s),
                        _ => {
                            return err(format!(
                                "{name}: only unions of string literals are supported"
                            ));
                        }
                    }
                }
                let ty = self.enum_type(name, &values)?;
                let opts: Vec<String> = values
                    .iter()
                    .map(|x| format!("&|ctx: &mut Ctx, v: Option<&Value>| literal(ctx, v, &serde_json::json!({x:?})).map(|()| {ty}::{})", pascal(x)))
                    .collect();
                Ok(Out {
                    expr: format!("union(ctx, v, &[{}])", opts.join(", ")),
                    ty,
                    skip: None,
                })
            }
            "object" => self.object(n, name),
            "array" => {
                let item = self.node(field(n, "item", name)?, &format!("{name}Item"))?;
                let check = |c: Option<&Value>| match c {
                    Some(c @ Value::Object(_)) => {
                        format!("Some(({}, {}))", c["value"], opt_msg(&c["message"]))
                    }
                    _ => "None".into(),
                };
                Ok(Out {
                    ty: format!("Vec<{}>", item.ty),
                    expr: format!(
                        "array(ctx, v, &ArrayChecks {{ min: {}, max: {}, exact: {} }}, |ctx: &mut Ctx, v: Option<&Value>| {{ {} }})",
                        check(n.get("min")),
                        check(n.get("max")),
                        check(n.get("exact")),
                        item.expr
                    ),
                    skip: None,
                })
            }
            "optional" | "nullable" => {
                let other = if t == "optional" {
                    "nullable"
                } else {
                    "optional"
                };
                let inner_node = field(n, "inner", name)?;
                if inner_node.get("t").and_then(Value::as_str) == Some(other) {
                    let inner = self.node(field(inner_node, "inner", name)?, name)?;
                    return Ok(Out {
                        ty: format!("Nullish<{}>", inner.ty),
                        expr: format!(
                            "match v {{ None => Some(Nullish::Absent), Some(Value::Null) => Some(Nullish::Null), Some(_) => ({}).map(Nullish::Value) }}",
                            inner.expr
                        ),
                        skip: Some("Nullish::is_absent"),
                    });
                }
                let inner = self.node(inner_node, name)?;
                Ok(if t == "optional" {
                    Out {
                        ty: format!("Option<{}>", inner.ty),
                        expr: format!(
                            "match v {{ None => Some(None), Some(_) => ({}).map(Some) }}",
                            inner.expr
                        ),
                        skip: Some("Option::is_none"),
                    }
                } else {
                    Out {
                        ty: format!("Option<{}>", inner.ty),
                        expr: format!(
                            "match v {{ Some(Value::Null) => Some(None), _ => ({}).map(Some) }}",
                            inner.expr
                        ),
                        skip: None,
                    }
                })
            }
            "default" => {
                let inner = self.node(field(n, "inner", name)?, name)?;
                Ok(Out {
                    ty: inner.ty,
                    expr: format!(
                        "{{ let d = serde_json::json!({}); let v: Option<&Value> = Some(v.unwrap_or(&d)); {} }}",
                        field(n, "value", name)?,
                        inner.expr
                    ),
                    skip: None,
                })
            }
            "effects" => self.effects(n, name),
            "ref" => {
                let target = str_of(n, "name", name)?;
                let node =
                    self.defs.get(target).cloned().ok_or_else(|| {
                        Error(format!("{name}: ref `{target}` has no definition"))
                    })?;
                let ty = self.def(target, &node)?;
                Ok(Out {
                    ty,
                    expr: format!("p_{}(ctx, v)", snake(target)),
                    skip: None,
                })
            }
            other => err(format!("{name}: node type `{other}` is not supported")),
        }
    }

    fn number(n: &Value, name: &str) -> Res<Out> {
        let checks = arr_of(n, "checks", name)?;
        let is_int = checks.iter().any(|c| c["kind"] == "int");
        let mut list = Vec::new();
        for c in checks {
            list.push(match str_of(c, "kind", name)? {
                "int" => format!("NumCheck::Int({})", opt_msg(&c["message"])),
                "finite" => format!("NumCheck::Finite({})", opt_msg(&c["message"])),
                k @ ("min" | "max") => format!(
                    "NumCheck::{}{{ value: {:?}, inclusive: {}, message: {} }}",
                    if k == "min" { "Min" } else { "Max" },
                    num_of(c, "value", name)?,
                    field(c, "inclusive", name)?,
                    opt_msg(&c["message"])
                ),
                k => return err(format!("{name}: number check `{k}` is not supported")),
            });
        }
        Ok(Out {
            ty: if is_int { "i64" } else { "f64" }.into(),
            expr: format!(
                "{}(ctx, v, {}, &[{}])",
                if is_int { "int" } else { "number" },
                field(n, "coerce", name)?,
                list.join(", ")
            ),
            skip: None,
        })
    }

    fn string(&mut self, n: &Value, name: &str) -> Res<Out> {
        let mut list = Vec::new();
        for c in arr_of(n, "checks", name)? {
            let msg = opt_msg(&c["message"]);
            list.push(match str_of(c, "kind", name)? {
                "min" => format!("StrCheck::Min({}, {msg})", field(c, "value", name)?),
                "max" => format!("StrCheck::Max({}, {msg})", field(c, "value", name)?),
                "length" => format!("StrCheck::Length({}, {msg})", field(c, "value", name)?),
                "email" => format!("StrCheck::Email({msg})"),
                "uuid" => format!("StrCheck::Uuid({msg})"),
                "regex" => {
                    let id = self.statics.len();
                    let (source, flags) = (str_of(c, "source", name)?, str_of(c, "flags", name)?);
                    let re = js_regex(source, flags)?;
                    self.statics.push(format!(
                        "/// /{source}/{flags}\n#[allow(clippy::expect_used)] // validated by zodiac-rs-codegen when generating\nstatic RE_{id}: LazyLock<Regex> = LazyLock::new(|| Regex::new({re:?}).expect(\"pattern validated at generation time\"));\n"
                    ));
                    format!("StrCheck::Regex(&RE_{id}, {msg})")
                }
                "datetime" => format!(
                    "StrCheck::Datetime {{ offset: {}, local: {}, precision: {}, message: {msg} }}",
                    field(c, "offset", name)?,
                    field(c, "local", name)?,
                    c["precision"].as_u64().map_or("None".into(), |p| format!("Some({p})"))
                ),
                "startsWith" => format!("StrCheck::StartsWith({:?}, {msg})", str_of(c, "value", name)?),
                "endsWith" => format!("StrCheck::EndsWith({:?}, {msg})", str_of(c, "value", name)?),
                "trim" => "StrCheck::Trim".into(),
                "toLowerCase" => "StrCheck::ToLowerCase".into(),
                "toUpperCase" => "StrCheck::ToUpperCase".into(),
                k => return err(format!("{name}: string check `{k}` is not supported")),
            });
        }
        Ok(Out {
            ty: "String".into(),
            expr: format!(
                "string(ctx, v, {}, &[{}])",
                field(n, "coerce", name)?,
                list.join(", ")
            ),
            skip: None,
        })
    }

    fn enum_type(&mut self, name: &str, values: &[&str]) -> Res<String> {
        let ty = pascal(name);
        let variants: Vec<String> = values.iter().map(|v| pascal(v)).collect();
        for (i, v) in variants.iter().enumerate() {
            if variants[..i].contains(v) {
                return err(format!(
                    "{name}: two enum values map to the Rust variant `{v}`"
                ));
            }
        }
        let mut def = format!(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]\npub enum {ty} {{\n"
        );
        for (v, variant) in values.iter().zip(&variants) {
            let _ = writeln!(def, "    #[serde(rename = {v:?})]\n    {variant},");
        }
        def.push_str("}\n");
        let _ = writeln!(
            def,
            "\nimpl {ty} {{\n    /// The value as written in the schema.\n    pub fn as_str(self) -> &'static str {{\n        match self {{"
        );
        for (v, variant) in values.iter().zip(&variants) {
            let _ = writeln!(def, "            Self::{variant} => {v:?},");
        }
        def.push_str("        }\n    }\n}\n");
        self.items.push(def);
        Ok(ty)
    }

    fn object(&mut self, n: &Value, name: &str) -> Res<Out> {
        let ty = pascal(name);
        let mut fields = String::new();
        let mut parse = format!(
            "fn p_{}_obj(ctx: &mut Ctx, v: Option<&Value>) -> Option<{ty}> {{\n    let m = object(ctx, v)?;\n",
            snake(name)
        );
        let mut build = Vec::new();
        let mut keys = Vec::new();
        for (i, f) in arr_of(n, "shape", name)?.iter().enumerate() {
            let key = str_of(f, "key", name)?;
            let out = self.node(field(f, "node", name)?, &format!("{name}{}", pascal(key)))?;
            let ident = field_ident(key);
            let _ = write!(fields, "    #[serde(rename = {key:?}");
            if let Some(skip) = out.skip {
                let _ = write!(fields, ", skip_serializing_if = {skip:?}");
            }
            let _ = writeln!(fields, ")]\n    pub {ident}: {},", out.ty);
            let _ = writeln!(
                parse,
                "    let f{i} = ctx.key({key:?}, |ctx| {{ let v = m.get({key:?}); {} }});",
                out.expr
            );
            build.push(format!("{ident}: f{i}?"));
            keys.push(key);
        }
        match str_of(n, "unknownKeys", name)? {
            "strip" => {}
            "strict" => {
                let _ = writeln!(parse, "    strict(ctx, m, &{keys:?});");
            }
            other => return err(format!("{name}: unknownKeys `{other}` is not supported")),
        }
        let _ = writeln!(parse, "    Some({ty} {{ {} }})\n}}", build.join(", "));
        self.items.push(format!(
            "/// `{name}`, generated from the Zod schema.\n#[derive(Debug, Clone, PartialEq, Serialize)]\npub struct {ty} {{\n{fields}}}\n"
        ));
        self.items.push(parse);
        Ok(Out {
            expr: format!("p_{}_obj(ctx, v)", snake(name)),
            ty,
            skip: None,
        })
    }

    fn effects(&mut self, n: &Value, name: &str) -> Res<Out> {
        let inner = self.node(field(n, "inner", name)?, name)?;
        let hook = str_of(n, "hook", name)?;
        match str_of(n, "effect", name)? {
            "refinement" => {
                self.hooks.push(format!(
                    "pub fn {hook}(value: &{}, ctx: &mut Ctx)",
                    inner.ty
                ));
                Ok(Out {
                    expr: format!(
                        "{{ let r = ({})?; hooks::{hook}(&r, ctx); Some(r) }}",
                        inner.expr
                    ),
                    ty: inner.ty,
                    skip: inner.skip,
                })
            }
            "transform" => {
                let out_ty = self
                    .overrides
                    .get(hook)
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let same = out_ty.is_none();
                let ty = out_ty.unwrap_or_else(|| inner.ty.clone());
                self.hooks.push(format!(
                    "pub fn {hook}(value: {}, ctx: &mut Ctx) -> {ty}",
                    inner.ty
                ));
                // Zod does not transform a "dirty" value: it returns it as is (if the type changes, it aborts).
                let dirty = if same { "Some(r)" } else { "None" };
                Ok(Out {
                    expr: format!(
                        "{{ let before = ctx.count(); let r = ({})?; if ctx.count() != before {{ {dirty} }} else {{ Some(hooks::{hook}(r, ctx)) }} }}",
                        inner.expr
                    ),
                    ty,
                    skip: if same { inner.skip } else { None },
                })
            }
            "preprocess" => {
                self.hooks.push(format!(
                    "pub fn {hook}(value: Option<Value>, ctx: &mut Ctx) -> Option<Value>"
                ));
                Ok(Out {
                    expr: format!(
                        "{{ let pre = hooks::{hook}(v.cloned(), ctx); let v = pre.as_ref(); {} }}",
                        inner.expr
                    ),
                    ty: inner.ty,
                    skip: inner.skip,
                })
            }
            other => err(format!("{name}: effect `{other}` is not supported")),
        }
    }
}

fn str_list<'a>(v: &'a Value, name: &str, what: &str) -> Res<Vec<&'a str>> {
    v.as_array()
        .ok_or_else(|| Error(format!("{name}: {what} must be an array")))?
        .iter()
        .map(|x| {
            x.as_str()
                .ok_or_else(|| Error(format!("{name}: {what} must be strings")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_ascii_like_js() {
        assert_eq!(
            js_regex(r"^[A-Z0-9]{1,10}$", "u").unwrap(),
            r"^[A-Z0-9]{1,10}$"
        );
        assert_eq!(js_regex(r"^\d+\.\d$", "").unwrap(), r"^[0-9]+\.[0-9]$");
        assert_eq!(js_regex(r"\\d", "").unwrap(), r"\\d");
        assert!(js_regex("a", "g").is_err());
        assert!(js_regex("(?=a)", "").is_err());
    }
}
