import test from "node:test";
import assert from "node:assert/strict";
import { createSupabaseCultureCatalogRepository } from "./supabase-culture-catalog-repository.js";

function createClient(fixtures, calls = []) {
  return {
    from(table) {
      const query = {
        filters: [],
        select(columns) { this.columns = columns; return this; },
        eq(column, value) { this.filters.push(["eq", column, value]); return this; },
        in(column, values) { this.filters.push(["in", column, values]); return this; },
        or(expression) { this.filters.push(["or", expression]); return this; },
        order(column, options) { this.orders ??= []; this.orders.push([column, options]); return this; },
        range(from, to) { this.rangeValue = [from, to]; return this; },
        then(resolve, reject) {
          calls.push({ table, filters: this.filters, range: this.rangeValue });
          const result = fixtures[table];
          return Promise.resolve(result ?? { data: [], error: null }).then(resolve, reject);
        }
      };
      return query;
    }
  };
}

test("requires an organization context before making any query", async () => {
  const calls = [];
  const repository = createSupabaseCultureCatalogRepository(createClient({}, calls));
  await assert.rejects(repository.list({ organizationId: "" }), /organisation/i);
  assert.deepEqual(calls, []);
});

test("loads only the requested organization's cultures and joins material and type references", async () => {
  const calls = [];
  const client = createClient({
    cultures: { data: [
      { id: "c-1", code: "PLEU-001", culture_type: "broth", material_id: "m-1", created_at: "2026-11-28", metadata: { domain: "mycology" } },
      { id: "c-2", code: "TRI-002", culture_type: "agar", material_id: "m-2", created_at: "2026-11-27", metadata: { domain: "laboratory" } }
    ], error: null },
    materials: { data: [{ id: "m-1", material_code: "LC-001", state: "active", generation: 2 }], error: null },
    culture_types: { data: [{ code: "broth", label: "Culture liquide" }], error: null }
  }, calls);
  const repository = createSupabaseCultureCatalogRepository(client);
  const result = await repository.list({ organizationId: "org-1", domain: "mycology" });

  assert.deepEqual(result, [{
    id: "c-1", code: "PLEU-001", cultureTypeCode: "broth", cultureTypeLabel: "Culture liquide",
    materialId: "m-1", materialCode: "LC-001", materialState: "active", generation: 2,
    createdAt: "2026-11-28", domain: "mycology"
  }]);
  assert.ok(calls.filter(call => ["cultures", "materials"].includes(call.table))
    .every(call => call.filters.some(filter => filter[0] === "eq" && filter[1] === "organization_id" && filter[2] === "org-1")));
  assert.ok(calls.find(call => call.table === "cultures").filters.some(filter =>
    filter[0] === "or" && filter[1].includes("metadata->>domain.eq.mycology")
  ));
});

test("treats legacy cultures without a domain as mycology only", async () => {
  const client = createClient({
    cultures: { data: [
      { id: "c-1", code: "OLD-001", culture_type: "broth", material_id: "m-1", created_at: "2026-11-28", metadata: {} }
    ], error: null },
    materials: { data: [{ id: "m-1", material_code: "LC-001", state: "active", generation: null }], error: null },
    culture_types: { data: [{ code: "broth", label: "Culture liquide" }], error: null }
  });
  const repository = createSupabaseCultureCatalogRepository(client);
  assert.equal((await repository.list({ organizationId: "org-1", domain: "mycology" })).length, 1);
  assert.equal((await repository.list({ organizationId: "org-1", domain: "laboratory" })).length, 0);
});

test("discards a response if the organization context becomes stale", async () => {
  const repository = createSupabaseCultureCatalogRepository(createClient({
    cultures: { data: [{ id: "c-1", code: "PLEU-001", culture_type: "broth", material_id: "m-1", created_at: "2026-11-28", metadata: { domain: "mycology" } }], error: null },
    materials: { data: [{ id: "m-1", material_code: "LC-001", state: "active", generation: 1 }], error: null },
    culture_types: { data: [{ code: "broth", label: "Culture liquide" }], error: null }
  }));
  assert.deepEqual(await repository.list({ organizationId: "org-1", domain: "mycology", isCurrent: () => false }), []);
});

test("surfaces Supabase errors with the failed catalogue source", async () => {
  const repository = createSupabaseCultureCatalogRepository(createClient({
    cultures: { data: null, error: { message: "permission denied" } }
  }));
  await assert.rejects(
    repository.list({ organizationId: "org-1", domain: "mycology" }),
    error => error.code === "CULTURE_CATALOG_QUERY_FAILED" && error.message.includes("cultures")
  );
});
