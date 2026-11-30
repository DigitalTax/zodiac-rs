# IR reference

`exportModule` (npm) writes one JSON document per module; `zodiac-rs-codegen --ir <dir>` reads every
`*.json` in a directory. `irVersion` is `1`; the codegen rejects anything else.

```jsonc
{
  "irVersion": 1,
  "module": "basic",                 // file name basic.rs, hooks in <hooks-path>::basic
  "defs": { "Role": <node> },        // named schemas, cited by { "t": "ref", "name": "Role" }
  "schemas": [ { "name": "CreateUser", "node": <node> } ]   // name = Rust type and parse_<snake> function
}
```

Messages are `string | null`: `null` means Zod's default message.

| `t` | Fields | Rust |
| --- | --- | --- |
| `string` | `coerce: bool`, `checks: StringCheck[]` | `String` |
| `number` | `coerce: bool`, `checks: NumberCheck[]` | `i64` if there is an `int` check, else `f64` |
| `boolean` | `coerce: bool` | `bool` |
| `enum` | `values: string[]` | enum |
| `literal` | `value` | only valid inside a `union` |
| `union` | `options: literal[]` (strings) | enum |
| `object` | `unknownKeys: "strip" \| "strict"`, `shape: { key, node }[]` | struct |
| `array` | `item`, `min`, `max`, `exact` (each `{ value, message } \| undefined`) | `Vec<T>` |
| `optional` / `nullable` | `inner` | `Option<T>`; both nested: `Nullish<T>` |
| `default` | `value` (JSON), `inner` | the inner type |
| `effects` | `effect: "refinement" \| "transform" \| "preprocess"`, `hook`, `inner` | a hook call |
| `ref` | `name` | the named definition |

**StringCheck** `kind`: `min`/`max`/`length` (`value`, `message`), `email`/`uuid` (`message`),
`regex` (`source`, `flags`, `message`), `datetime` (`offset`, `local`, `precision`, `message`),
`startsWith`/`endsWith` (`value`, `message`), `trim`/`toLowerCase`/`toUpperCase`.

**NumberCheck** `kind`: `int`/`finite` (`message`), `min`/`max` (`value`, `inclusive`, `message`).

Regexes are translated at generation time: `\d \w \s \b` become their ASCII/JS meaning, and a pattern the Rust
`regex` crate cannot compile (look-around, backreferences) fails generation.

Generated code per object: `p_<name>_obj` parses fields in shape order, the object aborts if any field aborts,
`strict` adds an `Unrecognized key(s) in object: 'a', 'b'` issue on the object. Each schema gets
`parse_<snake>(&Value) -> Result<T, Errors>` and an entry in `conformance`.
