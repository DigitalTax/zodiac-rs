//! Adversarial IR for `generate`: every malformed or unsupported input must be an `Err` naming what is wrong,
//! never a panic and never silently different code.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::needless_pass_by_value,
    reason = "tests"
)]
use serde_json::{Map, Value, json};
use zodiac_rs_codegen::{Error, Options, generate};

fn opts() -> Options {
    Options {
        hooks_path: "crate::hooks".into(),
        overrides: Map::new(),
    }
}

fn ir(node: Value) -> Value {
    json!({ "irVersion": 1, "module": "m", "defs": {}, "schemas": [{ "name": "S", "node": node }] })
}

fn gen_err(ir: &Value) -> String {
    match generate(std::slice::from_ref(ir), &opts()) {
        Ok(_) => panic!("expected an error for {ir}"),
        Err(Error(e)) => e,
    }
}

fn string_re(source: &str, flags: &str) -> Value {
    ir(
        json!({ "t": "string", "coerce": false, "checks": [{ "kind": "regex", "source": source, "flags": flags, "message": null }] }),
    )
}

#[test]
fn ir_version_other_than_1_is_refused() {
    for v in [
        json!(2),
        json!(0),
        json!("1"),
        json!(1.5),
        json!(null),
        json!(-1),
    ] {
        let mut doc = ir(json!({ "t": "boolean", "coerce": false }));
        doc["irVersion"] = v.clone();
        assert!(gen_err(&doc).contains("irVersion"), "irVersion {v}");
    }
    let mut doc = ir(json!({ "t": "boolean", "coerce": false }));
    doc.as_object_mut().unwrap().remove("irVersion");
    assert!(gen_err(&doc).contains("irVersion"));
}

#[test]
fn malformed_documents_are_errors() {
    for doc in [
        json!({ "irVersion": 1 }),
        json!({ "irVersion": 1, "module": "m" }),
        json!({ "irVersion": 1, "module": 3, "defs": {}, "schemas": [] }),
        json!({ "irVersion": 1, "module": "m", "defs": {}, "schemas": {} }),
        json!({ "irVersion": 1, "module": "m", "defs": {}, "schemas": [{ "name": "S" }] }),
        json!({ "irVersion": 1, "module": "m", "defs": {}, "schemas": [{ "node": { "t": "boolean", "coerce": false } }] }),
    ] {
        gen_err(&doc);
    }
}

#[test]
fn unsupported_nodes_name_the_schema() {
    for (node, needle) in [
        (json!({ "t": "date" }), "date"),
        (json!({ "t": "literal", "value": "a" }), "literal"),
        (
            json!({ "t": "union", "options": [{ "t": "literal", "value": 1 }] }),
            "string literals",
        ),
        (
            json!({ "t": "union", "options": [{ "t": "string", "coerce": false, "checks": [] }] }),
            "string literals",
        ),
        (
            json!({ "t": "object", "unknownKeys": "passthrough", "shape": [] }),
            "passthrough",
        ),
        (
            json!({ "t": "string", "coerce": false, "checks": [{ "kind": "url", "message": null }] }),
            "url",
        ),
        (
            json!({ "t": "number", "coerce": false, "checks": [{ "kind": "multipleOf", "value": 2, "message": null }] }),
            "multipleOf",
        ),
        (
            json!({ "t": "effects", "effect": "pipe", "hook": "h", "inner": { "t": "boolean", "coerce": false } }),
            "pipe",
        ),
        (json!({ "t": "ref", "name": "Nope" }), "Nope"),
        (json!({ "t": "string", "checks": [] }), "coerce"),
        (
            json!({ "t": "number", "coerce": false, "checks": "int" }),
            "checks",
        ),
    ] {
        let e = gen_err(&ir(node.clone()));
        assert!(e.contains(needle), "{node}: {e}");
        assert!(e.contains('S'), "the message names the schema: {e}");
    }
}

#[test]
fn enum_values_that_collide_as_rust_variants_are_errors() {
    for values in [
        json!(["a-b", "a_b"]),
        json!(["a", "A"]),
        json!(["", "V"]),
        json!(["ñ", "ü"]),
        json!(["1abc", "V1abc"]),
    ] {
        let e = gen_err(&ir(json!({ "t": "enum", "values": values })));
        assert!(e.contains("variant"), "{values}: {e}");
    }
}

#[test]
fn regex_flags_and_untranslatable_patterns_fail_generation() {
    for flags in ["g", "m", "s", "y", "d", "v"] {
        let e = gen_err(&string_re("a", flags));
        assert!(e.contains(&format!("/a/{flags}")), "{e}");
    }
    // Valid in JS (Annex B or ES2018), rejected by the regex crate: generation must fail, naming the pattern.
    for source in [
        r"(?=a)",
        r"(?<=a)b",
        r"(a)\1",
        r"[\b]",
        r"\0",
        r"\cJ",
        r"a{",
        r"[^]",
        r"[[]",
        r"\k<n>",
        r"(?<n>a)\k<n>",
    ] {
        let e = gen_err(&string_re(source, ""));
        assert!(e.contains(source), "{source}: {e}");
    }
}

#[test]
fn generation_is_deterministic() {
    let doc = json!({
        "irVersion": 1, "module": "m",
        "defs": { "B": { "t": "enum", "values": ["x"] }, "A": { "t": "string", "coerce": false, "checks": [] } },
        "schemas": [{ "name": "S", "node": { "t": "object", "unknownKeys": "strip", "shape": [
            { "key": "a", "node": { "t": "ref", "name": "A" } }, { "key": "b", "node": { "t": "ref", "name": "B" } }
        ] } }]
    });
    let a = generate(std::slice::from_ref(&doc), &opts()).unwrap();
    let b = generate(std::slice::from_ref(&doc), &opts()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn an_override_for_an_unknown_hook_changes_nothing() {
    // Contract question: should it be an error (likely a typo)? At least it must not alter the code.
    let doc = ir(
        json!({ "t": "effects", "effect": "transform", "hook": "s__transform_0", "inner": { "t": "boolean", "coerce": false } }),
    );
    let plain = generate(std::slice::from_ref(&doc), &opts()).unwrap();
    let mut o = opts();
    o.overrides.insert("s__transfrom_0".into(), json!("i64"));
    o.overrides.insert("not_a_hook".into(), json!(42));
    assert_eq!(generate(std::slice::from_ref(&doc), &o).unwrap(), plain);
}

/// A tiny seeded PRNG (xorshift) so the mutation fuzz is reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap()
    }
}

fn mutate(v: &mut Value, rng: &mut Rng) {
    let junk = [
        json!(null),
        json!(-1),
        json!(1.5),
        json!(""),
        json!("\u{0}"),
        json!([]),
        json!({}),
        json!(true),
        json!("r#type"),
        json!(u64::MAX),
    ];
    match v {
        Value::Object(m) if !m.is_empty() => {
            let keys: Vec<String> = m.keys().cloned().collect();
            let k = &keys[rng.below(keys.len())];
            match rng.below(4) {
                0 => {
                    m.remove(k);
                }
                1 => {
                    m.insert(k.clone(), junk[rng.below(junk.len())].clone());
                }
                _ => mutate(m.get_mut(k).unwrap(), rng),
            }
        }
        Value::Array(a) if !a.is_empty() => {
            let i = rng.below(a.len());
            if rng.below(4) == 0 {
                a[i] = junk[rng.below(junk.len())].clone();
            } else {
                mutate(&mut a[i], rng);
            }
        }
        _ => *v = junk[rng.below(junk.len())].clone(),
    }
}

#[test]
fn mutated_ir_never_panics() {
    let base: Value = serde_json::from_str(include_str!(
        "../../../examples/adversarial/ir/adversarial.json"
    ))
    .unwrap();
    let mut rng = Rng(0x5eed_2026_1130);
    let iterations: usize = std::env::var("FUZZ_ITERATIONS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    for i in 0..iterations {
        let mut doc = base.clone();
        for _ in 0..=rng.below(3) {
            mutate(&mut doc, &mut rng);
        }
        let result = std::panic::catch_unwind(|| generate(std::slice::from_ref(&doc), &opts()));
        assert!(result.is_ok(), "iteration {i}: generate panicked");
    }
}

/// `int` + `min` + `max` within ±(2^53−1), with no hook above it (directly or through a `ref`): `i64`, else `f64`.
mod bounded_int {
    use super::{generate, opts};
    use serde_json::{Value, json};

    const SAFE: f64 = 9_007_199_254_740_991.0;

    fn num(checks: &[Value]) -> Value {
        json!({ "t": "number", "coerce": false, "checks": checks })
    }
    fn int() -> Value {
        json!({ "kind": "int", "message": null })
    }
    fn min(v: f64, inclusive: bool) -> Value {
        json!({ "kind": "min", "value": v, "inclusive": inclusive, "message": null })
    }
    fn max(v: f64, inclusive: bool) -> Value {
        json!({ "kind": "max", "value": v, "inclusive": inclusive, "message": null })
    }
    fn bounded() -> Value {
        num(&[int(), min(-5.0, true), max(5.0, true)])
    }
    fn effects(effect: &str, hook: &str, inner: Value) -> Value {
        json!({ "t": "effects", "effect": effect, "hook": hook, "inner": inner })
    }
    fn obj(field: Value) -> Value {
        json!({ "t": "object", "unknownKeys": "strip", "shape": [{ "key": "n", "node": field }] })
    }

    /// The return type of `parse_s` and the type of field `n` (when `S` is an object).
    fn types(defs: Value, node: Value) -> (String, String) {
        let doc = json!({ "irVersion": 1, "module": "m", "defs": defs, "schemas": [{ "name": "S", "node": node }] });
        let code = &generate(std::slice::from_ref(&doc), &opts()).unwrap()[0].1;
        let ret = code
            .split("pub fn parse_s(input: &Value) -> Result<")
            .nth(1)
            .and_then(|r| r.split(", Errors>").next())
            .unwrap_or_default()
            .to_string();
        let field = code
            .split("pub n: ")
            .nth(1)
            .and_then(|r| r.split(',').next())
            .unwrap_or_default()
            .to_string();
        (ret, field)
    }

    #[test]
    fn plain_numbers() {
        let cases = [
            (
                "inclusive bounds",
                num(&[int(), min(-5.0, true), max(5.0, true)]),
                "i64",
            ),
            (
                "exclusive bounds",
                num(&[int(), min(-5.0, false), max(5.0, false)]),
                "i64",
            ),
            (
                "fractional bounds",
                num(&[int(), min(-0.5, false), max(10.5, false)]),
                "i64",
            ),
            (
                "bounds before int",
                num(&[min(0.0, true), max(9.0, true), int()]),
                "i64",
            ),
            (
                "exactly ±(2^53−1)",
                num(&[int(), min(-SAFE, true), max(SAFE, true)]),
                "i64",
            ),
            (
                "max 2^53",
                num(&[int(), min(0.0, true), max(SAFE + 1.0, true)]),
                "f64",
            ),
            (
                "min −2^53",
                num(&[int(), min(-SAFE - 1.0, true), max(0.0, true)]),
                "f64",
            ),
            (
                "exclusive ±2^53",
                num(&[int(), min(-SAFE - 1.0, false), max(SAFE + 1.0, false)]),
                "f64",
            ),
            (
                "1e20 bound",
                num(&[int(), min(0.0, true), max(1e20, true)]),
                "f64",
            ),
            ("min only", num(&[int(), min(0.0, true)]), "f64"),
            ("max only", num(&[int(), max(0.0, true)]), "f64"),
            ("no int", num(&[min(0.0, true), max(9.0, true)]), "f64"),
            ("int only", num(&[int()]), "f64"),
            (
                "two mins, no max",
                num(&[int(), min(0.0, true), min(1.0, true)]),
                "f64",
            ),
        ];
        for (what, node, ty) in cases {
            assert_eq!(types(json!({}), node).0, ty, "{what}");
        }
        let coerced = json!({ "t": "number", "coerce": true, "checks": [int(), min(-5.0, true), max(5.0, true)] });
        assert_eq!(types(json!({}), coerced).0, "i64", "coerce");
    }

    #[test]
    fn wrappers_and_arrays_keep_i64() {
        let b = bounded();
        for (node, ty) in [
            (json!({ "t": "optional", "inner": b }), "Option<i64>"),
            (json!({ "t": "nullable", "inner": b }), "Option<i64>"),
            (
                json!({ "t": "optional", "inner": { "t": "nullable", "inner": b } }),
                "Nullish<i64>",
            ),
            (
                json!({ "t": "nullable", "inner": { "t": "optional", "inner": b } }),
                "Nullish<i64>",
            ),
            (json!({ "t": "default", "value": 3, "inner": b }), "i64"),
            (
                json!({ "t": "optional", "inner": { "t": "default", "value": 3, "inner": b } }),
                "Option<i64>",
            ),
            (json!({ "t": "array", "item": b }), "Vec<i64>"),
            (
                json!({ "t": "array", "item": { "t": "array", "item": b } }),
                "Vec<Vec<i64>>",
            ),
        ] {
            assert_eq!(types(json!({}), obj(node.clone())).1, ty, "{node}");
        }
    }

    #[test]
    fn anything_under_a_hook_is_f64() {
        let b = bounded();
        for (what, node, ret, field) in [
            (
                "refine on it",
                effects("refinement", "s__refine_0", b.clone()),
                "f64",
                "",
            ),
            (
                "transform on it",
                effects("transform", "s__transform_0", b.clone()),
                "f64",
                "",
            ),
            (
                "preprocess on it",
                effects("preprocess", "s__preprocess_0", b.clone()),
                "f64",
                "",
            ),
            (
                "refine on the parent object",
                effects("refinement", "s__refine_0", obj(b.clone())),
                "S",
                "f64",
            ),
            (
                "refine on an optional",
                obj(effects(
                    "refinement",
                    "s__n__refine_0",
                    json!({ "t": "optional", "inner": b }),
                )),
                "S",
                "Option<f64>",
            ),
            (
                "refine on the array",
                obj(effects(
                    "refinement",
                    "s__n__refine_0",
                    json!({ "t": "array", "item": b }),
                )),
                "S",
                "Vec<f64>",
            ),
            // The first `pub n:` is the inner struct's number field.
            (
                "refine two levels up",
                effects("refinement", "s__refine_0", obj(obj(b.clone()))),
                "S",
                "f64",
            ),
        ] {
            let (r, f) = types(json!({}), node);
            assert_eq!((r.as_str(), f.as_str()), (ret, field), "{what}");
        }
    }

    #[test]
    fn shared_definitions_follow_every_use() {
        let refs = |name: &str| json!({ "t": "ref", "name": name });
        // Cited plainly only: i64.
        assert_eq!(types(json!({ "Id": bounded() }), obj(refs("Id"))).1, "i64");
        // Cited plainly by S, under a refine by another schema of the module: f64 everywhere.
        let doc = json!({ "irVersion": 1, "module": "m", "defs": { "Id": bounded() }, "schemas": [
            { "name": "S", "node": obj(refs("Id")) },
            { "name": "T", "node": effects("refinement", "t__refine_0", obj(refs("Id"))) },
        ] });
        let code = &generate(std::slice::from_ref(&doc), &opts()).unwrap()[0].1;
        assert!(
            code.contains("fn p_id(ctx: &mut Ctx, v: Option<&Value>) -> Option<f64>"),
            "{code}"
        );
        // Through a chain of refs (Outer -> Inner -> number) under a hook: f64.
        let doc = json!({ "irVersion": 1, "module": "m",
            "defs": { "Inner": bounded(), "Outer": obj(refs("Inner")) },
            "schemas": [{ "name": "S", "node": effects("refinement", "s__refine_0", refs("Outer")) }] });
        let code = &generate(std::slice::from_ref(&doc), &opts()).unwrap()[0].1;
        assert!(
            code.contains("fn p_inner(ctx: &mut Ctx, v: Option<&Value>) -> Option<f64>"),
            "{code}"
        );
    }
}
