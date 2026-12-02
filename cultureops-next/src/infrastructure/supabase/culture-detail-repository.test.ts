import assert from "node:assert/strict";
import test from "node:test";
import type { SupabaseClient } from "@supabase/supabase-js";
import type { Database } from "./database.types.ts";
import { SupabaseCultureDetailRepository } from "./culture-detail-repository.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";
const cultureId = "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80";
const materialId = "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d";

function createClient(responses: unknown[]) {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  let queryIndex = 0;
  const client = {
    from(table: string) {
      calls.push({ method: "from", args: [table] });
      const response = responses[queryIndex++];
      const query = {
        select(columns: string) {
          calls.push({ method: "select", args: [columns] });
          return this;
        },
        eq(column: string, value: unknown) {
          calls.push({ method: "eq", args: [column, value] });
          return this;
        },
        maybeSingle() {
          calls.push({ method: "maybeSingle", args: [] });
          return Promise.resolve(response);
        },
      };
      return query;
    },
  } as unknown as SupabaseClient<Database>;
  return { client, calls };
}

const cultureRow = {
  id: cultureId,
  code: "MYC-024",
  culture_type: "liquid_culture",
  material_id: materialId,
  parent_culture_id: null,
  started_at: "2026-11-20T09:30:00.000Z",
  created_at: "2026-11-20T09:30:00.000Z",
  experiment_id: null,
  experimental_unit_id: null,
  protocol_version_id: null,
  environment_id: null,
  medium_batch_id: null,
};

const materialRow = {
  id: materialId,
  material_code: "MAT-024",
  material_type: "liquid_culture",
  state: "active",
  generation: 2,
  parent_material_id: null,
  strain_id: null,
};

test("loads a culture and material using the same organization boundary", async () => {
  const { client, calls } = createClient([
    { data: cultureRow, error: null },
    { data: materialRow, error: null },
  ]);
  const repository = new SupabaseCultureDetailRepository(client);

  const result = await repository.getById({ organizationId, cultureId });

  assert.deepEqual(result, {
    ok: true,
    detail: {
      id: cultureId,
      code: "MYC-024",
      cultureType: "liquid_culture",
      materialId,
      parentCultureId: null,
      startedAt: cultureRow.started_at,
      createdAt: cultureRow.created_at,
      experimentId: null,
      experimentalUnitId: null,
      protocolVersionId: null,
      environmentId: null,
      mediumBatchId: null,
      material: {
        id: materialId,
        code: "MAT-024",
        type: "liquid_culture",
        state: "active",
        generation: 2,
        parentMaterialId: null,
        strainId: null,
      },
    },
  });
  assert.deepEqual(calls, [
    { method: "from", args: ["cultures"] },
    { method: "select", args: ["id,code,culture_type,material_id,parent_culture_id,started_at,created_at,experiment_id,experimental_unit_id,protocol_version_id,environment_id,medium_batch_id"] },
    { method: "eq", args: ["organization_id", organizationId] },
    { method: "eq", args: ["id", cultureId] },
    { method: "maybeSingle", args: [] },
    { method: "from", args: ["materials"] },
    { method: "select", args: ["id,material_code,material_type,state,generation,parent_material_id,strain_id"] },
    { method: "eq", args: ["organization_id", organizationId] },
    { method: "eq", args: ["id", materialId] },
    { method: "maybeSingle", args: [] },
  ]);
});

test("returns not_found without querying material when the culture is not visible", async () => {
  const { client, calls } = createClient([{ data: null, error: null }]);
  const repository = new SupabaseCultureDetailRepository(client);

  assert.deepEqual(
    await repository.getById({ organizationId, cultureId }),
    { ok: false, error: "not_found" },
  );
  assert.equal(calls.some((call) => call.args[0] === "materials"), false);
});

test("fails closed when a culture points to a missing material", async () => {
  const { client } = createClient([
    { data: cultureRow, error: null },
    { data: null, error: null },
  ]);
  const repository = new SupabaseCultureDetailRepository(client);

  assert.deepEqual(
    await repository.getById({ organizationId, cultureId }),
    { ok: false, error: "invalid_response" },
  );
});

test("does not leak database diagnostics", async () => {
  const { client } = createClient([
    { data: null, error: { code: "42501", message: "private RLS details" } },
  ]);
  const repository = new SupabaseCultureDetailRepository(client);

  assert.deepEqual(
    await repository.getById({ organizationId, cultureId }),
    { ok: false, error: "read_failed" },
  );
});
