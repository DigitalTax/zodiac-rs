import type { ZodTypeAny } from "zod";

/** What Zod answers for an input, in the shape the Rust conformance harness compares. */
export type Outcome = { ok: unknown } | { fieldErrors: Record<string, string[]> };

/** Test inputs: `{ SchemaName: { label: input } }`. */
export type Cases = Record<string, Record<string, unknown>>;

/** Expected outputs: `{ SchemaName: { label: Outcome } }`. */
export type Expected = Record<string, Record<string, Outcome>>;

/**
 * Runs `schema.safeParse(input)` and shapes the result like `zodiac_rs::outcome`: `{ ok: data }`, or
 * `{ fieldErrors }` keyed by issue path joined with `.` (`root` for the value itself).
 */
export function outcome(schema: ZodTypeAny, input: unknown): Outcome {
  const result = schema.safeParse(input);
  if (result.success) return { ok: result.data as unknown };
  // No prototype: a path called `constructor` or `__proto__` must be an ordinary key.
  const fieldErrors = Object.create(null) as Record<string, string[]>;
  for (const issue of result.error.issues) {
    const key = issue.path.join(".") || "root";
    (fieldErrors[key] ??= []).push(issue.message);
  }
  return { fieldErrors };
}

/**
 * Records Zod's answer for every case. Write the result with `JSON.stringify` (a `Date` becomes
 * `toISOString()`, which is what `zodiac_rs::JsDate` serializes to).
 *
 * @throws if `cases` names a schema that is not in `schemas`.
 */
export function recordCases(schemas: Record<string, ZodTypeAny>, cases: Cases): Expected {
  const expected = Object.create(null) as Expected;
  for (const [name, inputs] of Object.entries(cases)) {
    const schema = schemas[name];
    if (!schema) throw new Error(`cases name the schema ${name}, which is not in \`schemas\``);
    expected[name] = Object.fromEntries(Object.entries(inputs).map(([label, input]) => [label, outcome(schema, input)]));
  }
  return expected;
}
