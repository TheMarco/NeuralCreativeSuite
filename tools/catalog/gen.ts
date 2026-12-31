// One-shot golden generator: extracts the pinned catalog from a TS source
// (default: catalog/legacy.ts fixture) and writes catalog/chroma.json.
// Usage: node --experimental-strip-types tools/catalog/gen.ts [optional-ts-path]
import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { extractCatalog } from "./extract.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const input = resolve(process.argv[2] ?? resolve(root, "catalog", "legacy.ts"));
const { readFileSync } = await import("node:fs");
const catalog = extractCatalog(readFileSync(input, "utf8"), input);
const out = resolve(root, "catalog", "chroma.json");
writeFileSync(out, JSON.stringify(catalog, null, 2) + "\n");
console.log(`wrote ${out}: ${catalog.categories.length} categories, ${catalog.providers.length} providers`);
