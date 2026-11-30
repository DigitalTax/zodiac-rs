# @digitaltax/zodiac-rs

The TypeScript half of [zodiac-rs](https://github.com/DigitalTax/zodiac-rs): it reads your **Zod 3** schemas and
exports them to the JSON IR that `zodiac-rs-codegen` turns into Rust, and it records what Zod answers for a set of
inputs so the generated Rust can be checked against it byte for byte.

```sh
pnpm add -D @digitaltax/zodiac-rs   # peer dependency: zod ^3.25
cargo add zodiac-rs                  # runtime used by the generated code
cargo install zodiac-rs-codegen      # IR -> Rust
```

```ts
import { exportModule, recordCases } from "@digitaltax/zodiac-rs";
import * as users from "./schemas/users";

const ir = exportModule({ module: "users", namespace: users, schemas: { CreateUser: users.createUserSchema } });
// write `ir` to ir/users.json, then: zodiac-rs-codegen --ir ir --out src/generated --hooks-path crate::hooks
const expected = recordCases({ CreateUser: users.createUserSchema }, cases); // what Zod returns, for conformance tests
```

`refine`, `transform` and `preprocess` cannot be exported (they are functions): each becomes a named hook you write in
Rust. Anything the exporter cannot reproduce exactly is rejected with an error naming the schema path.

Full documentation, supported Zod features and known differences: <https://github.com/DigitalTax/zodiac-rs>.

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.
