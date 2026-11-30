# Contributing

Thanks for helping. Everything (code, comments, docs, commits) is in English; commits follow Conventional
Commits (`fix(runtime): ...`, `feat(codegen): ...`).


## Workflow: issue → development → PR → release

Every change starts from an **issue** that states the problem and when it is done. Work happens on a branch named
after it (`fix/12-short-name`), the pull request links it with `Closes #12`, CI must be green, and it is squash-merged.
release-plz then opens the release PR; merging that one publishes. The only PRs without an issue are the automated
ones (Dependabot and release-plz).

Behaviour changes need conformance cases recorded from real Zod. Tests are written by someone other than the author of
the change whenever possible, and they try to break it (edge cases, hostile input, differential checks against Zod),
not only to confirm it.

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

## Releasing

Releases are automated with [release-plz](https://release-plz.dev) in `.github/workflows/release-plz.yml`:

1. Every merge to `main` opens or updates a **release PR** with the next version (from the Conventional Commits since
   the last tag: `fix` → patch, `feat` → minor while we are on 0.x, `!`/`BREAKING CHANGE` → minor on 0.x) and the
   CHANGELOG.
2. Merging the release PR tags `vX.Y.Z`, creates the GitHub release and publishes `zodiac-rs` and `zodiac-rs-codegen`
   to crates.io (both always share one version) and `@digitaltax/zodiac-rs` to npm with the same version.

crates.io uses **trusted publishing**: the crates only accept releases from that workflow running in the `release`
environment (restricted to `main`), with a short-lived OIDC token; no crates.io token is stored. Repository secrets:
`NPM_TOKEN` (npm automation token; npm is skipped without it) and, optionally, `RELEASE_PLZ_TOKEN` (a GitHub App or
fine-grained token with contents and pull-requests write, so release PRs run CI).
