import { z } from "zod";

/** A nested strict object, cited by reference from other schemas. */
export const addressSchema = z
  .object({
    street: z.string().trim().min(1),
    city: z.string().trim().min(1, "City is required"),
    postalCode: z.string().regex(/^\d{5}$/, "Invalid postal code"),
  })
  .strict();

export const roleSchema = z.enum(["admin", "member", "guest"]);

/** Query-string boolean: a union of literals plus a transform (the hook decides what it returns). */
const boolParamSchema = z.union([z.literal("true"), z.literal("false")]).transform((value) => value === "true");

export const createUserSchema = z.object({
  id: z.string().uuid(),
  email: z.string().trim().toLowerCase().email(),
  name: z.string().trim().min(1).max(50),
  role: roleSchema.default("member"),
  phone: z.string().min(6).optional().nullable(),
  nickname: z.preprocess((value) => (typeof value === "string" ? value.trim() : value), z.string().min(1)).optional(),
  tags: z.array(z.string().trim().min(1)).min(1).max(3),
  address: addressSchema,
  createdAt: z.string().datetime({ offset: true }),
});

/** Query parameters: everything arrives as text, so numbers are coerced. */
export const listUsersQuerySchema = z.object({
  limit: z.coerce.number().int().min(1).max(100).default(20),
  offset: z.coerce.number().int().min(0).default(0),
  role: roleSchema.optional(),
  includeArchived: boolParamSchema.optional(),
  updatedSince: z
    .string()
    .datetime({ offset: true })
    .transform((value) => new Date(value))
    .optional(),
});

/** A refine on the object, reporting the issue on a custom path. */
export const dateRangeSchema = z
  .object({ from: z.string().datetime(), to: z.string().datetime() })
  .refine((value) => value.from <= value.to, { message: "to must not be before from", path: ["to"] });
