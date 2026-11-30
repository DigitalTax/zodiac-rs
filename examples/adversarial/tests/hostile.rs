//! Hostile inputs on the Rust side: deep nesting, huge payloads, many keys, pathological regexes.
//!
//! Deeply nested values run in a child process (this same test binary, `deep_child`) on a 2 MiB thread, the
//! default of a Tokio worker: a stack overflow aborts the process, so the parent sees it as a crash instead of
//! dying with it. Crashes already reported are listed in `tests/known-failures/hostile.txt`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::format_push_string,
    reason = "tests"
)]
mod common;
use serde_json::{Map, Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use zodiac_rs_example_adversarial::conformance;

const DEPTH: usize = 100_000;
const STACK: usize = 2 << 20;

/// Builds `[[[ ... leaf ... ]]]` (or `{"a":{"a":...}}`) without recursion.
fn nested(depth: usize, object: bool, leaf: Value) -> Value {
    let mut v = leaf;
    for _ in 0..depth {
        v = if object {
            Value::Object(Map::from_iter([("a".to_string(), v)]))
        } else {
            Value::Array(vec![v])
        };
    }
    v
}

/// Drops a deep value without recursion (the `Drop` of `serde_json::Value` recurses).
fn flatten_drop(v: Value) {
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        match v {
            Value::Array(items) => stack.extend(items),
            Value::Object(m) => stack.extend(m.into_iter().map(|(_, x)| x)),
            _ => {}
        }
    }
}

/// Where the deep value goes: `(id, schema, wrap it in an object under this key, object nesting)`.
const DEEP: &[(&str, &str, Option<&str>, bool)] = &[
    ("control: build and drop only", "", None, false),
    ("Str (not coerced)", "Str", None, false),
    ("StrCoerce", "StrCoerce", None, false),
    ("NumCoerce", "NumCoerce", None, false),
    ("BoolCoerce", "BoolCoerce", None, false),
    ("Enum", "Enum", None, false),
    ("Union", "Union", None, false),
    ("ObjStrip unknown key", "ObjStrip", Some("zz"), true),
    ("ObjStrict unknown key", "ObjStrict", Some("zz"), true),
    ("ArrNested items", "ArrNested", None, false),
    ("PreprocessSplit", "PreprocessSplit", None, false),
    (
        "PreprocessAbsent field",
        "PreprocessAbsent",
        Some("a"),
        false,
    ),
];

/// Child side: validates one deep value and exits 0 if it returned.
#[test]
#[ignore = "run by `deeply_nested_values_do_not_crash` in a child process"]
fn deep_child() {
    let Ok(id) = std::env::var("ZODIAC_DEEP_CASE") else {
        return;
    };
    let &(_, schema, key, object) = DEEP.iter().find(|c| c.0 == id).expect("known case");
    let out = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let deep = nested(DEPTH, object, json!("1"));
            let input = match key {
                Some(k) => {
                    let mut m = Map::new();
                    m.insert("a".into(), json!("x"));
                    m.insert(k.into(), deep);
                    Value::Object(m)
                }
                None => deep,
            };
            let answer = if schema.is_empty() {
                None
            } else {
                conformance("adversarial", schema, &input)
            };
            flatten_drop(input);
            answer.map(|a| a.to_string().chars().take(200).collect::<String>())
        })
        .unwrap()
        .join()
        .unwrap();
    println!("ANSWER {out:?}");
}

#[test]
fn deeply_nested_values_do_not_crash() {
    let exe = std::env::current_exe().unwrap();
    let mut report = String::new();
    let mut fails = 0;
    for &(id, ..) in DEEP {
        let out = Command::new(&exe)
            .args(["--ignored", "--exact", "deep_child", "--nocapture"])
            .env("ZODIAC_DEEP_CASE", id)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let answer = stdout
            .lines()
            .find(|l| l.starts_with("ANSWER"))
            .unwrap_or("");
        eprintln!("deep {id}: {} {answer}", out.status);
        if !out.status.success() {
            fails += 1;
            let stderr = String::from_utf8_lossy(&out.stderr);
            let why = stderr
                .lines()
                .find(|l| l.contains("overflow"))
                .unwrap_or("crashed");
            report.push_str(&format!(
                "deep.{id}\n   zod:  (not compared: what matters is that Rust returns)\n   rust: {} on a {} KiB stack at depth {DEPTH}: {why}\n",
                out.status,
                STACK >> 10
            ));
        }
    }
    let result = if fails == 0 {
        Ok(DEEP.len())
    } else {
        Err(format!(
            "{fails} of {} cases differ from Zod:\n{report}",
            DEEP.len()
        ))
    };
    common::check(
        "deep nesting",
        result,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/known-failures/hostile.txt"),
        str::to_string,
    );
}

#[test]
fn serde_json_refuses_deep_documents_before_validation() {
    // The usual entry point (axum/actix `Json`, `serde_json::from_str`) stops at depth 128 with an error.
    let text = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    let err = serde_json::from_str::<Value>(&text).unwrap_err();
    assert!(err.to_string().contains("recursion limit"), "{err}");
    let text = format!("{}1{}", "{\"a\":".repeat(10_000), "}".repeat(10_000));
    assert!(serde_json::from_str::<Value>(&text).is_err());
}

fn timed<T>(what: &str, budget: Duration, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    eprintln!("{what}: {took:?}");
    assert!(took < budget, "{what} took {took:?} (budget {budget:?})");
    out
}

#[test]
fn huge_payloads_stay_linear() {
    let budget = Duration::from_secs(10);
    // 200k array items, every one refined (shared `Tag` schema): 200k issues on distinct paths.
    let tags: Vec<Value> = (0..200_000).map(|i| json!(format!("t {i}"))).collect();
    let out = timed("200k refined items", budget, || {
        conformance(
            "adversarial",
            "TaggedA",
            &json!({ "tag": "ok", "tags": tags }),
        )
    })
    .unwrap();
    assert_eq!(out["fieldErrors"].as_object().unwrap().len(), 200_000);
    assert_eq!(out["fieldErrors"]["tags.199999"], json!(["no spaces"]));

    // 100k unknown keys on a strict object: one issue listing them all.
    let mut m = Map::new();
    for i in 0..100_000 {
        m.insert(format!("k{i}"), json!(i));
    }
    let out = timed("100k unknown keys", budget, || {
        conformance("adversarial", "ObjStrict", &Value::Object(m))
    })
    .unwrap();
    let msg = out["fieldErrors"]["root"][0].as_str().unwrap();
    assert!(msg.starts_with("Unrecognized key(s) in object: 'k0', "));
    assert_eq!(msg.matches(", '").count(), 99_999);

    // 10 MB strings through the regex, email, uuid and datetime checks.
    let big = "a".repeat(10_000_000);
    for schema in [
        "StrEmail",
        "StrUuid",
        "DtPlain",
        "ReWord",
        "ReDotMiddle",
        "StrTrimMin",
    ] {
        let out = timed(&format!("10 MB string, {schema}"), budget, || {
            conformance("adversarial", schema, &json!(big))
        });
        assert!(out.is_some());
    }
    // 2.5M emoji: UTF-16 length is counted for every check.
    let emoji = "😀".repeat(2_500_000);
    let out = timed("2.5M emoji, StrMinMax", budget, || {
        conformance("adversarial", "StrMinMax", &json!(emoji))
    })
    .unwrap();
    assert_eq!(
        out,
        json!({"fieldErrors": {"root": ["String must contain at most 5 character(s)"]}})
    );
}

#[test]
fn many_datetimes_in_one_payload() {
    // The datetime check builds its regex on every call; this measures what that costs per item.
    let items: Vec<Value> = (0..10_000)
        .map(|_| json!("2026-11-30T10:00:00+01:00"))
        .collect();
    let out = timed("10k datetimes", Duration::from_secs(30), || {
        conformance("adversarial", "ArrDatetimes", &Value::Array(items))
    })
    .unwrap();
    assert!(out.get("ok").is_some());
}

#[test]
fn catastrophic_regex_is_linear_in_rust() {
    // /^(a+)+$/ on "aaaa…!" takes exponential time in JS (Zod would hang); Rust's regex is linear.
    let input = format!("{}!", "a".repeat(1_000_000));
    let out = timed("(a+)+ on 1M a's", Duration::from_secs(5), || {
        conformance("adversarial", "ReCatastrophic", &json!(input))
    })
    .unwrap();
    assert_eq!(out, json!({"fieldErrors": {"root": ["Invalid"]}}));
}
