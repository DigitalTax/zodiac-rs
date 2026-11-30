//! The Rust types generated for the bounded-int schemas, checked by the compiler: `i64` only for an `.int()` with
//! a min and a max within ±(2^53−1) and no refine/transform/preprocess above it (directly or through a ref).
use serde_json::Value;
use zodiac_rs::{Errors, Nullish};
use zodiac_rs_example_adversarial::adversarial::*;

type Parse<T> = fn(&Value) -> Result<T, Errors>;

#[test]
fn bounded_ints_are_i64_and_the_rest_f64() {
    let _: [Parse<i64>; 8] = [
        parse_bi_inclusive,
        parse_bi_exclusive,
        parse_bi_positive_lte,
        parse_bi_fractional_bounds,
        parse_bi_safe_edges,
        parse_bi_safe,
        parse_bi_coerce,
        parse_bi_default_outside,
    ];
    let _: [Parse<f64>; 7] = [
        parse_bi_beyond_max,
        parse_bi_beyond_min,
        parse_bi_exclusive_beyond,
        parse_bi_min_only,
        parse_bi_no_int,
        parse_bi_refined,
        parse_bi_preprocess,
    ];
    let _: Parse<Vec<i64>> = parse_bi_array;
    let _: Parse<Vec<f64>> = parse_bi_array_refined;
    let _: Parse<String> = parse_bi_transformed_parent;
}

#[test]
fn field_types() {
    let _ = |w: BiWrappers| -> (Option<i64>, Option<i64>, i64) { (w.opt, w.nul, w.def) };
    let _ = |w: BiWrappers| -> (Nullish<i64>, Nullish<i64>, Option<i64>) {
        (w.nullish, w.opt_nul, w.def_opt)
    };
    let _ = |p: BiRefinedParent| -> f64 { p.n };
    let _ = |p: BiOptionalRefined| -> Option<f64> { p.n };
    let _ = |p: BiTransformedParent| -> f64 { p.n };
    // `boundedIdSchema` is also cited under a refine (BiShareRefined): f64 in both; `boundedPlainSchema` is not.
    let _ = |d: BiShareDirect| -> (f64, i64) { (d.id, d.plain) };
    let _ = |r: BiShareRefined| -> f64 { r.id };
}
