//! Generated code must compile, or generation must fail: an IR the generator accepts but that yields Rust the
//! compiler rejects is a finding. Each case is generated into a throwaway crate under
//! `target/codegen-compile/` and checked with `cargo check --offline` (dependencies are built once).
//!
//! Also the other side of the contract: a missing or mistyped hook must be a compile error.
//! Divergences already reported are listed in `tests/known-failures/compile.txt`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::expect_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "tests"
)]
#[path = "../../../examples/adversarial/tests/common/mod.rs"]
mod common;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use zodiac_rs_codegen::{Options, format_rust, generate};

/// What a case must produce.
enum Expect {
    /// Either `generate` returns an error, or the code compiles.
    ErrorOrCompiles,
    /// Generation succeeds and the crate does not compile; the compiler output mentions this text.
    CompileErrorMentioning(&'static str),
}

struct Case {
    id: &'static str,
    irs: Vec<Value>,
    hooks: &'static str,
    overrides: Value,
    expect: Expect,
}

fn module(name: &str, schemas: Value) -> Value {
    json!({ "irVersion": 1, "module": name, "defs": {}, "schemas": schemas })
}

fn object(keys: &[&str], node: &Value) -> Value {
    let shape: Vec<Value> = keys
        .iter()
        .map(|k| json!({ "key": k, "node": node }))
        .collect();
    json!({ "t": "object", "unknownKeys": "strip", "shape": shape })
}

fn s() -> Value {
    json!({ "t": "string", "coerce": false, "checks": [] })
}

fn one(node: Value) -> Vec<Value> {
    vec![module("m", json!([{ "name": "S", "node": node }]))]
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

fn cases() -> Vec<Case> {
    let base = |id, irs, expect| Case {
        id,
        irs,
        hooks: "",
        overrides: json!({}),
        expect,
    };
    let mut out = vec![
        base(
            "control: a plain object compiles",
            one(object(&["a", "b"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "control: keys type, match and ref",
            one(object(&["type", "match", "ref"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object keys that are Rust keywords",
            one(object(KEYWORDS, &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key `for`",
            one(object(&["for"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key `self`",
            one(object(&["self"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key that is empty",
            one(object(&[""], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key that starts with a digit",
            one(object(&["1st"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key `_`",
            one(object(&["_"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object key that is non-ASCII",
            one(object(&["año"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object keys only non-ASCII",
            one(object(&["日本", "ñ"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object keys a-b and a_b",
            one(object(&["a-b", "a_b"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "object keys fooBar and foo_bar",
            one(object(&["fooBar", "foo_bar"], &s())),
            Expect::ErrorOrCompiles,
        ),
        base(
            "nested objects whose type names collide (b_c and bC)",
            one(object(&["b_c", "bC"], &object(&["x"], &s()))),
            Expect::ErrorOrCompiles,
        ),
        base(
            "nested object type collides with another schema",
            vec![module(
                "m",
                json!([
                    { "name": "User", "node": object(&["address"], &object(&["city"], &s())) },
                    { "name": "UserAddress", "node": object(&["zip"], &s()) },
                ]),
            )],
            Expect::ErrorOrCompiles,
        ),
        base(
            "schemas named user and User",
            vec![module(
                "m",
                json!([{ "name": "user", "node": s() }, { "name": "User", "node": s() }]),
            )],
            Expect::ErrorOrCompiles,
        ),
        base(
            "module named like a keyword",
            vec![module("type", json!([{ "name": "S", "node": s() }]))],
            Expect::ErrorOrCompiles,
        ),
        base(
            "module name with a dash",
            vec![module("my-api", json!([{ "name": "S", "node": s() }]))],
            Expect::ErrorOrCompiles,
        ),
        base(
            "two modules with the same name",
            vec![
                module("m", json!([{ "name": "A", "node": s() }])),
                module("m", json!([{ "name": "B", "node": s() }])),
            ],
            Expect::ErrorOrCompiles,
        ),
        base(
            "odd enum values",
            one(
                json!({ "t": "enum", "values": ["", "1abc", "with space", "quote\"s", "back\\slash", "日本", "x".repeat(1000), "Self", "self"] }),
            ),
            Expect::ErrorOrCompiles,
        ),
        base(
            "enum with a single value",
            one(json!({ "t": "enum", "values": ["only"] })),
            Expect::ErrorOrCompiles,
        ),
        base(
            "empty enum",
            one(json!({ "t": "enum", "values": [] })),
            Expect::ErrorOrCompiles,
        ),
        base(
            "string min(-1) (Zod accepts it)",
            one(
                json!({ "t": "string", "coerce": false, "checks": [{ "kind": "min", "value": -1, "message": null }] }),
            ),
            Expect::ErrorOrCompiles,
        ),
        base(
            "string max(2.5) (Zod accepts it)",
            one(
                json!({ "t": "string", "coerce": false, "checks": [{ "kind": "max", "value": 2.5, "message": null }] }),
            ),
            Expect::ErrorOrCompiles,
        ),
        base(
            "array min(-1)",
            one(json!({ "t": "array", "item": s(), "min": { "value": -1, "message": null } })),
            Expect::ErrorOrCompiles,
        ),
        base(
            "messages and literals with quotes, newlines and braces",
            one(json!({ "t": "string", "coerce": false, "checks": [
                { "kind": "min", "value": 1, "message": "say \"hi\"\n{0} \\ }" },
                { "kind": "startsWith", "value": "\"{}\\", "message": null }
            ] })),
            Expect::ErrorOrCompiles,
        ),
        base(
            "default value of every JSON type",
            one(object(
                &["a", "b", "c"],
                &json!({ "t": "default", "value": { "x": [1, null, "y", { "z": true }] }, "inner": s() }),
            )),
            Expect::ErrorOrCompiles,
        ),
        base(
            "a def cited by two schemas and by itself through optional",
            vec![
                json!({ "irVersion": 1, "module": "m", "defs": { "Tag": s() }, "schemas": [
                { "name": "A", "node": { "t": "ref", "name": "Tag" } },
                { "name": "B", "node": object(&["t", "u"], &json!({ "t": "optional", "inner": { "t": "ref", "name": "Tag" } })) },
            ] }),
            ],
            Expect::ErrorOrCompiles,
        ),
        base(
            "very long schema name",
            vec![module(
                "m",
                json!([{ "name": "S".repeat(2000), "node": object(&["a"], &s()) }]),
            )],
            Expect::ErrorOrCompiles,
        ),
    ];
    let refine =
        json!({ "t": "effects", "effect": "refinement", "hook": "s__refine_0", "inner": s() });
    out.push(Case {
        id: "missing hook is a compile error",
        irs: one(refine.clone()),
        hooks: "",
        overrides: json!({}),
        expect: Expect::CompileErrorMentioning("s__refine_0"),
    });
    out.push(Case {
        id: "hook with the wrong signature is a compile error",
        irs: one(refine.clone()),
        hooks: "pub fn s__refine_0(value: &i64, ctx: &mut Ctx) {}",
        overrides: json!({}),
        expect: Expect::CompileErrorMentioning("mismatched types"),
    });
    out.push(Case {
        id: "control: the right hook compiles",
        irs: one(refine),
        hooks: "pub fn s__refine_0(value: &String, ctx: &mut Ctx) {}",
        overrides: json!({}),
        expect: Expect::ErrorOrCompiles,
    });
    out.push(Case {
        id: "override to a type that does not exist is a compile error",
        irs: one(json!({ "t": "effects", "effect": "transform", "hook": "s__transform_0", "inner": s() })),
        hooks: "pub fn s__transform_0(value: String, ctx: &mut Ctx) -> NoSuchType { todo!() }",
        overrides: json!({ "s__transform_0": "NoSuchType" }),
        expect: Expect::CompileErrorMentioning("NoSuchType"),
    });
    out
}

/// Generates and checks one case. `Ok(())` when it meets its expectation, `Err(detail)` otherwise.
fn run(case: &Case, root: &Path, target: &Path) -> Result<(), String> {
    let options = Options {
        hooks_path: "crate::hooks".into(),
        overrides: case.overrides.as_object().cloned().unwrap_or_default(),
    };
    let files = match generate(&case.irs, &options) {
        Ok(files) => files,
        Err(e) => {
            return match case.expect {
                Expect::ErrorOrCompiles => Ok(()),
                Expect::CompileErrorMentioning(_) => Err(format!("generation failed: {e}")),
            };
        }
    };
    let dir = target
        .join("cases")
        .join(case.id.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src/generated")).unwrap();
    std::fs::create_dir_all(dir.join("src/hooks")).unwrap();
    let runtime = root.join("crates/zodiac-rs");
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"codegen-case\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n[workspace]\n[dependencies]\nregex = \"1\"\nserde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\nzodiac-rs = {{ path = {:?} }}\n",
            runtime.display().to_string()
        ),
    )
    .unwrap();
    std::fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub mod generated;\npub mod hooks;\n",
    )
    .unwrap();
    let mut hooks_mod = String::new();
    for ir in &case.irs {
        let m = ir["module"].as_str().unwrap_or("m");
        let _ = writeln!(hooks_mod, "pub mod {m};");
        std::fs::write(
            dir.join(format!("src/hooks/{m}.rs")),
            format!("#![allow(non_snake_case, unused)]\nuse serde_json::Value;\nuse zodiac_rs::*;\nuse crate::generated::{m}::*;\n{}\n", case.hooks),
        )
        .unwrap();
    }
    std::fs::write(dir.join("src/hooks/mod.rs"), hooks_mod).unwrap();
    for (name, code) in files {
        let code = format_rust(&code, &dir).map_err(|e| {
            let first: String =
                e.0.lines()
                    .filter(|l| l.contains("error"))
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" | ");
            format!("generated code is not valid Rust (rustfmt): {first}")
        })?;
        std::fs::write(dir.join("src/generated").join(name), code).unwrap();
    }
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["check", "--offline", "--quiet", "--message-format", "short"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", target.join("target"))
        .env_remove("RUSTFLAGS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let first_errors: String = stderr
        .lines()
        .filter(|l| l.contains("error"))
        .take(3)
        .collect::<Vec<_>>()
        .join(" | ");
    match (&case.expect, out.status.success()) {
        (Expect::ErrorOrCompiles, true) => Ok(()),
        (Expect::ErrorOrCompiles, false) => {
            Err(format!("generated code does not compile: {first_errors}"))
        }
        (Expect::CompileErrorMentioning(needle), false) if stderr.contains(needle) => Ok(()),
        (Expect::CompileErrorMentioning(needle), false) => Err(format!(
            "compile error does not mention `{needle}`: {first_errors}"
        )),
        (Expect::CompileErrorMentioning(_), true) => Err("compiled, but it must not".into()),
    }
}

#[test]
fn generated_code_compiles_or_generation_fails() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let target: PathBuf = root.join("target/codegen-compile");
    let cases = cases();
    let mut report = String::new();
    let mut fails = 0;
    for case in &cases {
        let result = run(case, &root, &target);
        eprintln!(
            "{}: {}",
            case.id,
            result.as_ref().map_or_else(Clone::clone, |()| "ok".into())
        );
        if let Err(detail) = result {
            fails += 1;
            let _ = writeln!(
                report,
                "codegen.{}\n   zod:  (IR accepted by the generator)\n   rust: {detail}",
                case.id
            );
        }
    }
    let result = if fails == 0 {
        Ok(cases.len())
    } else {
        Err(format!(
            "{fails} of {} cases differ from Zod:\n{report}",
            cases.len()
        ))
    };
    common::check(
        "codegen compile",
        result,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/known-failures/compile.txt"),
        str::to_string,
    );
}
