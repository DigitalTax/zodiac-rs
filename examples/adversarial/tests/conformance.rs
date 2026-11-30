//! Every hand-written case in `tests/cases/` must give in Rust what Zod gave (`tests/expected/`).
//! Divergences already reported are listed in `tests/known-failures/conformance.txt`.
mod common;
use std::path::Path;

#[test]
fn rust_answers_like_zod() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let report = zodiac_rs::conformance::run(
        &dir.join("cases"),
        &dir.join("expected"),
        zodiac_rs_example_adversarial::conformance,
    );
    common::check(
        "conformance",
        report,
        &dir.join("known-failures/conformance.txt"),
        str::to_string,
    );
}
