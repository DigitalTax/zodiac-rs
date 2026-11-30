/** Every exported `xxxSchema` becomes the Rust schema `Xxx` (the same name `exportModule` gives defs). */
import type { ZodTypeAny } from "zod";
import * as namespace from "../schemas/index.js";

export { namespace };
/** Shared parts, cited by reference from other schemas: not schemas of their own. */
const shared = new Set(["tagSchema", "boundedIdSchema", "boundedPlainSchema"]);
export const schemas: Record<string, ZodTypeAny> = Object.fromEntries(
  Object.entries(namespace)
    .filter(([name]) => !shared.has(name))
    .map(([name, schema]) => [name.charAt(0).toUpperCase() + name.slice(1).replace(/Schema$/, ""), schema as ZodTypeAny]),
);
