/**
 * Zod schemas the generator cannot express (unions of non-literals), replayed against the runtime's `union`
 * with a hand-written dispatcher in `tests/runtime.rs`: first valid, then first dirty, then "Invalid input".
 */
import { z } from "zod";

export const runtimeSchemas = {
  UnionDirty: z.union([z.string().min(5), z.string().email()]),
  UnionMixed: z.union([z.number().int(), z.string().max(2)]),
  UnionInObject: z.object({ v: z.union([z.string().min(3), z.number().max(1)]) }),
};
