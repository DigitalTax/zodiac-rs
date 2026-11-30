/**
 * Adversarial schemas: one Zod feature (or one suspected divergence) per schema, so a conformance or fuzz
 * failure names its cause. Every schema here is exported to IR, generated to Rust and replayed against Zod.
 */
import { z } from "zod";

// ---- strings ----------------------------------------------------------------------------------------------
export const strSchema = z.string();
export const strMinMaxSchema = z.string().min(2).max(5);
export const strLengthSchema = z.string().length(3, "exactly three");
export const strTrimMinSchema = z.string().trim().min(1);
/** `min` runs before `trim`: "  a" passes and comes out as "a". */
export const strMinThenTrimSchema = z.string().min(3).trim();
export const strTrimLengthSchema = z.string().trim().length(2);
export const strLowerSchema = z.string().toLowerCase();
export const strUpperSchema = z.string().toUpperCase();
/** "İ".toLowerCase() is two UTF-16 units. */
export const strLowerMaxSchema = z.string().toLowerCase().max(1);
export const strEmailSchema = z.string().email();
export const strEmailMsgSchema = z.string().trim().email({ message: "bad email" });
export const strUuidSchema = z.string().uuid();
export const strStartsEndsSchema = z.string().startsWith("ab").endsWith("yz");
export const strCustomMsgsSchema = z
  .string({})
  .min(2, { message: "min!" })
  .max(4, "max!")
  .startsWith("x", "starts!")
  .endsWith("z", { message: "ends!" });
export const strCoerceSchema = z.coerce.string();
export const strCoerceMinSchema = z.coerce.string().min(3);

// datetime
export const dtPlainSchema = z.string().datetime();
export const dtOffsetSchema = z.string().datetime({ offset: true });
export const dtLocalSchema = z.string().datetime({ local: true });
export const dtLocalOffsetSchema = z.string().datetime({ local: true, offset: true });
export const dtP0Schema = z.string().datetime({ precision: 0 });
export const dtP3Schema = z.string().datetime({ precision: 3, message: "bad dt" });

// regex: one JS-vs-Rust translation question each
export const reDigitsSchema = z.string().regex(/^\d+$/);
export const reWordSchema = z.string().regex(/^\w+$/);
export const reSpaceSchema = z.string().regex(/^\s+$/);
export const reNotSpaceSchema = z.string().regex(/^\S+$/);
export const reBoundarySchema = z.string().regex(/\bcat\b/);
export const reNotBoundarySchema = z.string().regex(/^a\B.$/);
export const reDotSchema = z.string().regex(/^.$/);
export const reDotUSchema = z.string().regex(/^.$/u);
export const reDotMiddleSchema = z.string().regex(/^a.b$/);
export const reIgnoreCaseSchema = z.string().regex(/^[a-z]+$/i);
export const reIgnoreCaseUSchema = z.string().regex(/^[a-z]+$/iu);
export const reIgnoreCaseWordSchema = z.string().regex(/^\w+$/i);
export const reClassAmpSchema = z.string().regex(/^[a&&b]+$/);
export const reClassTildeSchema = z.string().regex(/^[a~~b]$/);
/** JS: the range `+` to `-`. */
export const reClassDashDashSchema = z.string().regex(/^[+--]$/);
export const reClassDigitDashSchema = z.string().regex(/^[\d-z]$/);
export const reClassWordDashSchema = z.string().regex(/^[\w-]+$/);
// biome-ignore lint: Annex B identity escapes, on purpose
export const rePropNoUSchema = z.string().regex(/^\p{L}$/);
export const rePropUSchema = z.string().regex(/^\p{L}+$/u);
// biome-ignore lint: Annex B identity escape: JS reads `\A` as "A"
export const reAnchorASchema = z.string().regex(/^\A$/);
// biome-ignore lint: without `u`, `\u{2}` is "u" twice in JS
export const reUBraceSchema = z.string().regex(/^\u{2}$/);
export const reSlashSchema = z.string().regex(/^https?:\/\/\S+$/);
export const reDollarSchema = z.string().regex(/^ab$/);
export const reAlternationSchema = z.string().regex(/^(?:cat|dog)s?$/, "pets only");

// ---- numbers ----------------------------------------------------------------------------------------------
export const numSchema = z.number();
export const numIntSchema = z.number().int();
export const numGtLteSchema = z.number().gt(0).lte(100);
export const numGteLtSchema = z.number().gte(-1.5).lt(2.5);
export const numPositiveSchema = z.number().positive();
export const numNegativeSchema = z.number().negative();
export const numNonNegativeSchema = z.number().nonnegative();
export const numNonPositiveSchema = z.number().nonpositive();
export const numFiniteSchema = z.number().finite();
export const numMaxThenIntSchema = z.number().max(10).int();
export const numCustomMsgSchema = z.number().int("whole numbers only").min(5, "at least five").max(9, { message: "at most nine" });
export const numCoerceSchema = z.coerce.number();
export const numCoerceIntSchema = z.coerce.number().int().min(1).max(100);
export const numCoerceFiniteSchema = z.coerce.number().finite();
export const numFractionBoundSchema = z.number().min(0.1).max(0.30000000000000004);

// ---- booleans, enums, unions -------------------------------------------------------------------------------
export const boolSchema = z.boolean();
export const boolCoerceSchema = z.coerce.boolean();
export const enumSchema = z.enum(["draft", "sent", "paid"]);
export const enumOddSchema = z.enum(["", "1abc", "with space", "ñandú", "UPPER", "a'b"]);
export const unionSchema = z.union([z.literal("yes"), z.literal("no")]);
export const unionTransformSchema = z.union([z.literal("on"), z.literal("off")]).transform((v) => v === "on");

// ---- objects ----------------------------------------------------------------------------------------------
export const objStripSchema = z.object({ a: z.string(), b: z.number().optional() });
export const objStrictSchema = z.object({ a: z.string().optional() }).strict();
export const objEmptyStrictSchema = z.object({}).strict();
export const objPresenceSchema = z.object({
  opt: z.string().optional(),
  nul: z.string().nullable(),
  optNul: z.string().optional().nullable(),
  nullish: z.string().nullish(),
  def: z.string().default("d"),
  nulDef: z.string().nullable().default(null),
  defOpt: z.number().default(1).optional(),
});
/** Zod reads `ctx.data[key]`: an absent `constructor` is `Object.prototype.constructor`. */
export const objProtoKeysSchema = z.object({ constructor: z.string().optional(), toString: z.string().optional() });
export const objProtoShapeSchema = z.object({ ["__proto__"]: z.string().optional(), x: z.number() });
export const objKeywordsSchema = z.object({ type: z.string(), match: z.number(), ref: z.boolean(), "kebab-key": z.string(), "with space": z.number() });
export const objNestedSchema = z.object({
  user: z.object({ name: z.string().min(1), tags: z.array(z.string()).max(2) }),
  lines: z.array(z.object({ amount: z.number().positive(), note: z.string().optional() })).nonempty(),
});
export const objDefaultSchema = z.object({
  settings: z.object({ a: z.number().default(1), b: z.string().default("x") }).default({}),
  list: z.array(z.number()).default([1, 2]),
});

// ---- arrays -----------------------------------------------------------------------------------------------
export const arrBoundsSchema = z.array(z.number()).min(2).max(4);
export const arrLengthSchema = z.array(z.string().min(2)).length(2);
export const arrNonEmptySchema = z.array(z.boolean()).nonempty("need one");
export const arrOfObjectsSchema = z.array(z.object({ x: z.number().int() }));
export const arrNestedSchema = z.array(z.array(z.coerce.number().int()).max(2)).min(1);

// ---- effects: refine on dirty, not on aborted; transform skipped for dirty -----------------------------------
/** Shared by reference from two schemas: its hook exists once. */
export const tagSchema = z.string().trim().min(1).refine((s) => !s.includes(" "), "no spaces");
export const taggedASchema = z.object({ tag: tagSchema, tags: z.array(tagSchema).optional() });
export const taggedBSchema = z.object({ primary: tagSchema.optional() });
export const objRefineRunsSchema = z
  .object({ a: z.string().min(3), b: z.number() })
  .refine(() => false, { message: "refine ran", path: ["b"] });
export const objTransformDirtySchema = z
  .object({ a: z.string().min(3).transform((s) => s.toUpperCase()) })
  .refine(() => false, "refine ran");
export const arrTransformDirtySchema = z
  .array(z.string().min(2).transform((s) => `${s}!`))
  .refine(() => false, "refine ran");
export const arrAbortRefineSchema = z
  .object({ items: z.array(z.number().int()) })
  .refine(() => false, "refine ran");
export const transformChangeTypeSchema = z.object({
  len: z.string().min(2).transform((s) => s.length),
});
export const refineChainSchema = z
  .string()
  .refine((s) => s.length > 1, "too short")
  .refine((s) => s !== "no", "not no");
export const superRefinePathSchema = z.object({ from: z.number(), to: z.number() }).superRefine((v, ctx) => {
  if (v.from > v.to) ctx.addIssue({ code: "custom", message: "from after to", path: ["from"] });
  if (v.to - v.from > 10) ctx.addIssue({ code: "custom", message: "range too long" });
});
export const preprocessSplitSchema = z.preprocess(
  (v) => (typeof v === "string" ? v.split(",") : v),
  z.array(z.string().min(1)).max(3),
);
export const preprocessAbsentSchema = z.object({
  a: z.preprocess((v) => (v === undefined ? "filled" : v), z.string()),
});
export const refineOnOptionalSchema = z.object({
  a: z
    .string()
    .optional()
    .refine((v) => v !== undefined, "required by refine"),
});
export const transformAfterRefineSchema = z
  .string()
  .refine((s) => s !== "bad", "bad")
  .transform((s) => s.length)
  .refine((n) => n < 5, "long");

// ---- fuzz-only targets (their inputs are routed here so other schemas keep a clean signal) ------------------
/** Numbers whose JS `String()` is not plain digits: exponent notation (>= 1e21, < 1e-6) and integers above 2^53. */
export const strCoerceNumberFormatSchema = z.coerce.string();
/** Long 0x/0o/0b strings: JS rounds the exact value once; a digit-by-digit fold rounds many times. */
export const numCoerceRadixSchema = z.coerce.number();
/** Decimals that need all 17 digits (x.5 between 2^51 and 2^52): JS reads them exactly, serde_json by default not always. */
export const numIntParseSchema = z.number().int();
/** Catastrophic backtracking in JS; linear in Rust. Fuzzed with short inputs only (Zod would hang). */
export const reCatastrophicSchema = z.string().regex(/^(a+)+$/);
/** Many datetimes in one payload (hostile tests time it). */
export const arrDatetimesSchema = z.array(z.string().datetime({ offset: true }));
