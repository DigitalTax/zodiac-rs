/**
 * Exports `schemas/index.ts` to `ir/adversarial.json` and records Zod's answer for the hand-written cases
 * (`tests/cases/adversarial.json`) and the runtime cases (`tests/runtime/cases/runtime.json`).
 *
 * Run it with `pnpm --filter zodiac-rs-example-adversarial export`.
 */
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { type Cases, exportModule } from "@digitaltax/zodiac-rs";
import { record } from "./record.js";
import { namespace, schemas } from "./schemas.js";
import { runtimeSchemas } from "./runtime-schemas.js";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`;

const ir = exportModule({ module: "adversarial", namespace, schemas });
await mkdir(path.join(root, "ir"), { recursive: true });
await writeFile(path.join(root, "ir", "adversarial.json"), json(ir));

for (const [dir, module, map] of [
  ["tests", "adversarial", schemas],
  ["tests/runtime", "runtime", runtimeSchemas],
] as const) {
  const cases = JSON.parse(await readFile(path.join(root, dir, "cases", `${module}.json`), "utf8")) as Cases;
  await mkdir(path.join(root, dir, "expected"), { recursive: true });
  await writeFile(path.join(root, dir, "expected", `${module}.json`), json(record(map, cases)));
}
