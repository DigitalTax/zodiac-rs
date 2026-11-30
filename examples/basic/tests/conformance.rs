//! Every case in `tests/cases/*.json` must give in Rust exactly what Zod gave (`tests/expected/`).
use std::path::Path;

#[test]
fn rust_answers_like_zod() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let total = zodiac_rs::conformance::run(
        &dir.join("cases"),
        &dir.join("expected"),
        zodiac_rs_example_basic::conformance,
    )
    .unwrap_or_else(|report| panic!("{report}"));
    eprintln!("{total} cases match Zod");
}
