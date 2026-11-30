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

mod jsregex;

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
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

/// The own property names of `Object.prototype`: an absent key with one of these names reads as a function.
const PROTOTYPE_MEMBERS: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

const KEYWORDS: [&str; 53] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield", "union",
];

/// Names the generated code itself relies on: a schema called like them would shadow or clash with them.
const RESERVED_TYPES: [&str; 33] = [
    "Ctx",
    "Errors",
    "Issue",
    "Seg",
    "Nullish",
    "JsDate",
    "StrCheck",
    "NumCheck",
    "ArrayChecks",
    "Parser",
    "Value",
    "Regex",
    "Serialize",
    "LazyLock",
    "String",
    "Vec",
    "Option",
    "Some",
    "None",
    "Result",
    "Ok",
    "Err",
    "Box",
    "Default",
    "Clone",
    "Copy",
    "Debug",
    "PartialEq",
    "Eq",
    "Hash",
    "Send",
    "Sync",
    "Self",
];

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
    if out == "Self" {
        out.push('_');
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

/// A valid, unused field name for `key`: ASCII only, not a keyword, unique within its struct.
fn field_ident(key: &str, used: &mut BTreeSet<String>) -> String {
    let mut base = snake(key);
    if !base.chars().any(|c| c.is_ascii_alphanumeric()) {
        base = "field".into();
    } else if base.starts_with(|c: char| c.is_ascii_digit()) {
        base.insert_str(0, "f_");
    }
    let mut candidate = base.clone();
    let mut n = 2;
    while used.contains(&candidate) {
        candidate = format!("{base}_{n}");
        n += 1;
    }
    used.insert(candidate.clone());
    if ["self", "super", "crate"].contains(&candidate.as_str()) {
        format!("{candidate}_")
    } else if KEYWORDS.contains(&candidate.as_str()) {
        format!("r#{candidate}")
    } else {
        candidate
    }
}

/// `true` for a plain Rust identifier that is not a keyword (used for module and hook names).
fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && s != "_"
        && !KEYWORDS.contains(&s)
}

/// Debug-escapes text so it is safe inside a `///` comment (no raw newlines or control characters).
fn doc(s: &str) -> String {
    s.escape_debug().to_string()
}

fn opt_msg(v: &Value) -> String {
    match v.as_str() {
        Some(s) => format!("Some({s:?})"),
        None => "None".into(),
    }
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
    /// Generated type names -> where they come from, to refuse two things with one name.
    types: BTreeMap<String, String>,
    /// Counter that tells apart two nodes with the same derived name.
    seq: usize,
    /// How many `refine`/`transform`/`preprocess` wrap the node being generated: a hook sees what is below.
    effect_depth: usize,
    /// Shared definitions that some schema uses under an effect.
    observed_defs: BTreeSet<String>,
    /// Generated function names, same purpose.
    fns: BTreeMap<String, String>,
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
        if !is_ident(&module) || module != snake(&module) {
            return err(format!(
                "IR: module name `{module}` must be a lowercase Rust identifier (letters, digits, `_`; not a keyword)"
            ));
        }
        if modules.contains(&module) {
            return err(format!("IR: two modules are named `{module}`"));
        }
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
            types: BTreeMap::new(),
            seq: 0,
            effect_depth: 0,
            observed_defs: BTreeSet::new(),
            fns: BTreeMap::new(),
        }
    }

    /// A label for one node: its derived name plus a sequence number, so equal names still differ.
    fn origin(&mut self, name: &str) -> String {
        self.seq += 1;
        format!("`{name}` (node {})", self.seq)
    }

    fn claim_type(&mut self, ty: &str, origin: &str) -> Res<()> {
        if RESERVED_TYPES.contains(&ty) {
            return err(format!(
                "{origin}: the generated type name `{ty}` is reserved; rename the schema"
            ));
        }
        match self.types.insert(ty.to_string(), origin.to_string()) {
            Some(first) if first != origin => err(format!(
                "{origin}: the generated type name `{ty}` is already used by {first}; rename one of them"
            )),
            _ => Ok(()),
        }
    }

    fn claim_fn(&mut self, f: &str, origin: &str) -> Res<()> {
        match self.fns.insert(f.to_string(), origin.to_string()) {
            Some(first) if first != origin => err(format!(
                "{origin}: the generated function `{f}` is already used by {first}; rename one of them"
            )),
            _ => Ok(()),
        }
    }

    fn module(mut self, ir: &Value, hooks_path: &str) -> Res<String> {
        let ctx = format!("module {}", self.module);
        self.defs = field(ir, "defs", &ctx)?
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut observed = BTreeSet::new();
        for node in self.defs.values().chain(
            ir.get("schemas")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|s| s.get("node")),
        ) {
            find_observed(node, false, &self.defs, &mut observed);
        }
        self.observed_defs = observed;
        let mut defs: Vec<(String, Value)> = self.defs.clone().into_iter().collect();
        defs.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, node) in &defs {
            self.def(name, node)?;
        }
        let mut publics = String::new();
        let mut dispatch = String::new();
        for s in arr_of(ir, "schemas", &ctx)? {
            let name = str_of(s, "name", &ctx)?;
            let node = field(s, "node", name)?;
            if let Some(def) = self.defs.get(name) {
                if def != node {
                    return err(format!(
                        "{name}: a shared definition has the same name but another schema"
                    ));
                }
            }
            let ty = self.def(name, node)?;
            let f = snake(name);
            self.claim_fn(&format!("parse_{f}"), &format!("schema {name}"))?;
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
        let f = snake(name);
        self.claim_fn(&format!("p_{f}"), &format!("schema {name}"))?;
        let extra = usize::from(self.observed_defs.contains(name));
        self.effect_depth += extra;
        let out = self.node(node, name);
        self.effect_depth -= extra;
        let out = out?;
        self.def_types
            .insert(name.into(), Value::String(out.ty.clone()));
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
            "number" => self.number(n, name),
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
                let check = |key: &str| -> Res<String> {
                    match n.get(key) {
                        Some(c @ Value::Object(_)) => Ok(format!(
                            "Some(({:?}, {}))",
                            num_of(c, "value", name)?,
                            opt_msg(&c["message"])
                        )),
                        _ => Ok("None".into()),
                    }
                };
                Ok(Out {
                    ty: format!("Vec<{}>", item.ty),
                    expr: format!(
                        "array(ctx, v, &ArrayChecks {{ min: {}, max: {}, exact: {} }}, |ctx: &mut Ctx, v: Option<&Value>| {{ {} }})",
                        check("min")?,
                        check("max")?,
                        check("exact")?,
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

    fn number(&self, n: &Value, name: &str) -> Res<Out> {
        let mut list = Vec::new();
        for c in arr_of(n, "checks", name)? {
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
        // `.int()` is `i64` only when its own bounds make every accepted value a safe integer and no hook can see
        // a dirty value (a refine would see it truncated). Otherwise `f64`: Zod accepts 1e20 as an integer.
        let int = self.effect_depth == 0 && bounded_int(arr_of(n, "checks", name)?);
        Ok(Out {
            ty: if int { "i64" } else { "f64" }.into(),
            expr: format!(
                "{}(ctx, v, {}, &[{}])",
                if int { "int" } else { "number" },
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
                k @ ("min" | "max" | "length") => {
                    let value = num_of(c, "value", name)?;
                    match length_check(k, value, c.get("message").and_then(Value::as_str), "String", "character") {
                        Some(check) => check,
                        None => continue,
                    }
                }
                "email" => format!("StrCheck::Email({msg})"),
                "uuid" => format!("StrCheck::Uuid({msg})"),
                "regex" => {
                    let id = self.statics.len();
                    let (source, flags) = (str_of(c, "source", name)?, str_of(c, "flags", name)?);
                    let t = jsregex::translate(source, flags)
                        .map_err(|e| Error(format!("{name}: regex /{source}/{flags} is not supported: {e}")))?;
                    self.statics.push(format!(
                        "/// /{}/{flags}\n#[allow(clippy::expect_used)] // validated by zodiac-rs-codegen when generating\nstatic RE_{id}: LazyLock<Regex> = LazyLock::new(|| Regex::new({:?}).expect(\"pattern validated at generation time\"));\n",
                        doc(source),
                        t.pattern
                    ));
                    let variant = if t.utf16 { "RegexUtf16" } else { "Regex" };
                    format!("StrCheck::{variant}(&RE_{id}, {msg})")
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
        let origin = self.origin(name);
        self.claim_type(&ty, &origin)?;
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
        let origin = self.origin(name);
        self.claim_type(&ty, &origin)?;
        let obj_fn = format!("p_{}_obj", snake(name));
        self.claim_fn(&obj_fn, &origin)?;
        let mut fields = String::new();
        let mut parse = format!(
            "fn {obj_fn}(ctx: &mut Ctx, v: Option<&Value>) -> Option<{ty}> {{\n    let m = object(ctx, v)?;\n"
        );
        let mut build = Vec::new();
        let mut keys = Vec::new();
        let mut used = BTreeSet::new();
        for (i, f) in arr_of(n, "shape", name)?.iter().enumerate() {
            let key = str_of(f, "key", name)?;
            let node = field(f, "node", name)?;
            let out = self.node(node, &format!("{name}{}", pascal(key)))?;
            let ident = field_ident(key, &mut used);
            let _ = write!(fields, "    #[serde(rename = {key:?}");
            if key == "__proto__" {
                // Zod never writes an own `__proto__` key to its output.
                fields.push_str(", skip_serializing");
            } else if let Some(skip) = out.skip {
                let _ = write!(fields, ", skip_serializing_if = {skip:?}");
            }
            let _ = writeln!(fields, ")]\n    pub {ident}: {},", out.ty);
            // Zod reads `data[key]`: an absent key named like an `Object.prototype` member is a function
            // (or, for `__proto__`, an object), not `undefined`.
            let absent = if PROTOTYPE_MEMBERS.contains(&key) {
                let received = if key == "__proto__" {
                    "object"
                } else {
                    "function"
                };
                let proto = self.proto_expr(node, received, &format!("{name}.{key}"))?;
                format!("if v.is_none() {{ {proto} }} else {{ {} }}", out.expr)
            } else {
                out.expr.clone()
            };
            let _ = writeln!(
                parse,
                "    let f{i} = ctx.key({key:?}, |ctx| {{ let v = m.get({key:?}); {absent} }});"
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
            "/// `{}`, generated from the Zod schema.\n#[derive(Debug, Clone, PartialEq, Serialize)]\npub struct {ty} {{\n{fields}}}\n",
            doc(name)
        ));
        self.items.push(parse);
        Ok(Out {
            expr: format!("{obj_fn}(ctx, v)"),
            ty,
            skip: None,
        })
    }

    /// What Zod does with `Object.prototype.<key>` (a function; `received` says which) where the schema expects
    /// the field: an `Option<T>` expression that records the same issue, or an error if it cannot be reproduced.
    fn proto_expr(&self, node: &Value, received: &str, at: &str) -> Res<String> {
        let t = str_of(node, "t", at)?;
        let coerce = node.get("coerce") == Some(&Value::Bool(true));
        let invalid = |expected: &str| {
            format!(
                "{{ ctx.issue({:?}); None }}",
                format!("Expected {expected}, received {received}")
            )
        };
        Ok(match t {
            "string" if coerce => {
                return err(format!(
                    "{at}: `z.coerce.string()` on a key named like an Object.prototype member cannot be reproduced"
                ));
            }
            "boolean" if coerce => {
                return err(format!(
                    "{at}: `z.coerce.boolean()` on a key named like an Object.prototype member cannot be reproduced"
                ));
            }
            "number" if coerce => "{ ctx.issue(\"Expected number, received nan\"); None }".into(),
            "string" => invalid("string"),
            "number" => invalid("number"),
            "boolean" => invalid("boolean"),
            "object" => invalid("object"),
            "array" => invalid("array"),
            "enum" => {
                let values = str_list(field(node, "values", at)?, at, "enum values")?;
                let joined = values
                    .iter()
                    .map(|v| format!("'{v}'"))
                    .collect::<Vec<_>>()
                    .join(" | ");
                invalid(&joined)
            }
            "union" => "{ ctx.issue(\"Invalid input\"); None }".into(),
            "optional" | "nullable" | "default" => {
                self.proto_expr(field(node, "inner", at)?, received, at)?
            }
            "effects" => match str_of(node, "effect", at)? {
                "preprocess" => {
                    return err(format!(
                        "{at}: a preprocess on a key named like an Object.prototype member cannot be reproduced"
                    ));
                }
                _ => self.proto_expr(field(node, "inner", at)?, received, at)?,
            },
            "ref" => {
                let target = str_of(node, "name", at)?;
                let def = self
                    .defs
                    .get(target)
                    .ok_or_else(|| Error(format!("{at}: ref `{target}` has no definition")))?;
                self.proto_expr(def, received, at)?
            }
            other => return err(format!("{at}: node type `{other}` is not supported")),
        })
    }

    fn effects(&mut self, n: &Value, name: &str) -> Res<Out> {
        self.effect_depth += 1;
        let inner = self.node(field(n, "inner", name)?, name);
        self.effect_depth -= 1;
        let inner = inner?;
        let hook = str_of(n, "hook", name)?;
        if !is_ident(hook) {
            return err(format!(
                "{name}: the hook name `{hook}` is not a valid Rust identifier"
            ));
        }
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
                if self.overrides.get(hook).is_some_and(|o| !o.is_string()) {
                    return err(format!(
                        "{name}: the override for `{hook}` must be a string with a Rust type"
                    ));
                }
                self.hooks.push(format!(
                    "pub fn {hook}(value: {}, ctx: &mut Ctx) -> {ty}",
                    inner.ty
                ));
                // Zod aborts a transform whose input is dirty (`if (!isValid(base)) return INVALID`).
                Ok(Out {
                    expr: format!(
                        "{{ let before = ctx.count(); let r = ({})?; if ctx.count() != before {{ None }} else {{ Some(hooks::{hook}(r, ctx)) }} }}",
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
                        "{{ let pre = zodiac_rs::js::Owned::new(hooks::{hook}(v.map(zodiac_rs::js::clone_value), ctx)); let v = pre.as_ref(); {} }}",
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

/// A string length check as a `StrCheck` expression. Zod compares the length with the bound as numbers, so the
/// bound may be negative or fractional; `StrCheck` holds `usize`, so those are rewritten into the equivalent
/// check (a custom message carries the default text with the original bound). `None` means it can never fail.
fn length_check(
    kind: &str,
    value: f64,
    message: Option<&str>,
    subject: &str,
    unit: &str,
) -> Option<String> {
    let shown = zodiac_rs::js::format_number(value);
    let text = |rel: &str| format!("{subject} must contain {rel} {shown} {unit}(s)");
    let msg = |rel: &str, exact: bool| match message {
        Some(m) => format!("Some({m:?})"),
        None if exact => "None".into(),
        None => format!("Some({:?})", text(rel)),
    };
    let integral = value.fract() == 0.0 && (0.0..1e15).contains(&value);
    // `len < value`, `len > value`, `len != value` for a `usize` len.
    match kind {
        "min" if value <= 0.0 => None,
        "min" if value >= 1e15 => Some(format!(
            "StrCheck::Min(usize::MAX, {})",
            msg("at least", false)
        )),
        "max" if value >= 1e15 => None,
        "min" => Some(format!(
            "StrCheck::Min({}, {})",
            value.ceil(),
            msg("at least", integral)
        )),
        "max" if value < 0.0 => Some(format!(
            "StrCheck::Min(usize::MAX, {})",
            msg("at most", false)
        )),
        "max" => Some(format!(
            "StrCheck::Max({}, {})",
            value.floor(),
            msg("at most", integral)
        )),
        _ if integral => Some(format!(
            "StrCheck::Length({value}, {})",
            msg("exactly", true)
        )),
        _ => Some(format!(
            "StrCheck::Min(usize::MAX, {})",
            msg("exactly", false)
        )),
    }
}

/// The hook names of every `transform` in the IR documents.
fn transform_hooks(node: &Value, out: &mut BTreeSet<String>) {
    match node {
        Value::Array(items) => items.iter().for_each(|i| transform_hooks(i, out)),
        Value::Object(map) => {
            if map.get("t").and_then(Value::as_str) == Some("effects")
                && map.get("effect").and_then(Value::as_str) == Some("transform")
            {
                if let Some(h) = map.get("hook").and_then(Value::as_str) {
                    out.insert(h.to_string());
                }
            }
            map.values().for_each(|v| transform_hooks(v, out));
        }
        _ => {}
    }
}

/// Checks the overrides against the IR: every key must name a `transform` hook and every value must be a
/// string with a Rust type. [`generate`] ignores unknown overrides; the CLI calls this first.
///
/// # Errors
/// Names the first override that matches no transform (usually a typo) or is not a string.
pub fn check_overrides(irs: &[Value], options: &Options) -> Res<()> {
    let mut hooks = BTreeSet::new();
    for ir in irs {
        transform_hooks(ir, &mut hooks);
    }
    for (key, value) in &options.overrides {
        if !hooks.contains(key) {
            return err(format!(
                "overrides: `{key}` is not the name of a transform hook in the IR"
            ));
        }
        if !value.is_string() {
            return err(format!(
                "overrides: the value for `{key}` must be a string with a Rust type"
            ));
        }
    }
    Ok(())
}

/// `.int()` with a min and a max (inclusive or not) that are both safe integers: every accepted value fits `i64`.
fn bounded_int(checks: &[Value]) -> bool {
    const SAFE: f64 = 9_007_199_254_740_991.0;
    let has = |kind: &str| {
        checks
            .iter()
            .any(|c| c["kind"] == kind && c["value"].as_f64().is_some_and(|v| v.abs() <= SAFE))
    };
    checks.iter().any(|c| c["kind"] == "int") && has("min") && has("max")
}

/// Marks the shared definitions reachable under an `effects` node (their values are visible to a hook).
fn find_observed(
    node: &Value,
    observed: bool,
    defs: &Map<String, Value>,
    out: &mut BTreeSet<String>,
) {
    match node {
        Value::Array(items) => items
            .iter()
            .for_each(|i| find_observed(i, observed, defs, out)),
        Value::Object(map) => {
            let t = map.get("t").and_then(Value::as_str);
            if t == Some("ref") && observed {
                if let Some(name) = map.get("name").and_then(Value::as_str) {
                    if out.insert(name.to_string()) {
                        if let Some(def) = defs.get(name) {
                            find_observed(def, true, defs, out);
                        }
                    }
                }
            }
            let inside = observed || t == Some("effects");
            map.values()
                .for_each(|v| find_observed(v, inside, defs, out));
        }
        _ => {}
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
    fn length_bounds_follow_zod_semantics() {
        assert_eq!(length_check("min", -1.0, None, "String", "character"), None);
        assert_eq!(
            length_check("min", 2.5, None, "String", "character").as_deref(),
            Some("StrCheck::Min(3, Some(\"String must contain at least 2.5 character(s)\"))")
        );
        assert_eq!(
            length_check("max", 2.5, None, "String", "character").as_deref(),
            Some("StrCheck::Max(2, Some(\"String must contain at most 2.5 character(s)\"))")
        );
        assert_eq!(
            length_check("max", 3.0, None, "String", "character").as_deref(),
            Some("StrCheck::Max(3, None)")
        );
    }

    #[test]
    fn identifiers_are_valid_and_unique() {
        let mut used = BTreeSet::new();
        let names: Vec<String> = [
            "self", "for", "", "1st", "_", "日本", "ñ", "a-b", "a_b", "fooBar", "foo_bar", "type",
        ]
        .iter()
        .map(|k| field_ident(k, &mut used))
        .collect();
        assert_eq!(
            names,
            [
                "self_",
                "r#for",
                "field",
                "f_1st",
                "field_2",
                "field_3",
                "field_4",
                "a_b",
                "a_b_2",
                "foo_bar",
                "foo_bar_2",
                "r#type"
            ]
        );
    }
}
