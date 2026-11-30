import { type Cases, type Expected, type Outcome, recordCases } from "@digitaltax/zodiac-rs";
import type { ZodTypeAny } from "zod";

/**
 * `recordCases`, schema by schema. When the library's recorder throws (it does for issue paths named like
 * `Object.prototype` members, e.g. `constructor`: see `packages/zodiac-rs/test/adversarial.test.ts`), the
 * schema is recorded with the same algorithm on a null-prototype object and the fallback is reported, so the
 * Rust-vs-Zod comparison for those cases still runs.
 */
export function record(schemas: Record<string, ZodTypeAny>, cases: Cases): Expected {
  const expected: Expected = {};
  for (const [name, inputs] of Object.entries(cases)) {
    try {
      Object.assign(expected, recordCases(schemas, { [name]: inputs }));
    } catch (error) {
      const schema = schemas[name];
      if (!schema) throw error;
      console.warn(`recordCases threw for ${name} (${String(error)}); recorded with the null-prototype fallback`);
      expected[name] = Object.fromEntries(Object.entries(inputs).map(([label, input]) => [label, outcome(schema, input)]));
    }
  }
  return expected;
}

function outcome(schema: ZodTypeAny, input: unknown): Outcome {
  const result = schema.safeParse(input);
  if (result.success) return { ok: result.data as unknown };
  const fieldErrors = Object.create(null) as Record<string, string[]>;
  for (const issue of result.error.issues) {
    const key = issue.path.join(".") || "root";
    (fieldErrors[key] ??= []).push(issue.message);
  }
  return { fieldErrors };
}
