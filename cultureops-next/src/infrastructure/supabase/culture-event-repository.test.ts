import assert from "node:assert/strict";
import test from "node:test";
import type { SupabaseClient } from "@supabase/supabase-js";
import type { Database } from "./database.types.ts";
import { SupabaseCultureEventRepository } from "./culture-event-repository.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";
const cultureId = "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80";
const rows = [{
  id: "c7a2f192-4d58-4b10-ae9c-25f2d0a98910",
  event_type: "culture_observed",
  occurred_at: "2026-11-20T09:30:00.000Z",
  payload: { description: "Mycelium visible on the agar." },
}];

function clientFor(response: unknown) {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  const query = {
    select(columns: string) { calls.push({ method: "select", args: [columns] }); return this; },
    eq(column: string, value: unknown) { calls.push({ method: "eq", args: [column, value] }); return this; },
    order(column: string, options: unknown) { calls.push({ method: "order", args: [column, options] }); return this; },
    range(from: number, to: number) { calls.push({ method: "range", args: [from, to] }); return this; },
    then(resolve: (value: unknown) => unknown, reject: (reason: unknown) => unknown) { return Promise.resolve(response).then(resolve, reject); },
  };
  const client = { from(table: string) { calls.push({ method: "from", args: [table] }); return query; } } as unknown as SupabaseClient<Database>;
  return { client, calls };
}

test("queries only events for the selected culture and active organization", async () => {
  const { client, calls } = clientFor({ data: rows, error: null });
  const repository = new SupabaseCultureEventRepository(client);
  const result = await repository.listForCulture({ organizationId, cultureId, offset: 20, limit: 21 });

  assert.deepEqual(result, {
    ok: true,
    rows: [{
      id: rows[0].id,
      type: "culture_observed",
      occurredAt: rows[0].occurred_at,
      summary: "Mycelium visible on the agar.",
    }],
  });
  assert.deepEqual(calls, [
    { method: "from", args: ["events"] },
    { method: "select", args: ["id,event_type,occurred_at,payload"] },
    { method: "eq", args: ["organization_id", organizationId] },
    { method: "eq", args: ["culture_id", cultureId] },
    { method: "order", args: ["occurred_at", { ascending: false }] },
    { method: "order", args: ["id", { ascending: false }] },
    { method: "range", args: [20, 40] },
  ]);
});

test("does not expose arbitrary payload fields or raw database errors", async () => {
  const { client } = clientFor({
    data: [{ ...rows[0], payload: { description: "A".repeat(500), secret: "never show this" } }],
    error: null,
  });
  const repository = new SupabaseCultureEventRepository(client);
  const result = await repository.listForCulture({ organizationId, cultureId, offset: 0, limit: 10 });
  assert.deepEqual(result, { ok: true, rows: [{ id: rows[0].id, type: "culture_observed", occurredAt: rows[0].occurred_at, summary: "A".repeat(240) }] });

  const broken = clientFor({ data: null, error: { code: "42501", message: "private RLS diagnostic" } });
  assert.deepEqual(
    await new SupabaseCultureEventRepository(broken.client).listForCulture({ organizationId, cultureId, offset: 0, limit: 10 }),
    { ok: false, error: "read_failed" },
  );
});

test("fails closed on malformed event rows", async () => {
  const { client } = clientFor({ data: [{ ...rows[0], occurred_at: "not-a-date" }], error: null });
  assert.deepEqual(
    await new SupabaseCultureEventRepository(client).listForCulture({ organizationId, cultureId, offset: 0, limit: 10 }),
    { ok: false, error: "invalid_response" },
  );
});
