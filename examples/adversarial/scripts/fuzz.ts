/**
 * Differential fuzzing: generates seeded inputs for every schema in `schemas/index.ts`, records Zod's answer
 * and writes `tests/fuzz/{cases,expected}/adversarial.json` (git-ignored). `cargo test --test fuzz` then
 * replays them through the generated Rust.
 *
 * Deterministic: `FUZZ_SEED` (default 20261130) and `FUZZ_ITERATIONS` per schema (default 300).
 * Run it with `pnpm --filter zodiac-rs-example-adversarial fuzz`.
 */
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { ZodTypeAny } from "zod";
import { record } from "./record.js";
import { schemas } from "./schemas.js";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const seed = Number(process.env.FUZZ_SEED ?? 20261130);
const iterations = Number(process.env.FUZZ_ITERATIONS ?? 300);

/** mulberry32: small, fast and the same everywhere. */
function rng(s: number): () => number {
  let a = s >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
let rand = rng(seed);
const int = (n: number): number => Math.floor(rand() * n);
const pick = <T>(xs: readonly T[]): T => xs[int(xs.length)] as T;
const chance = (p: number): boolean => rand() < p;

// ---- edge pools -------------------------------------------------------------------------------------------
const spaces = [" ", "\t", "\n", "\r", "\u000b", "\u000c", " ", "﻿", "\u0085", " ", " ", " ", " ", " ", " ", " ", "　", "᠎", "​"];
const atoms = ["a", "Z", "z", "0", "9", "_", "-", ".", ",", "@", "+", "'", "\"", "\\", "/", ":", "&", "~", "{", "}", "p", "u", "A", "ß", "İ", "ı", "ſ", "K", "é", "é", "ñ", "Σ", "ς", "λ", "٣", "１", "😀", "🇪🇸", "👨‍👩‍👧", "\u{20000}", "\u0000", "\u0002", "\u007f", "‮"];
const numericStrings = ["", " ", "0", "-0", "+0", "1", " 1 ", " 1 ", "﻿1", "\u00851", "1.5", ".5", "5.", ".", "+.5", "-.5", "1e3", "1E3", "1e+3", "1e-3", "1e", "e1", "1e309", "-1e309", "1e-400", "Infinity", "-Infinity", "+Infinity", "infinity", "inf", "NaN", "nan", "0x1F", "0X1f", "0x", "-0x10", "+0x10", "0o17", "0O7", "0o8", "0b101", "0B1", "0b2", "00x1", "1_000", "1,5", "١٢", "１２", "0x1FFFFFFFFFFFFF", "9007199254740993", "100", "101", "99.999", "abc", "true", "false", "null", "[]", "{}"];
const numbers = [0, -0, 1, -1, 2, 5, 9, 10, 11, 100, 101, 0.5, 1.5, -1.5, 2.5, 2.4999999999999996, 0.1, 0.09, 0.3, 0.30000000000000004, 0.1 + 0.2, 100.0000001, 5e-324, -5e-324, 1e-7, 1e21, -1e21, 1e20, 2 ** 31, 2 ** 53, 2 ** 53 + 2, -(2 ** 53), 1.7976931348623157e308, -1.7976931348623157e308, 123456.789, 1e-6];
const datetimes = ["2026-11-30T10:00:00Z", "2026-11-30T10:00:00.123Z", "2026-11-30T10:00Z", "2026-11-30T10:00:00+01:00", "2026-11-30T10:00:00+0100", "2026-11-30T10:00:00", "2024-02-29T00:00:00Z", "2025-02-29T00:00:00Z", "2000-02-29T00:00:00.1Z", "1900-02-29T00:00:00Z", "2026-12-31T23:59:59.999999Z", "2026-11-30T24:00:00Z", "2026-11-30T23:59:60Z", "2026-04-31T10:00:00Z", "2026-11-30T10:00:00.12Z", "2026-11-30T10:00:00-14:00"];
const shapes = ["123e4567-e89b-12d3-a456-426614174000", "00000000-0000-0000-0000-000000000000", "ana@digitaltax.es", ".a@digitaltax.es", "a..b@digitaltax.es", "a@digitaltax.e", "https://digitaltax.es/x", "cat", "a cat", "cats", "dog", "ab", "abxyz", "xyz", "yes", "no", "on", "off", "draft", "sent", "paid", "1abc", "with space", "ñandú", "UPPER", "a'b", "a,b", "a,,b", "a b", "bad", "uu", "p{L}", "A", "a&b", "+", "-"];

function text(): string {
  switch (int(8)) {
    case 0:
      return pick(numericStrings);
    case 1:
      return pick(datetimes);
    case 2:
      return pick(shapes);
    case 3: {
      // mutate a known shape: drop, duplicate or replace one UTF-16 unit, change case, pad with spaces
      const s = pick([...datetimes, ...shapes]);
      const i = int(s.length + 1);
      const m = int(5);
      if (m === 0) return s.slice(0, i) + s.slice(i + 1);
      if (m === 1) return s.slice(0, i) + pick(atoms) + s.slice(i);
      if (m === 2) return s.toUpperCase();
      if (m === 3) return pick(spaces) + s + pick(spaces);
      return s + s;
    }
    case 4:
      if (chance(0.1)) return "a".repeat(int(3) === 0 ? 10_000 : 300) + pick(atoms);
      return pick(spaces).repeat(1 + int(3)) + pick(atoms) + pick(spaces).repeat(int(3));
    default: {
      let s = "";
      const n = int(7);
      for (let i = 0; i < n; i++) s += chance(0.2) ? pick(spaces) : pick(atoms);
      return s;
    }
  }
}

function num(): number {
  if (chance(0.5)) return pick(numbers);
  if (chance(0.5)) return int(200) - 50;
  return (rand() - 0.5) * 10 ** (int(30) - 10);
}

const keys = ["a", "b", "x", "z", "y", "9", "10", "__proto__", "constructor", "toString", "type", "kebab-key", "", "ñ", "😀"];
function junk(depth = 0): unknown {
  switch (depth > 3 ? int(4) : int(7)) {
    case 0:
      return null;
    case 1:
      return chance(0.5);
    case 2:
      return num();
    case 3:
      return text();
    case 4: {
      const out: unknown[] = [];
      for (let i = int(4); i > 0; i--) out.push(junk(depth + 1));
      return out;
    }
    default: {
      const out: Record<string, unknown> = {};
      for (let i = int(4); i > 0; i--) out[pick(keys)] = junk(depth + 1);
      return out;
    }
  }
}

/** For `z.coerce.*`: whatever `Number()`/`String()`/`Boolean()` might trip on. */
function coercible(): unknown {
  switch (int(6)) {
    case 0:
      return pick(numericStrings);
    case 1:
      return num();
    case 2: {
      let v: unknown = pick(numericStrings);
      for (let i = int(4); i > 0; i--) v = [v];
      return v;
    }
    case 3:
      return [pick(numericStrings), ...(chance(0.5) ? [null] : [])];
    case 4:
      return pick([null, true, false, [], {}, [null], [[]], [true]]);
    default:
      return junk();
  }
}

interface Def {
  typeName: string;
  coerce?: boolean;
  innerType?: ZodTypeAny;
  schema?: ZodTypeAny;
  type?: ZodTypeAny;
  values?: string[];
  options?: ZodTypeAny[];
  value?: unknown;
  shape?: () => Record<string, ZodTypeAny>;
}

/** A value near what `schema` accepts, mutated often enough to hit every error path. */
function near(schema: ZodTypeAny, depth = 0): unknown {
  if (chance(0.12)) return junk(depth);
  const def = schema._def as Def;
  switch (def.typeName) {
    case "ZodString":
      return def.coerce ? coercible() : text();
    case "ZodNumber":
      return def.coerce ? coercible() : num();
    case "ZodBoolean":
      return def.coerce ? coercible() : chance(0.5);
    case "ZodEnum": {
      const v = pick(def.values ?? []);
      return chance(0.7) ? v : pick([v.toUpperCase(), `${v} `, v.normalize("NFD"), ""]);
    }
    case "ZodUnion": {
      const v = String((pick(def.options ?? [])._def as Def).value);
      return chance(0.7) ? v : v.toUpperCase();
    }
    case "ZodObject": {
      const out: Record<string, unknown> = {};
      for (const [key, field] of Object.entries(def.shape?.() ?? {})) {
        const r = rand();
        if (r < 0.7) out[key] = near(field, depth + 1);
        else if (r < 0.8) out[key] = null;
        else if (r < 0.9) out[key] = junk(depth + 1);
        // else: absent
      }
      if (chance(0.2)) out[pick(keys)] = junk(depth + 1);
      return out;
    }
    case "ZodArray": {
      const out: unknown[] = [];
      for (let i = int(6); i > 0; i--) out.push(near(def.type as ZodTypeAny, depth + 1));
      return out;
    }
    case "ZodOptional":
    case "ZodNullable":
    case "ZodDefault":
      return chance(0.15) ? null : near(def.innerType as ZodTypeAny, depth);
    case "ZodEffects":
      return chance(0.2) ? text() : near(def.schema as ZodTypeAny, depth);
    default:
      return junk(depth);
  }
}

/** Regex schemas: mostly one or two raw atoms, the inputs where JS and Rust classes disagree. */
const reAtoms = (): string => pick(atoms) + (chance(0.5) ? pick(atoms) : "");

/** Targeted generators for the fuzz-only schemas. */
const special: Record<string, () => unknown> = {
  StrCoerceNumberFormat: () =>
    chance(0.3)
      ? pick([1, -1]) * (2 ** 53 + 2 * int(2 ** 20)) * 2 ** int(14)
      : pick([1, -1]) * (rand() + 1) * 10 ** (chance(0.5) ? 21 + int(287) : -7 - int(300)),
  ReCatastrophic: () => "a".repeat(int(12)) + pick(["", "!", "a", "b"]),
  NumIntParse: () =>
    chance(0.5) ? 2 ** 51 + int(2 ** 51) + 0.5 : Number((rand() * 10 ** int(16)).toPrecision(17)),
  NumCoerceRadix: () => {
    const [prefix, digits] = pick([
      ["0x", "0123456789abcdefABCDEF"],
      ["0o", "01234567"],
      ["0b", "01"],
    ] as const);
    let s = pick(["1", digits.slice(1, 2)]);
    for (let i = int(prefix === "0b" ? 90 : 30); i > 0; i--) s += pick([...digits]);
    return prefix + s;
  },
};

/** `String()` of these numbers is not plain digits in JS: routed to `StrCoerceNumberFormat` only (see below). */
const jsFormatted = (v: unknown): boolean =>
  typeof v === "number"
    ? /e/.test(String(v)) || (Number.isInteger(v) && Math.abs(v) > 2 ** 53)
    : Array.isArray(v)
      ? v.some(jsFormatted)
      : false;
const coercesToString = new Set(["StrCoerce", "StrCoerceMin"]);

const cases: Record<string, Record<string, unknown>> = {};
let rerouted = 0;
for (const [name, schema] of Object.entries(schemas)) {
  rand = rng(seed ^ hash(name)); // per-schema stream: adding a schema does not reshuffle the others
  const inputs: Record<string, unknown> = {};
  for (let i = 0; i < iterations; i++) {
    const gen = special[name] ?? (name.startsWith("Re") && chance(0.5) ? reAtoms : undefined);
    const input = gen ? gen() : near(schema);
    if (coercesToString.has(name) && jsFormatted(input)) rerouted++;
    else inputs[`#${String(i)}`] = input;
  }
  cases[name] = inputs;
}
console.log(`fuzz: ${String(rerouted)} exponent/2^53 inputs left to StrCoerceNumberFormat`);

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

// Zod must see exactly what Rust reads from the file (JSON.stringify turns -0 into 0, drops lone keys...).
const parsed = JSON.parse(JSON.stringify(cases)) as typeof cases;
// Inputs on which Zod itself throws instead of answering (e.g. `Number({ toString: 1 })` in z.coerce) have no
// answer to compare with: they are dropped and counted (a contract question, listed in the report).
const thrown: Record<string, number> = {};
for (const [name, inputs] of Object.entries(parsed)) {
  for (const [label, input] of Object.entries(inputs)) {
    try {
      schemas[name]?.safeParse(input);
    } catch {
      delete inputs[label];
      thrown[name] = (thrown[name] ?? 0) + 1;
    }
  }
}
if (Object.keys(thrown).length > 0) console.warn("fuzz: Zod threw (inputs dropped):", thrown);

// Documented gap (README: "integers above 2^53"): `int()` outputs beyond 2^53 are dropped, not compared.
const unsafeInt = (v: unknown): boolean =>
  typeof v === "number"
    ? Number.isInteger(v) && Math.abs(v) > 2 ** 53
    : typeof v === "object" && v !== null && Object.values(v).some(unsafeInt);
const hasInt = (schema: ZodTypeAny): boolean => JSON.stringify(schema._def, (_k, v: unknown) => v) .includes('"kind":"int"');
let gaps = 0;
for (const [name, inputs] of Object.entries(parsed)) {
  const schema = schemas[name];
  if (!schema || !hasInt(schema)) continue;
  for (const [label, input] of Object.entries(inputs)) {
    const result = schema.safeParse(input);
    if (result.success && unsafeInt(result.data)) {
      delete inputs[label];
      gaps++;
    }
  }
}
console.log(`fuzz: ${String(gaps)} int() outputs above 2^53 dropped (documented gap)`);
const text_ = JSON.stringify(parsed);
const dir = path.join(root, "tests", "fuzz");
await mkdir(path.join(dir, "cases"), { recursive: true });
await mkdir(path.join(dir, "expected"), { recursive: true });
await writeFile(path.join(dir, "cases", "adversarial.json"), text_);
await writeFile(path.join(dir, "expected", "adversarial.json"), JSON.stringify(record(schemas, parsed)));
console.log(`fuzz: seed ${String(seed)}, ${String(iterations)} inputs x ${String(Object.keys(schemas).length)} schemas`);
