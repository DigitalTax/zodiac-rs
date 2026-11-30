import { describe, expect, it } from "vitest";
import { z } from "zod";
import { exportModule, recordCases } from "../src/index.js";

describe("exportModule", () => {
  it("keeps coerce, messages, refs and numbers hooks per path", () => {
    const role = z.enum(["a", "b"]);
    const item = z.object({ r: role, n: z.coerce.number().int().min(1, "too small") });
    const body = z.object({ items: z.array(item).min(1), at: z.string().transform((s) => s.length) });
    const ir = exportModule({ module: "m", namespace: { roleSchema: role }, schemas: { Body: body } });
    expect(ir.irVersion).toBe(1);
    expect(ir.defs.Role).toEqual({ t: "enum", values: ["a", "b"] });
    const shape = (ir.schemas[0]?.node.shape ?? []) as { key: string; node: { t: string; hook?: string } }[];
    expect(shape[1]?.node.hook).toBe("body__at__transform_0");
  });

  it("rejects what it cannot export", () => {
    expect(() => exportModule({ module: "m", schemas: { A: z.object({}).passthrough() } })).toThrow(/passthrough/);
    expect(() => exportModule({ module: "m", schemas: { A: z.object({ d: z.date() }) } })).toThrow(/ZodDate/);
  });
});

describe("recordCases", () => {
  it("records ok and fieldErrors", () => {
    const schemas = { A: z.object({ a: z.string().min(2) }) };
    expect(recordCases(schemas, { A: { ok: { a: "xy" }, bad: { a: "x" }, none: 1 } })).toEqual({
      A: {
        ok: { ok: { a: "xy" } },
        bad: { fieldErrors: { a: ["String must contain at least 2 character(s)"] } },
        none: { fieldErrors: { root: ["Expected object, received number"] } },
      },
    });
    expect(() => recordCases(schemas, { B: {} })).toThrow();
  });
});
