// CLI: compare deterministic AST extraction of a TS source against golden
// catalog/chroma.json. Usage:
//   node --experimental-strip-types tools/catalog/check.ts [optional-path-to-original-ts]
// Default input is the vendored catalog/legacy.ts fixture. Exits non-zero on
// any mismatch or extraction rejection. Never executes the input.
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { extractCatalog } from "./extract.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const goldenPath = resolve(root, "catalog", "chroma.json");
const defaultInput = resolve(root, "catalog", "legacy.ts");

function canonicalize(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(canonicalize);
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
        .map(([k, v]) => [k, canonicalize(v)]),
    );
  }
  return value;
}

const inputPath = resolve(process.argv[2] ?? defaultInput);
const label = inputPath;
let source: string;
try {
  source = readFileSync(inputPath, "utf8");
} catch (err) {
  console.error(`FAIL ${label}: cannot read file (${(err as Error).message})`);
  process.exit(1);
}

let extracted;
try {
  extracted = extractCatalog(source, label);
} catch (err) {
  console.error(`FAIL ${label}: ${(err as Error).message}`);
  process.exit(1);
}

if (extracted.categories.length !== 6) {
  console.error(
    `FAIL ${label}: expected 6 categories, got ${extracted.categories.length}`,
  );
  process.exit(1);
}
if (extracted.providers.length !== 9) {
  console.error(
    `FAIL ${label}: expected 9 providers, got ${extracted.providers.length}`,
  );
  process.exit(1);
}

const golden = JSON.parse(readFileSync(goldenPath, "utf8"));
const a = JSON.stringify(canonicalize(extracted));
const b = JSON.stringify(canonicalize(golden));
if (a !== b) {
  // Show the first provider/category index that differs to keep output small.
  const ec = extracted.categories as unknown[];
  const gc = (golden.categories ?? []) as unknown[];
  const ep = extracted.providers as unknown[];
  const gp = (golden.providers ?? []) as unknown[];
  let hint = "";
  const ci = ec.findIndex(
    (c, i) => JSON.stringify(canonicalize(c)) !== JSON.stringify(canonicalize(gc[i])),
  );
  const pi = ep.findIndex(
    (p, i) => JSON.stringify(canonicalize(p)) !== JSON.stringify(canonicalize(gp[i])),
  );
  if (ec.length !== gc.length) hint = `categories length ${ec.length} vs ${gc.length}`;
  else if (ci >= 0) hint = `first category diff at index ${ci}`;
  else if (ep.length !== gp.length) hint = `providers length ${ep.length} vs ${gp.length}`;
  else if (pi >= 0) hint = `first provider diff at index ${pi}`;
  console.error(`FAIL ${label}: extraction does not match ${goldenPath} (${hint})`);
  process.exit(1);
}

console.log(
  `PASS ${label}: 6 categories, 9 providers match ${goldenPath}`,
);
