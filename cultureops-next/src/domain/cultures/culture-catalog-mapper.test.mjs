import test from "node:test";
import assert from "node:assert/strict";
import { mapCultureCatalogRows } from "./culture-catalog-mapper.js";

const cultures = [
  { id: "c-1", code: "PLEU-001", culture_type: "broth", material_id: "m-1", created_at: "2026-11-28T10:00:00Z", metadata: { domain: "mycology" } },
  { id: "c-2", code: "GAN-002", culture_type: "agar", material_id: "m-2", created_at: "2026-11-21T10:00:00Z", metadata: { domain: "mycology" } }
];
const materials = [
  { id: "m-1", material_code: "LC-001", state: "active", generation: 2 },
  { id: "m-2", material_code: "AG-002", state: "archived", generation: 1 }
];
const cultureTypes = [
  { code: "broth", label: "Culture liquide" },
  { code: "agar", label: "Gélose" }
];

test("projects joined Supabase rows into stable catalogue view models", () => {
  assert.deepEqual(mapCultureCatalogRows(cultures, materials, cultureTypes), [
    { id: "c-1", code: "PLEU-001", cultureTypeCode: "broth", cultureTypeLabel: "Culture liquide", materialId: "m-1", materialCode: "LC-001", materialState: "active", generation: 2, createdAt: "2026-11-28T10:00:00Z", domain: "mycology" },
    { id: "c-2", code: "GAN-002", cultureTypeCode: "agar", cultureTypeLabel: "Gélose", materialId: "m-2", materialCode: "AG-002", materialState: "archived", generation: 1, createdAt: "2026-11-21T10:00:00Z", domain: "mycology" }
  ]);
});

test("does not mutate Supabase response rows", () => {
  const before = structuredClone({ cultures, materials, cultureTypes });
  mapCultureCatalogRows(cultures, materials, cultureTypes);
  assert.deepEqual({ cultures, materials, cultureTypes }, before);
});

test("rejects a culture whose linked material is missing", () => {
  assert.throws(
    () => mapCultureCatalogRows(cultures, [], cultureTypes),
    error => error.code === "CATALOG_RELATION_MISSING" && error.message.includes("PLEU-001")
  );
});

test("rejects an unknown culture type rather than inventing a label", () => {
  assert.throws(
    () => mapCultureCatalogRows(cultures, materials, []),
    error => error.code === "CATALOG_TYPE_UNKNOWN" && error.message.includes("broth")
  );
});

test("rejects duplicate related records to avoid ambiguous projections", () => {
  assert.throws(
    () => mapCultureCatalogRows(cultures, [...materials, materials[0]], cultureTypes),
    error => error.code === "CATALOG_RELATION_AMBIGUOUS"
  );
});

test("preserves null generation and unknown domain metadata", () => {
  const result = mapCultureCatalogRows(
    [{ ...cultures[0], metadata: {} }],
    [{ ...materials[0], generation: null }],
    cultureTypes
  );
  assert.equal(result[0].generation, null);
  assert.equal(result[0].domain, null);
});
