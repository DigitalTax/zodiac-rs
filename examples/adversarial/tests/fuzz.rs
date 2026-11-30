//! Differential fuzzing: the seeded inputs of `scripts/fuzz.ts` must give in Rust what Zod gave.
//! Generate them first: `pnpm --filter zodiac-rs-example-adversarial fuzz` (`FUZZ_ITERATIONS`, `FUZZ_SEED`).
//! Schemas with a reported divergence are listed in `tests/known-failures/fuzz.txt`.
mod common;
use std::path::Path;

#[test]
#[ignore = "needs `pnpm --filter zodiac-rs-example-adversarial fuzz` first; CI runs it with --include-ignored"]
fn fuzzed_inputs_answer_like_zod() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let fuzz = dir.join("fuzz");
    assert!(
        fuzz.join("cases/adversarial.json").exists(),
        "run `pnpm --filter zodiac-rs-example-adversarial fuzz` first"
    );
    let report = zodiac_rs::conformance::run(
        &fuzz.join("cases"),
        &fuzz.join("expected"),
        zodiac_rs_example_adversarial::conformance,
    );
    // Grouped by schema: `adversarial.<Schema>.#<n>`.
    common::check("fuzz", report, &dir.join("known-failures/fuzz.txt"), |id| {
        id.split('.').take(2).collect::<Vec<_>>().join(".")
    });
}
