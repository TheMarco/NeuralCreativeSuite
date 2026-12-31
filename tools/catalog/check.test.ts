// Rejection + golden-match tests for the deterministic catalog extractor.
// Run: node --experimental-strip-types tools/catalog/check.test.ts
// (or npm test --prefix tools/catalog). Never executes the parsed sources.
import { strict as assert } from "node:assert";
import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import { extractCatalog, ExtractionError } from "./extract.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const goldenPath = resolve(root, "catalog", "chroma.json");
const fixturePath = resolve(root, "catalog", "legacy.ts");
// Cross-check a separate Chroma checkout only when explicitly supplied.
const ORIGINAL = process.env.NEURAL_CHROMA_CATALOG ?? "";

const golden = JSON.parse(readFileSync(goldenPath, "utf8"));

function decl(varName: string, value: string): string {
  return `export const ${varName} = ${value};\n`;
}

function goodSource(
  categories = golden.categories.map(({ id, label }: { id: string; label: string }) => ({ id, label })),
  providers = golden.providers.map((p: Record<string, unknown>) => {
    const { definitionId: _drop, ...rest } = p;
    return rest;
  }),
): string {
  return (
    decl("MARKETPLACE_CATEGORIES", JSON.stringify(categories)) +
    decl("MARKETPLACE_PROVIDERS", JSON.stringify(providers))
  );
}

function rejects(name: string, source: string, pattern: RegExp): void {
  assert.throws(() => extractCatalog(source, name), (err) => {
    assert.ok(err instanceof ExtractionError, `expected ExtractionError, got ${err}`);
    assert.match((err as Error).message, pattern);
    return true;
  }, `case "${name}" should be rejected`);
}

describe("golden catalog", () => {
  it("has 6 categories and 9 providers with chroma.* definitionIds", () => {
    assert.equal(golden.categories.length, 6);
    assert.equal(golden.providers.length, 9);
    for (const p of golden.providers) {
      assert.equal(p.definitionId, `chroma.${p.id}`);
    }
  });

  it("local entry keeps exact loopback URL, free-local pricing, and flags", () => {
    const local = golden.providers.find((p: { id: string }) => p.id === "comfyui-local");
    assert.ok(local, "comfyui-local present");
    assert.equal(local.url, "http://127.0.0.1:8188");
    assert.equal(local.pricingTier, "free-local");
    assert.equal(local.typicalUsdPerRun, 0);
    assert.equal(local.authMode, "none");
    assert.equal(local.isLocalComfy, true);
    assert.equal(local.featured, true);
  });

  it("vendored fixture extracts exactly to golden", () => {
    const source = readFileSync(fixturePath, "utf8");
    assert.deepEqual(extractCatalog(source, fixturePath), golden);
  });

  it("fixture holds exactly the two exported declarations and no imports", () => {
    const source = readFileSync(fixturePath, "utf8");
    assert.equal((source.match(/^export const /gm) ?? []).length, 2);
    assert.ok(!/^import /m.test(source), "fixture must not contain imports");
  });

  it("read-only original extracts exactly to golden", { skip: !existsSync(ORIGINAL) }, () => {
    const source = readFileSync(ORIGINAL, "utf8");
    assert.deepEqual(extractCatalog(source, ORIGINAL), golden);
  });
});

describe("rejection", () => {
  it("rejects identifier alias entries and non-literal values", () => {
    rejects(
      "alias entry",
      decl("MARKETPLACE_CATEGORIES", JSON.stringify(golden.categories)) +
        `const extra = ${JSON.stringify(golden.providers[0])};\n` +
        decl("MARKETPLACE_PROVIDERS", `[extra]`),
      /object literals|aliases/,
    );
    const nonLiteral = goodSource().replace(
      `"typicalUsdPerRun":0.035`,
      `"typicalUsdPerRun":DEFAULT_PRICE`,
    );
    rejects("identifier value", nonLiteral, /number or null literal/);
  });

  it("rejects spreads, calls, and template substitutions", () => {
    rejects(
      "spread",
      decl("MARKETPLACE_CATEGORIES", JSON.stringify(golden.categories)) +
        decl("MARKETPLACE_PROVIDERS", `[{...${JSON.stringify(golden.providers[0])}}]`),
      /plain key/,
    );
    rejects(
      "call",
      goodSource().replace(
        `"url":"https://mcp.fal.ai/mcp-relay"`,
        `"url":getUrl("fal")`,
      ),
      /string literal/,
    );
    rejects(
      "template substitution",
      decl(
        "MARKETPLACE_CATEGORIES",
        `[{ id: \`all\`, label: "All Providers" }]`,
      ) + decl("MARKETPLACE_PROVIDERS", JSON.stringify(
        golden.providers.map((p: Record<string, unknown>) => {
          const { definitionId: _d, ...rest } = p;
          return rest;
        }),
      )),
      /string literal/,
    );
  });

  it("rejects duplicates, unknown/missing fields, and mismatched IDs", () => {
    const cats = [...golden.categories, golden.categories[0]];
    rejects(
      "duplicate category",
      goodSource(cats),
      /duplicate category id/,
    );
    const provs = [
      ...golden.providers.map((p: Record<string, unknown>) => {
        const { definitionId: _d, ...rest } = p;
        return rest;
      }),
    ];
    rejects(
      "duplicate provider",
      goodSource(golden.categories, [...provs, provs[0]]),
      /duplicate provider id/,
    );
    rejects(
      "unknown field",
      goodSource().replace(
        `"monogram":"f"`,
        `"monogram":"f","evil":1`,
      ),
      /unknown provider field/,
    );
    rejects(
      "missing field",
      goodSource().replace(`"authMode":"oauth",`, ``),
      /missing field/,
    );
    rejects(
      "mismatched category",
      goodSource().replace(`"category":"image-gen"`, `"category":"nope"`),
      /unknown category/,
    );
    rejects(
      "sourced definitionId",
      goodSource().replace(
        `"monogram":"f"`,
        `"monogram":"f","definitionId":"chroma.evil"`,
      ),
      /unknown provider field/,
    );
  });
});
