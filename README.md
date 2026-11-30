# zodiac-rs

Zod 3 validation semantics in Rust, byte for byte: the same output, the same `fieldErrors` paths
(`a.0.b`, `root`) and the same default messages as Zod's `en` locale, generated from your real Zod schemas.

> Status: **0.1, pre-1.0**. The API and the IR may change between minor versions.

## Why

You have a TypeScript service validating requests with Zod and you are moving endpoints to Rust. JSON Schema
loses what makes Zod behave the way it does: `coerce`, `trim`, custom messages, and where a `refine`,
`transform` or `preprocess` sits. zodiac-rs keeps all of it:

1. a TypeScript exporter walks the real Zod schemas (`_def`) into a JSON IR;
2. a Rust codegen turns the IR into structs, enums and validation code on top of the `zodiac-rs` runtime;
3. `refine`/`transform`/`preprocess` are functions, so they become named **hooks** you write in Rust. A
   missing hook is a compile error;
4. a conformance test replays recorded cases through Zod and through the generated Rust and demands the
   same answer.

## Quick start (60 seconds)

Everything below is a working project in [`examples/basic`](examples/basic).

```ts
// schemas.ts
import { z } from "zod";
export const listQuerySchema = z.object({
  limit: z.coerce.number().int().min(1).max(100).default(20),
  tag: z.string().trim().min(1).optional(),
});
```

```ts
// scripts/export.ts  (run with tsx)
import { exportModule, recordCases } from "@digitaltax/zodiac-rs";
import * as namespace from "../schemas.js";

const schemas = { ListQuery: namespace.listQuerySchema };
writeFileSync("ir/api.json", JSON.stringify(exportModule({ module: "api", namespace, schemas }), null, 2));
// cases: { ListQuery: { "limit as text": { limit: "5" }, ... } }
writeFileSync("tests/expected/api.json", JSON.stringify(recordCases(schemas, cases), null, 2));
```

```sh
cargo install zodiac-rs-codegen
zodiac-rs-codegen --ir ir --out src/generated --hooks-path crate::hooks            # write
zodiac-rs-codegen --ir ir --out src/generated --hooks-path crate::hooks --check    # CI: fail if stale
```

```rust
// Cargo.toml: zodiac-rs, serde (derive), serde_json, regex
let result: Result<ListQuery, zodiac_rs::Errors> = parse_list_query(&serde_json::json!({ "limit": "5" }));
// Err(errors) => errors.field_errors() == { "limit": ["Number must be greater than or equal to 1"] }
```

Generated code lives in `<out>/<module>.rs` plus `<out>/mod.rs`; add `pub mod generated;` and your hooks
module (`hooks::<module>`) to the crate.

## Guarantees

- Same data out, same `fieldErrors` keys (`a.0.b`, `root`) and same messages, in the same order, as
  `schema.safeParse` with Zod 3.25's `v3/locales/en.js`.
- Dirty vs aborted: an object refine runs on a dirty object but not an aborted one; transforms are skipped
  for dirty values; unions pick first valid, then first dirty, then `"Invalid input"`.
- Absent is not `null`: `.optional().nullable()` becomes `Nullish<T>` (`Absent`, `Null`, `Value`).
- JS coercion: `Number()`, `String()` and `Boolean()` semantics (`""` is `0`, `"0x10"` is `16`, `"false"` is
  `true`, `["3"]` is `3`).
- UTF-16 lengths (an emoji counts 2) and JS `trim` (strips U+FEFF, keeps U+0085).
- Proven by a conformance test on recorded Zod output, not by assumption: you run it on your own schemas.

Known gaps: JS exponent notation in messages (numbers `>= 1e21` or `< 1e-6`), integers above 2^53, and
`(?i)` regexes with non-ASCII classes (Rust folds Unicode case, JS without `u` does not).

## Supported Zod features

| Zod | Supported |
| --- | --- |
| `z.string()` and `z.coerce.string()` | yes |
| string `min` `max` `length` `email` `uuid` `regex` `datetime` `startsWith` `endsWith` `trim` `toLowerCase` `toUpperCase` | yes, with custom messages |
| `z.number()` and `z.coerce.number()` | yes; `int()` yields `i64`, otherwise `f64` |
| number `int` `min` `max` `gt` `gte` `lt` `lte` `positive` `negative` `nonnegative` `nonpositive` `finite` | yes |
| `z.boolean()` and `z.coerce.boolean()` | yes |
| `z.enum([...])` | yes (Rust enum) |
| `z.union([z.literal("a"), ...])` of string literals | yes (Rust enum) |
| `z.object` (default strip) and `.strict()` | yes (Rust struct) |
| `z.array(x)` with `min` `max` `length` `nonempty` | yes (`Vec<T>`) |
| `.optional()`, `.nullable()`, `.optional().nullable()` | yes (`Option<T>`, `Option<T>`, `Nullish<T>`) |
| `.default(value)` | yes |
| `.refine` `.superRefine` `.transform` `z.preprocess` | as hooks written in Rust |
| Named schemas shared between others | yes (cited by reference, generated once) |

## Not supported

The exporter fails with the schema path instead of exporting something wrong:
`z.discriminatedUnion`, unions of anything but string literals, a standalone `z.literal`, `z.date`,
`z.record`, `z.map`, `z.set`, `z.tuple`, `z.intersection`, `z.lazy` (recursive schemas), `z.nativeEnum`,
`z.bigint`, `z.any`/`z.unknown`, `z.pipe`, `.brand`, `.catch`, `.readonly`, `.passthrough()`, `.catchall()`,
`z.string()` checks not listed above (`url`, `cuid`, `ip`, `includes`, ...), `number().multipleOf()`,
custom error maps and non-English locales. Zod 4 is out of scope.

## Hooks

`refine`, `transform` and `preprocess` receive a name derived from the schema and the path to it:
`<schema>__<path...>__<refine|transform|preprocess>_<n>` in snake case (the first declared `refine` is `_0`,
inner ones first). The generated file lists the exact signatures it needs at the top:

```rust
// refine: runs unless the value was aborted; report problems on the context
pub fn date_range__refine_0(value: &DateRange, ctx: &mut Ctx) {
    if value.from > value.to { ctx.issue_at(&["to"], "to must not be before from"); }
}
// transform: skipped for dirty values. If it changes the type, say so in the overrides file
pub fn list__include__transform_0(value: IncludeEnum, ctx: &mut Ctx) -> bool { value == IncludeEnum::True }
// preprocess: gets the raw JSON (None = absent) and returns what the schema should see
pub fn user__nickname__preprocess_0(value: Option<Value>, ctx: &mut Ctx) -> Option<Value> { value }
```

The overrides file (`--overrides`) maps a hook name to the Rust type its transform returns:
`{ "list__include__transform_0": "bool" }`. Without an entry the type does not change. Hook names contain
`__`, so add `#![allow(non_snake_case)]` to the hooks module.

## IR

`exportModule` returns `{ irVersion, module, defs, schemas }`: a tree of small nodes
(`string`, `number`, `object`, `effects`, `ref`, ...). See [docs/ir.md](docs/ir.md).

## Crates and packages

| | |
| --- | --- |
| `zodiac-rs` (crate) | runtime: `Ctx`, `Errors`, `Issue`, `Nullish`, `JsDate`, primitives, `outcome`, `conformance::run` |
| `zodiac-rs-codegen` (crate) | CLI and library that generate Rust from the IR |
| `@digitaltax/zodiac-rs` (npm) | `exportModule`, `recordCases`, `outcome`; peer dependency `zod ^3.25` |

## Versioning

Pre-1.0: minor versions may break the Rust API, the npm API and the IR (`irVersion` is checked by the codegen,
which refuses an IR it does not know). Pin matching versions of the three. See [CHANGELOG.md](CHANGELOG.md).

## License

MIT OR Apache-2.0, at your option.
