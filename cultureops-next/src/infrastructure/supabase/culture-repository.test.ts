import assert from "node:assert/strict";
import test from "node:test";
import type { SupabaseClient } from "@supabase/supabase-js";
import type { Database } from "./database.types.ts";
import { SupabaseCultureRepository } from "./culture-repository.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";

const databaseRows = [{
  id: "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80",
  code: "MYC-024",
  culture_type: "liquid_culture",
  material_id: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
  parent_culture_id: null,
  started_at: "2026-11-20T09:30:00.000Z",
  created_at: "2026-11-20T09:30:00.000Z",
}];

function createClient(response: unknown) {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  const query = {
    select(columns: string) {
      calls.push({ method: "select", args: [columns] });
      return this;
    },
    eq(column: string, value: unknown) {
      calls.push({ method: "eq", args: [column, value] });
      return this;
    },
    order(column: string, options: unknown) {
      calls.push({ method: "order", args: [column, options] });
      return this;
    },
    range(from: number, to: number) {
      calls.push({ method: "range", args: [from, to] });
      return this;
    },
    then(resolve: (value: unknown) => unknown, reject: (reason: unknown) => unknown) {
      return Promise.resolve(response).then(resolve, reject);
    },
  };
  const client = {
    from(table: string) {
      calls.push({ method: "from", args: [table] });
      return query;
    },
  } as unknown as SupabaseClient<Database>;
  return { client, calls };
}

test("scopes culture reads to the authenticated organization and selects only list fields", async () => {
  const { client, calls } = createClient({ data: databaseRows, error: null });
  const repository = new SupabaseCultureRepository(client);

  const result = await repository.listForOrganization({
    organizationId,
    offset: 40,
    limit: 21,
  });

  assert.deepEqual(result, {
    ok: true,
    rows: [{
      id: databaseRows[0].id,
      code: "MYC-024",
      cultureType: "liquid_culture",
      materialId: databaseRows[0].material_id,
      parentCultureId: null,
      startedAt: databaseRows[0].started_at,
      createdAt: databaseRows[0].created_at,
    }],
  });
  assert.deepEqual(calls, [
    { method: "from", args: ["cultures"] },
    { method: "select", args: ["id,code,culture_type,material_id,parent_culture_id,started_at,created_at"] },
    { method: "eq", args: ["organization_id", organizationId] },
    { method: "order", args: ["created_at", { ascending: false }] },
    { method: "order", args: ["id", { ascending: false }] },
    { method: "range", args: [40, 60] },
  ]);
});

test("returns a stable read error instead of raw PostgREST diagnostics", async () => {
  const { client } = createClient({
    data: null,
    error: { code: "42501", message: "sensitive database policy detail" },
  });
  const repository = new SupabaseCultureRepository(client);

  assert.deepEqual(
    await repository.listForOrganization({ organizationId, offset: 0, limit: 21 }),
    { ok: false, error: "read_failed" },
  );
});

test("fails closed when the Supabase query rejects unexpectedly", async () => {
  const { client } = createClient(null);
  const brokenClient = {
    from() {
      return {
        select() {
          throw new Error("raw network details must not escape");
        },
      };
    },
  } as unknown as SupabaseClient<Database>;
  const repository = new SupabaseCultureRepository(brokenClient);

  assert.deepEqual(
    await repository.listForOrganization({ organizationId, offset: 0, limit: 21 }),
    { ok: false, error: "read_failed" },
  );
  assert.ok(client);
});
