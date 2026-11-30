import type { ZodTypeAny } from "zod";
import { IR_VERSION, type Ir, type Node } from "./ir.js";

/** What is read from `_def` (internal to Zod 3: if it changes, the exporter fails instead of exporting wrong). */
interface Check {
  kind: string;
  value?: unknown;
  message?: string;
  inclusive?: boolean;
  regex?: RegExp;
  offset?: boolean;
  local?: boolean;
  precision?: number | null;
}
interface Def {
  typeName: string;
  coerce?: boolean;
  checks?: Check[];
  values?: string[];
  value?: unknown;
  options?: ZodTypeAny[];
  shape?: () => Record<string, ZodTypeAny>;
  unknownKeys?: string;
  catchall?: ZodTypeAny;
  type?: ZodTypeAny;
  minLength?: unknown;
  maxLength?: unknown;
  exactLength?: unknown;
  innerType?: ZodTypeAny;
  defaultValue?: () => unknown;
  schema?: ZodTypeAny;
  effect?: { type: string };
}

function need<T>(value: T | undefined, what: string): T {
  if (value === undefined) throw new Error(`Missing ${what} in the Zod definition`);
  return value;
}

const snake = (value: string): string =>
  value
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/[^A-Za-z0-9]+/g, "_")
    .toLowerCase();

/** `contactTypeSchema` -> `ContactType`. */
function typeName(exportName: string): string {
  const base = exportName.replace(/Schema$/, "");
  return base.charAt(0).toUpperCase() + base.slice(1);
}

/** Duck-typed so a second copy of Zod in `node_modules` does not break `instanceof`. */
function isZodType(value: unknown): value is ZodTypeAny {
  return typeof value === "object" && value !== null && "_def" in value && "safeParse" in value;
}

/** Named schemas of a module: exported once (`defs`), every other use cites them (`ref`). */
class Registry {
  readonly defs: Record<string, Node> = {};

  constructor(private readonly names: Map<ZodTypeAny, string>) {}

  ref(schema: ZodTypeAny, inside: string): Node | undefined {
    const name = this.names.get(schema);
    if (!name || name === inside) return undefined;
    if (!this.defs[name]) {
      this.defs[name] = { t: "pending" };
      this.defs[name] = new Walker(name, this).visit(schema, []);
    }
    return { t: "ref", name };
  }
}

class Walker {
  /** How many hooks of each kind each path has so far (inner ones first: the first declared `refine` is 0). */
  private readonly counters = new Map<string, number>();

  constructor(
    private readonly schemaName: string,
    private readonly registry: Registry,
  ) {}

  private hookName(pathParts: string[], effect: string): string {
    const kind = effect === "refinement" ? "refine" : effect;
    const base = [snake(this.schemaName), ...pathParts.map(snake), kind].join("__");
    const n = this.counters.get(base) ?? 0;
    this.counters.set(base, n + 1);
    return `${base}_${String(n)}`;
  }

  visit(schema: ZodTypeAny, pathParts: string[]): Node {
    const ref = this.registry.ref(schema, this.schemaName);
    if (ref) return ref;
    const def = schema._def as Def;
    const where = [this.schemaName, ...pathParts].join(".");
    switch (def.typeName) {
      case "ZodString":
        return {
          t: "string",
          coerce: def.coerce === true,
          checks: need(def.checks, "checks").map((c) => stringCheck(c, where)),
        };
      case "ZodNumber":
        return {
          t: "number",
          coerce: def.coerce === true,
          checks: need(def.checks, "checks").map((c) => numberCheck(c, where)),
        };
      case "ZodBoolean":
        return { t: "boolean", coerce: def.coerce === true };
      case "ZodEnum":
        return { t: "enum", values: need(def.values, "values") };
      case "ZodLiteral":
        return { t: "literal", value: def.value };
      case "ZodUnion":
        return {
          t: "union",
          options: need(def.options, "options").map((o, i) => this.visit(o, [...pathParts, `opt${String(i)}`])),
        };
      case "ZodObject": {
        if ((def.catchall?._def as Def | undefined)?.typeName !== "ZodNever") {
          throw new Error(`${where}: catchall is not supported`);
        }
        if (def.unknownKeys !== "strip" && def.unknownKeys !== "strict") {
          throw new Error(`${where}: .${String(def.unknownKeys)}() is not supported (only strip and strict)`);
        }
        return {
          t: "object",
          unknownKeys: def.unknownKeys,
          shape: Object.entries(need(def.shape, "shape")()).map(([key, value]) => ({
            key,
            node: this.visit(value, [...pathParts, key]),
          })),
        };
      }
      case "ZodArray":
        return {
          t: "array",
          item: this.visit(need(def.type, "type"), [...pathParts, "item"]),
          min: def.minLength,
          max: def.maxLength,
          exact: def.exactLength,
        };
      case "ZodOptional":
        return { t: "optional", inner: this.visit(need(def.innerType, "innerType"), pathParts) };
      case "ZodNullable":
        return { t: "nullable", inner: this.visit(need(def.innerType, "innerType"), pathParts) };
      case "ZodDefault":
        return {
          t: "default",
          value: need(def.defaultValue, "defaultValue")(),
          inner: this.visit(need(def.innerType, "innerType"), pathParts),
        };
      case "ZodEffects": {
        const effect = need(def.effect, "effect").type;
        const inner = this.visit(need(def.schema, "schema"), pathParts);
        return { t: "effects", effect, hook: this.hookName(pathParts, effect), inner };
      }
      default:
        throw new Error(`${where}: ${def.typeName} is not supported by zodiac-rs yet`);
    }
  }
}

function stringCheck(c: Check, where: string): Record<string, unknown> {
  const message = c.message ?? null;
  switch (c.kind) {
    case "min":
    case "max":
    case "length":
    case "startsWith":
    case "endsWith":
      return { kind: c.kind, value: c.value, message };
    case "email":
    case "uuid":
      return { kind: c.kind, message };
    case "regex": {
      const regex = need(c.regex, "regex");
      return { kind: "regex", source: regex.source, flags: regex.flags, message };
    }
    case "datetime":
      return {
        kind: "datetime",
        offset: c.offset ?? false,
        local: c.local ?? false,
        precision: c.precision ?? null,
        message,
      };
    case "trim":
    case "toLowerCase":
    case "toUpperCase":
      return { kind: c.kind };
    default:
      throw new Error(`${where}: z.string().${c.kind}() is not supported by zodiac-rs yet`);
  }
}

function numberCheck(c: Check, where: string): Record<string, unknown> {
  const message = c.message ?? null;
  switch (c.kind) {
    case "int":
    case "finite":
      return { kind: c.kind, message };
    case "min":
    case "max":
      return { kind: c.kind, value: c.value, inclusive: c.inclusive, message };
    default:
      throw new Error(`${where}: z.number().${c.kind}() is not supported by zodiac-rs yet`);
  }
}

/** Options of {@link exportModule}. */
export interface ExportModuleOptions {
  /** Name of the module: the IR file is `<module>.json` and the Rust file `<module>.rs`. */
  module: string;
  /**
   * The module's exports (`import * as schemas from "./schemas.js"`). Every Zod schema in it becomes a named
   * definition (type `contactTypeSchema` -> `ContactType`) that other schemas cite by reference.
   */
  namespace?: Record<string, unknown>;
  /** The schemas to generate Rust for. The key is the name of the Rust type. */
  schemas: Record<string, ZodTypeAny>;
}

/**
 * Walks real Zod 3 schemas into the JSON IR.
 *
 * Unlike JSON Schema, the IR keeps `coerce`, `trim`, custom messages and where there is a
 * `refine`/`transform`/`preprocess`. Those three are functions and cannot be exported: each becomes a
 * named hook (see `docs/ir.md`) that you write in Rust.
 *
 * @throws if a schema uses something zodiac-rs does not support (the message names the schema path).
 */
export function exportModule(options: ExportModuleOptions): Ir {
  const names = new Map<ZodTypeAny, string>();
  for (const [exportName, value] of Object.entries(options.namespace ?? {})) {
    if (isZodType(value)) names.set(value, typeName(exportName));
  }
  for (const [name, schema] of Object.entries(options.schemas)) names.set(schema, name);
  const registry = new Registry(names);
  const schemas = Object.entries(options.schemas).map(([name, schema]) => ({
    name,
    node: new Walker(name, registry).visit(schema, []),
  }));
  return { irVersion: IR_VERSION, module: options.module, defs: registry.defs, schemas };
}
