# Contributing

Thanks for helping. Everything (code, comments, docs, commits) is in English; commits follow Conventional
Commits (`fix(runtime): ...`, `feat(codegen): ...`).

## Setup

Rust (stable, edition 2024), Node 20+, pnpm 11.

```sh
pnpm install
pnpm build            # builds the npm package
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
pnpm test             # npm package tests
examples/basic/regenerate.sh --check   # export -> codegen --check
```

Rules: no `unsafe`, no `unwrap`/`expect`/`panic` in library code (a justified `#[allow]` with a `reason` is
fine for provably safe cases), doc comments on every public item, user-visible behavior must match Zod 3.25.

## The conformance pipeline

```sh
pnpm --filter zodiac-rs-example-basic export        # Zod -> ir/basic.json and tests/expected/basic.json
cargo run -p zodiac-rs-codegen -- --ir examples/basic/ir --out examples/basic/src/generated \
  --hooks-path crate::hooks --overrides examples/basic/overrides.json      # IR -> Rust (add --check in CI)
cargo test -p zodiac-rs-example-basic --test conformance                   # Rust vs recorded Zod
```

`examples/basic/regenerate.sh` runs the first two steps.

## Adding a conformance case

Cases are the source of truth: Zod answers, Rust must match.

1. Add an input to `examples/basic/tests/cases/basic.json`:
   `{ "<SchemaName>": { "<unique label>": <input JSON> } }`. Invalid inputs are as valuable as valid ones.
2. Run `examples/basic/regenerate.sh`. It records Zod's answer into `tests/expected/basic.json`
   (`{"ok": data}` or `{"fieldErrors": {path: [messages]}}`).
3. `cargo test -p zodiac-rs-example-basic --test conformance`. A difference prints both answers:
   `zod: ...` and `rust: ...`. Fix the runtime or the codegen, never the expected file.

Adding a schema: export it in `examples/basic/schemas/index.ts`, add it to the `schemas` map in
`scripts/export.ts`, run `regenerate.sh`, write the new hooks it reports (the compiler lists the missing ones),
and add cases. To test your own project, reuse the harness:

```rust
let n = zodiac_rs::conformance::run(&cases_dir, &expected_dir, my_crate::generated::conformance)?;
```

`run` takes any dispatcher `Fn(module, schema, input) -> Option<Value>`, so it works with hand-written ones too.

## The adversarial suite

`examples/adversarial` has one schema per Zod feature or suspected divergence, wired like `examples/basic`
(export -> codegen -> hooks -> conformance), plus:

```sh
examples/adversarial/regenerate.sh                          # export + codegen (add --check in CI)
cargo test -p zodiac-rs-example-adversarial                 # hand-written cases, runtime unions, hostile inputs
pnpm --filter zodiac-rs-example-adversarial fuzz            # seeded inputs + Zod's answers (FUZZ_SEED, FUZZ_ITERATIONS)
cargo test -p zodiac-rs-example-adversarial --test fuzz -- --include-ignored
cargo test -p zodiac-rs-codegen                             # adversarial IR, CLI, generated code must compile
pnpm test                                                   # exporter and recorder
```

Divergences already reported live in `tests/known-failures/*.txt` (and as `it.fails` in the npm tests): they are
printed on every run, a new divergence fails, and a listed one that starts passing fails too until you remove it.
`ZODIAC_STRICT=1` turns every known failure red.
