/**
 * Exports the Zod schemas to `ir/basic.json` and records Zod's answer for every case in
 * `tests/cases/basic.json` into `tests/expected/basic.json`.
 *
 * Run it with `pnpm --filter zodiac-rs-example-basic export`.
 */
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { type Cases, exportModule, recordCases } from "@digitaltax/zodiac-rs";
import * as namespace from "../schemas/index.js";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const schemas = {
  Address: namespace.addressSchema,
  CreateUser: namespace.createUserSchema,
  ListUsersQuery: namespace.listUsersQuerySchema,
  DateRange: namespace.dateRangeSchema,
};

const ir = exportModule({ module: "basic", namespace, schemas });
await mkdir(path.join(root, "ir"), { recursive: true });
await writeFile(path.join(root, "ir", "basic.json"), `${JSON.stringify(ir, null, 2)}\n`);

const cases = JSON.parse(await readFile(path.join(root, "tests/cases/basic.json"), "utf8")) as Cases;
await mkdir(path.join(root, "tests/expected"), { recursive: true });
await writeFile(path.join(root, "tests/expected/basic.json"), `${JSON.stringify(recordCases(schemas, cases), null, 2)}\n`);
