/** Every exported `xxxSchema` becomes the Rust schema `Xxx` (the same name `exportModule` gives defs). */
import type { ZodTypeAny } from "zod";
import * as namespace from "../schemas/index.js";

export { namespace };
export const schemas: Record<string, ZodTypeAny> = Object.fromEntries(
  Object.entries(namespace)
    .filter(([name]) => name !== "tagSchema")
    .map(([name, schema]) => [name.charAt(0).toUpperCase() + name.slice(1).replace(/Schema$/, ""), schema as ZodTypeAny]),
);
