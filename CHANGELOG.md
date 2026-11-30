# Changelog

All notable changes are listed here. The format follows Keep a Changelog; versions are pre-1.0 and may break.

## [0.1.0] - Unreleased

### Fixed (after the adversarial suite)
- A transform with a dirty input aborts; unrecognized keys are listed in JS property order; absent keys named
  like `Object.prototype` members read as functions; `Number()`/`String()` of numbers follow ECMAScript exactly;
  deep inputs no longer overflow the stack; JS regexes are translated, not passed through; datetime regexes are
  cached; the generator emits valid names, detects collisions and rejects what it cannot reproduce; the exporter
  rejects error maps, non-JSON defaults, non-string-literal unions and standalone literals.

### Added
- `zodiac-rs` runtime: `Ctx`, `Errors`, `Issue`, `Nullish`, `JsDate`, primitives for string, number, boolean,
  enum, literal, union, object, array, `outcome` and a reusable `conformance::run` harness.
- `zodiac-rs-codegen`: IR to rustfmt'd Rust, hooks for refine/transform/preprocess, `--check` mode.
- `@digitaltax/zodiac-rs`: `exportModule`, `recordCases`, `outcome`.
- `examples/basic`: end-to-end example with 68 conformance cases recorded from Zod.
