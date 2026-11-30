/**
 * Adversarial tests for the exporter and the recorder, against the README contract:
 * "The exporter fails with the schema path instead of exporting something wrong".
 * A red test here is a finding: the comment above it says what the contract expects.
 */
import { describe, expect, it } from "vitest";
import { type ZodTypeAny, z } from "zod";
import { exportModule, outcome, recordCases } from "../src/index.js";

/**
 * A reported finding: the test states the contract and fails today. `it.fails` keeps CI green while it fails
 * and turns red as soon as it passes (then switch it to `it`). `ZODIAC_STRICT=1` runs them as plain tests.
 */
const finding = (name: string, fn: () => void) =>
  process.env.ZODIAC_STRICT === "1" ? it(name, fn) : it.fails(`[known failure] ${name}`, fn);

const exportOne = (schema: ZodTypeAny) => exportModule({ module: "m", schemas: { Root: schema } });
/** Puts `inner` at `Root.outer.inner` so the error must name a nested path. */
const nested = (inner: ZodTypeAny) => z.object({ outer: z.object({ inner }) });

/** Every hook name in an IR, in visiting order. */
function hooks(node: unknown, out: string[] = []): string[] {
  if (Array.isArray(node)) for (const n of node) hooks(n, out);
  else if (node && typeof node === "object") {
    const n = node as Record<string, unknown>;
    for (const value of Object.values(n)) hooks(value, out);
    if (n.t === "effects") out.push(n.hook as string);
  }
  return out;
}

describe("unsupported Zod features throw an error naming the path", () => {
  // README "Not supported" list, plus the remaining Zod 3 types.
  const unsupported: [string, ZodTypeAny][] = [
    ["discriminatedUnion", z.discriminatedUnion("k", [z.object({ k: z.literal("a") }), z.object({ k: z.literal("b") })])],
    ["union of non-literals", z.union([z.string(), z.number()])],
    ["union of number literals", z.union([z.literal(1), z.literal(2)])],
    ["union of a literal and a string", z.union([z.literal("a"), z.string()])],
    ["standalone string literal", z.literal("a")],
    ["standalone number literal", z.literal(5)],
    ["date", z.date()],
    ["coerce.date", z.coerce.date()],
    ["record", z.record(z.string())],
    ["map", z.map(z.string(), z.string())],
    ["set", z.set(z.string())],
    ["tuple", z.tuple([z.string()])],
    ["intersection", z.intersection(z.object({ a: z.string() }), z.object({ b: z.string() }))],
    ["lazy", z.lazy(() => z.string())],
    ["nativeEnum", z.nativeEnum({ A: "a" } as const)],
    ["bigint", z.bigint()],
    ["any", z.any()],
    ["unknown", z.unknown()],
    ["null", z.null()],
    ["undefined", z.undefined()],
    ["never", z.never()],
    ["nan", z.nan()],
    ["pipe", z.string().pipe(z.string().min(1))],
    ["brand", z.string().brand<"X">()],
    ["catch", z.string().catch("x")],
    ["readonly", z.object({ a: z.string() }).readonly()],
    ["passthrough", z.object({ a: z.string() }).passthrough()],
    ["catchall", z.object({ a: z.string() }).catchall(z.number())],
    ["string url", z.string().url()],
    ["string cuid", z.string().cuid()],
    ["string ip", z.string().ip()],
    ["string includes", z.string().includes("x")],
    ["string emoji", z.string().emoji()],
    ["string date", z.string().date()],
    ["string base64", z.string().base64()],
    ["number multipleOf", z.number().multipleOf(2)],
  ];
  // Findings: unions of non-string-literals and standalone literals are exported; only the codegen refuses them.
  const exportedAnyway = new Set([
    "union of non-literals",
    "union of number literals",
    "union of a literal and a string",
    "standalone string literal",
    "standalone number literal",
  ]);
  for (const [name, schema] of unsupported) {
    (exportedAnyway.has(name) ? finding : it)(name, () => {
      expect(() => exportOne(nested(schema))).toThrow(/Root\.outer\.inner/);
    });
  }
});

describe("custom error maps are rejected, not silently dropped (README: not supported)", () => {
  // Contract: unsupported => the exporter throws. These carry an errorMap Rust never sees, so Rust would
  // answer with the default message ("Required", "Expected string, received number", ...).
  const withErrorMaps: [string, ZodTypeAny][] = [
    ["required_error", z.string({ required_error: "Name is required" })],
    ["invalid_type_error", z.number({ invalid_type_error: "Must be a number" })],
    ["message param", z.string({ message: "Not a string" })],
    ["errorMap on enum", z.enum(["a", "b"], { errorMap: () => ({ message: "Pick a or b" }) })],
    ["strict(message)", z.object({ a: z.string() }).strict("No extra keys")],
    ["invalid_type_error on array", z.array(z.string(), { invalid_type_error: "List expected" })],
  ];
  for (const [name, schema] of withErrorMaps) {
    finding(name, () => {
      expect(() => exportOne(nested(schema))).toThrow(/Root\.outer\.inner/);
    });
  }
});

describe("defaults that JSON cannot carry", () => {
  // Contract: the IR is JSON (README writes JSON.stringify(ir)); a default that does not survive JSON must
  // be refused, otherwise Rust applies another default (NaN becomes null, undefined disappears).
  for (const [name, value] of [
    ["NaN", Number.NaN],
    ["Infinity", Number.POSITIVE_INFINITY],
  ] as const) {
    // Finding: NaN and Infinity defaults become `null` in the JSON IR.
    finding(`default(${name})`, () => {
      const schema = z.object({ n: z.number().default(value) });
      let ir: unknown;
      try {
        ir = exportOne(schema);
      } catch {
        return; // refusing is fine
      }
      expect(JSON.parse(JSON.stringify(ir))).toEqual(ir);
    });
  }
});

describe("hook names", () => {
  it("number effects chains inner first, per kind", () => {
    const schema = z
      .string()
      .refine((s) => s.length > 0)
      .superRefine(() => undefined)
      .transform((s) => s.trim())
      .refine((s) => s !== "x")
      .transform((s) => s.length);
    expect(hooks(exportOne(schema).schemas[0]?.node)).toEqual([
      "root__refine_0",
      "root__refine_1",
      "root__transform_0",
      "root__refine_2",
      "root__transform_1",
    ]);
  });

  it("preprocess wraps its inner effects", () => {
    const schema = z.preprocess((v) => v, z.string().refine(() => true));
    expect(hooks(exportOne(schema).schemas[0]?.node)).toEqual(["root__refine_0", "root__preprocess_0"]);
  });

  it("include the path: keys in snake case, array items, union options", () => {
    const schema = z.object({
      fooBar: z.array(z.string().refine(() => true)),
      flag: z.union([z.literal("a"), z.literal("b")]).transform((v) => v === "a"),
    });
    expect(hooks(exportOne(schema).schemas[0]?.node)).toEqual(["root__foo_bar__item__refine_0", "root__flag__transform_0"]);
  });

  it("stay unique and valid Rust identifiers for keys that collide or are not ASCII", () => {
    const r = () => z.string().refine(() => true);
    const schema = z.object({ fooBar: r(), foo_bar: r(), "a-b": r(), a_b: r(), ñ: r(), "😀": r(), "": r(), "1x": r() });
    const names = hooks(exportOne(schema).schemas[0]?.node);
    expect(new Set(names).size).toBe(names.length);
    for (const n of names) expect(n).toMatch(/^[a-z_][a-z0-9_]*$/);
  });

  it("a named schema reused in several places is exported once, with its hooks named after it", () => {
    const tagSchema = z.string().refine((s) => !s.includes(" "));
    const a = z.object({ tag: tagSchema, tags: z.array(tagSchema), maybe: tagSchema.optional() });
    const b = z.object({ primary: tagSchema });
    const ir = exportModule({ module: "m", namespace: { tagSchema }, schemas: { A: a, B: b } });
    expect(Object.keys(ir.defs)).toEqual(["Tag"]);
    expect(hooks(ir.defs)).toEqual(["tag__refine_0"]);
    expect(hooks(ir.schemas)).toEqual([]);
    expect(JSON.stringify(ir.schemas).match(/"t":"ref","name":"Tag"/g)).toHaveLength(4);
  });

  it("defs that cite other defs are exported once each", () => {
    const roleSchema = z.enum(["a", "b"]);
    const userSchema = z.object({ role: roleSchema });
    const teamSchema = z.object({ lead: userSchema, members: z.array(userSchema), role: roleSchema });
    const ir = exportModule({ module: "m", namespace: { roleSchema, userSchema, teamSchema }, schemas: { Team: teamSchema } });
    expect(Object.keys(ir.defs).sort()).toEqual(["Role", "User"]);
    expect(ir.schemas[0]?.node.t).toBe("object");
  });
});

describe("the IR is plain JSON", () => {
  it("survives JSON.stringify for every supported feature", () => {
    const schema = z.object({
      s: z.coerce.string().trim().toLowerCase().toUpperCase().min(1, "m").max(9).length(3).email().uuid(),
      r: z.string().regex(/^\d+$/iu, "digits").startsWith("a").endsWith("z").datetime({ offset: true, local: true, precision: 3 }),
      n: z.coerce.number().int().positive().nonnegative().negative().nonpositive().gte(1).lte(2).gt(0).lt(3).finite(),
      b: z.coerce.boolean().default(false),
      e: z.enum(["x", "y"]).optional().nullable(),
      a: z.array(z.string()).min(1).max(2).length(1).nonempty(),
      d: z.object({ x: z.number() }).strict().default({ x: 1 }),
    });
    const ir = exportOne(schema);
    expect(JSON.parse(JSON.stringify(ir))).toEqual(ir);
  });
});

describe("outcome / recordCases", () => {
  // Contract (record.ts): issue paths become fieldErrors keys. A path named like an Object.prototype member
  // must work: today `fieldErrors["constructor"]` is Object's constructor, so `??=` keeps it and `.push` throws.
  for (const key of ["constructor", "toString", "hasOwnProperty", "__proto__", "valueOf"]) {
    finding(`records an error on the key "${key}"`, () => {
      const schema = z.object({ [key]: z.string() });
      const input = JSON.parse(`{"${key}": 1}`) as unknown;
      expect(outcome(schema, input)).toEqual({ fieldErrors: { [key]: ["Expected string, received number"] } });
    });
  }

  it("keeps messages in order per path and uses root for the value itself", () => {
    const schema = z.string().min(3).max(1).email();
    expect(outcome(schema, "ab")).toEqual({
      fieldErrors: {
        root: ["String must contain at least 3 character(s)", "String must contain at most 1 character(s)", "Invalid email"],
      },
    });
    expect(outcome(z.array(z.object({ a: z.number() })), [{ a: "x" }])).toEqual({
      fieldErrors: { "0.a": ["Expected number, received string"] },
    });
  });

  it("names the unknown schema", () => {
    expect(() => recordCases({}, { Missing: {} })).toThrow(/Missing/);
  });
});
