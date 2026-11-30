# Changelog

All notable changes are listed here. The format follows Keep a Changelog; versions are pre-1.0 and may break.

## [0.1.0] - Unreleased

### Added
- `zodiac-rs` runtime: `Ctx`, `Errors`, `Issue`, `Nullish`, `JsDate`, primitives for string, number, boolean,
  enum, literal, union, object, array, `outcome` and a reusable `conformance::run` harness.
- `zodiac-rs-codegen`: IR to rustfmt'd Rust, hooks for refine/transform/preprocess, `--check` mode.
- `@digitaltax/zodiac-rs`: `exportModule`, `recordCases`, `outcome`.
- `examples/basic`: end-to-end example with 68 conformance cases recorded from Zod.
