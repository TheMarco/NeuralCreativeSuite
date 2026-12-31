// Deterministic TypeScript-AST extraction of the pinned marketplace catalog.
// Parses source with the TypeScript compiler API and accepts only literals:
// no execution, no imports, no identifiers/aliases, spreads, or calls.
import * as ts from "typescript";

export interface Catalog {
  categories: Array<{ id: string; label: string }>;
  providers: Array<Record<string, string | number | boolean | null | string[]>>;
}

const CATEGORY_FIELDS = ["id", "label"] as const;
const PROVIDER_REQUIRED = [
  "id",
  "name",
  "providerHint",
  "tagline",
  "description",
  "category",
  "capabilities",
  "pricingTier",
  "pricingSummary",
  "typicalUsdPerRun",
  "transport",
  "url",
  "authMode",
  "keysUrl",
  "headerKey",
  "headerPrefix",
  "placeholderKey",
  "accent",
  "monogram",
] as const;
const PROVIDER_OPTIONAL = ["featured", "isLocalComfy"] as const;
const PROVIDER_FIELDS = new Set<string>([...PROVIDER_REQUIRED, ...PROVIDER_OPTIONAL]);

const PROVIDER_CATEGORIES = new Set([
  "image-gen",
  "edit-inpaint",
  "upscale-relight",
  "3d-motion",
  "local",
]);
const PRICING_TIERS = new Set(["free-local", "pay-per-run", "credits", "freemium"]);
const TRANSPORTS = new Set(["http", "stdio"]);
const AUTH_MODES = new Set(["oauth", "apikey", "none"]);

export class ExtractionError extends Error {}

function fail(label: string, msg: string): never {
  throw new ExtractionError(`${label}: ${msg}`);
}

function expectStringLiteral(
  label: string,
  expr: ts.Expression,
  field: string,
): string {
  if (ts.isStringLiteral(expr)) {
    return expr.text;
  }
  return fail(label, `field "${field}" must be a string literal`);
}

function expectStringArray(
  label: string,
  expr: ts.Expression,
  field: string,
): string[] {
  if (!ts.isArrayLiteralExpression(expr)) {
    return fail(label, `field "${field}" must be an array literal of strings`);
  }
  return expr.elements.map((el) => expectStringLiteral(label, el, `${field}[]`));
}

function expectNumberOrNull(
  label: string,
  expr: ts.Expression,
  field: string,
): number | null {
  if (expr.kind === ts.SyntaxKind.NullKeyword) return null;
  if (ts.isNumericLiteral(expr)) return Number(expr.text);
  if (
    ts.isPrefixUnaryExpression(expr) &&
    (expr.operator === ts.SyntaxKind.MinusToken ||
      expr.operator === ts.SyntaxKind.PlusToken) &&
    ts.isNumericLiteral(expr.operand)
  ) {
    return Number(expr.getText());
  }
  return fail(label, `field "${field}" must be a number or null literal`);
}

function expectBoolean(
  label: string,
  expr: ts.Expression,
  field: string,
): boolean {
  if (expr.kind === ts.SyntaxKind.TrueKeyword) return true;
  if (expr.kind === ts.SyntaxKind.FalseKeyword) return false;
  return fail(label, `field "${field}" must be a boolean literal`);
}

function objectEntries(
  label: string,
  obj: ts.ObjectLiteralExpression,
): Array<[string, ts.Expression]> {
  const out: Array<[string, ts.Expression]> = [];
  for (const prop of obj.properties) {
    if (!ts.isPropertyAssignment(prop)) {
      // Shorthand, spread, methods, accessors, computed names are aliases/code.
      return fail(label, "only plain key: literal entries are allowed (no spread, shorthand, or methods)");
    }
    const name = prop.name;
    if (ts.isIdentifier(name)) {
      out.push([name.text, prop.initializer]);
    } else if (ts.isStringLiteral(name) || ts.isNumericLiteral(name)) {
      out.push([name.text, prop.initializer]);
    } else {
      return fail(label, "computed property names are not allowed");
    }
  }
  return out;
}

function findConstArray(
  label: string,
  sf: ts.SourceFile,
  varName: string,
): ts.ArrayLiteralExpression {
  const matches: ts.ArrayLiteralExpression[] = [];
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue;
    for (const decl of stmt.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || decl.name.text !== varName) continue;
      if (decl.initializer && ts.isArrayLiteralExpression(decl.initializer)) {
        matches.push(decl.initializer);
      } else {
        return fail(label, `${varName} initializer must be an array literal`);
      }
    }
  }
  if (matches.length === 0) return fail(label, `missing ${varName} declaration`);
  if (matches.length > 1) return fail(label, `duplicate ${varName} declaration`);
  return matches[0]!;
}

function extractCategories(label: string, arr: ts.ArrayLiteralExpression) {
  const categories: Array<{ id: string; label: string }> = [];
  const seen = new Set<string>();
  for (const el of arr.elements) {
    if (!ts.isObjectLiteralExpression(el)) {
      fail(label, "MARKETPLACE_CATEGORIES entries must be object literals (no aliases)");
    }
    const entries = objectEntries(label, el as ts.ObjectLiteralExpression);
    const keys = entries.map(([k]) => k);
    for (const k of keys) {
      if (!(CATEGORY_FIELDS as readonly string[]).includes(k)) {
        fail(label, `unknown category field "${k}"`);
      }
    }
    for (const k of CATEGORY_FIELDS) {
      if (!keys.includes(k)) fail(label, `category missing field "${k}"`);
    }
    const obj = Object.fromEntries(entries) as Record<string, ts.Expression>;
    const id = expectStringLiteral(label, obj["id"]!, "id");
    const text = expectStringLiteral(label, obj["label"]!, "label");
    if (seen.has(id)) fail(label, `duplicate category id "${id}"`);
    seen.add(id);
    categories.push({ id, label: text });
  }
  return { categories, seen };
}

function extractProviders(
  label: string,
  arr: ts.ArrayLiteralExpression,
  categoryIds: Set<string>,
) {
  const providers: Catalog["providers"] = [];
  const seen = new Set<string>();
  for (const el of arr.elements) {
    if (!ts.isObjectLiteralExpression(el)) {
      fail(label, "MARKETPLACE_PROVIDERS entries must be object literals (no aliases)");
    }
    const entries = objectEntries(label, el as ts.ObjectLiteralExpression);
    const out: Record<string, string | number | boolean | null | string[]> = {};
    for (const [k, v] of entries) {
      if (!PROVIDER_FIELDS.has(k)) fail(label, `unknown provider field "${k}"`);
      if (k in out) fail(label, `duplicate provider field "${k}"`);
      if (k === "capabilities") out[k] = expectStringArray(label, v, k);
      else if (k === "typicalUsdPerRun") out[k] = expectNumberOrNull(label, v, k);
      else if (k === "featured" || k === "isLocalComfy") out[k] = expectBoolean(label, v, k);
      else out[k] = expectStringLiteral(label, v, k);
    }
    for (const k of PROVIDER_REQUIRED) {
      if (!(k in out)) fail(label, `provider missing field "${k}"`);
    }
    const id = out["id"] as string;
    if (seen.has(id)) fail(label, `duplicate provider id "${id}"`);
    seen.add(id);
    const category = out["category"] as string;
    if (!PROVIDER_CATEGORIES.has(category)) {
      fail(label, `provider "${id}" has unknown category "${category}"`);
    }
    if (!categoryIds.has(category)) {
      fail(label, `provider "${id}" category "${category}" not in MARKETPLACE_CATEGORIES`);
    }
    if (typeof out["typicalUsdPerRun"] !== "number" && out["typicalUsdPerRun"] !== null) {
      fail(label, `provider "${id}" typicalUsdPerRun must be number or null`);
    }
    if (!PRICING_TIERS.has(out["pricingTier"] as string)) {
      fail(label, `provider "${id}" has unknown pricingTier`);
    }
    if (!TRANSPORTS.has(out["transport"] as string)) {
      fail(label, `provider "${id}" has unknown transport`);
    }
    if (!AUTH_MODES.has(out["authMode"] as string)) {
      fail(label, `provider "${id}" has unknown authMode`);
    }
    providers.push({ ...out, definitionId: `chroma.${id}` });
  }
  return providers;
}

/** Parse TS source text and extract the pinned catalog. Never executes it. */
export function extractCatalog(sourceText: string, label = "source"): Catalog {
  const sf = ts.createSourceFile(
    "catalog-input.ts",
    sourceText,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TS,
  );
  const categoriesArr = findConstArray(label, sf, "MARKETPLACE_CATEGORIES");
  const providersArr = findConstArray(label, sf, "MARKETPLACE_PROVIDERS");
  const { categories, seen } = extractCategories(label, categoriesArr);
  const providers = extractProviders(label, providersArr, seen);
  return { categories, providers };
}
