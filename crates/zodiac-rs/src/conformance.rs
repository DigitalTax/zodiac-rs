//! A reusable conformance harness: every case recorded from Zod must give the same answer in Rust.
//!
//! Layout on disk (both are produced by the npm package: `cases` by you, `expected` by `recordCases`):
//! - `cases/<module>.json`: `{ "<Schema>": { "<label>": <input>, ... }, ... }`
//! - `expected/<module>.json`: the same shape, with `{"ok": ...}` or `{"fieldErrors": {...}}` as leaves.
//!
//! The dispatcher is the generated `conformance(module, schema, input)` function. A test is then:
//!
//! ```ignore
//! #[test]
//! fn rust_answers_like_zod() {
//!     let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
//!     let n = zodiac_rs::conformance::run(&dir.join("cases"), &dir.join("expected"), my_crate::generated::conformance)
//!         .unwrap();
//!     eprintln!("{n} cases match Zod");
//! }
//! ```
use serde_json::{Number, Value};
use std::path::Path;

/// Normalizes numbers so `50` and `50.0` compare equal (serde distinguishes them; JSON and JS do not).
fn normalize(v: &Value) -> Value {
    match v {
        Value::Number(n) => n
            .as_f64()
            .and_then(Number::from_f64)
            .map_or_else(|| v.clone(), Value::Number),
        Value::Array(a) => Value::Array(a.iter().map(normalize).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, x)| (k.clone(), normalize(x))).collect())
        }
        _ => v.clone(),
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Runs every case in `cases_dir` through `dispatch(module, schema, input)` and compares with `expected_dir`.
///
/// `dispatch` returns `None` for an unknown schema (reported as a failure). Numbers compare by value.
///
/// # Errors
/// Returns a report listing every differing case (Zod's answer next to Rust's), or the I/O or JSON problem
/// that stopped the run. On success returns how many cases were compared.
pub fn run(
    cases_dir: &Path,
    expected_dir: &Path,
    dispatch: impl Fn(&str, &str, &Value) -> Option<Value>,
) -> Result<usize, String> {
    let mut files: Vec<_> = std::fs::read_dir(cases_dir)
        .map_err(|e| format!("{}: {e}", cases_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut failures = Vec::new();
    let mut total = 0;
    for path in files {
        let module = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let cases = read_json(&path)?;
        let expected = read_json(&expected_dir.join(format!("{module}.json")))?;
        let schemas = cases
            .as_object()
            .ok_or_else(|| format!("{}: expected an object", path.display()))?;
        for (schema, inputs) in schemas {
            let inputs = inputs
                .as_object()
                .ok_or_else(|| format!("{module}.{schema}: expected an object"))?;
            for (label, input) in inputs {
                total += 1;
                let want = expected
                    .get(schema)
                    .and_then(|s| s.get(label))
                    .ok_or_else(|| {
                        format!("{module}.{schema}.{label}: no expected output; run recordCases")
                    })?;
                match dispatch(&module, schema, input) {
                    None => failures.push(format!(
                        "{module}.{schema}.{label}\n   schema is not generated"
                    )),
                    Some(got) if normalize(&got) != normalize(want) => {
                        failures.push(format!(
                            "{module}.{schema}.{label}\n   zod:  {want}\n   rust: {got}"
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    if failures.is_empty() {
        Ok(total)
    } else {
        Err(format!(
            "{} of {total} cases differ from Zod:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;
    use serde_json::json;

    #[test]
    fn integers_and_floats_compare_equal() {
        assert_eq!(
            normalize(&json!({"a": [50]})),
            normalize(&json!({"a": [50.0]}))
        );
        assert_ne!(normalize(&json!(1)), normalize(&json!(2)));
    }
}
