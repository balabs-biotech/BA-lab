import assert from "node:assert/strict";
import test from "node:test";
import type { CultureEventRepositoryPort } from "../ports/culture-event-repository.ts";
import { listCultureEvents } from "./list-culture-events.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";
const cultureId = "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80";
const events = Array.from({ length: 3 }, (_, index) => ({
  id: `c7a2f192-4d58-4b10-ae9c-25f2d0a9891${index}`,
  type: "culture_observed",
  occurredAt: `2026-11-2${index}T09:30:00.000Z`,
  summary: `Observation ${index + 1}`,
}));

function repo(list: CultureEventRepositoryPort["listForCulture"]): CultureEventRepositoryPort {
  return { listForCulture: list };
}

test("validates both identifiers and pagination before querying", async () => {
  let calls = 0;
  const repository = repo(async () => { calls += 1; return { ok: true, rows: [] }; });
  assert.deepEqual(await listCultureEvents({ organizationId: "bad", cultureId, page: 1, pageSize: 20 }, repository), { ok: false, error: "invalid_identifier" });
  assert.deepEqual(await listCultureEvents({ organizationId, cultureId: "bad", page: 1, pageSize: 20 }, repository), { ok: false, error: "invalid_identifier" });
  assert.deepEqual(await listCultureEvents({ organizationId, cultureId, page: 0, pageSize: 20 }, repository), { ok: false, error: "invalid_pagination" });
  assert.equal(calls, 0);
});

test("returns a bounded page and hasNextPage without exposing an extra row", async () => {
  const result = await listCultureEvents(
    { organizationId, cultureId, page: 1, pageSize: 2 },
    repo(async (query) => {
      assert.deepEqual(query, { organizationId, cultureId, offset: 0, limit: 3 });
      return { ok: true, rows: events };
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    page: { items: events.slice(0, 2), page: 1, pageSize: 2, hasNextPage: true },
  });
});

test("normalizes repository failures", async () => {
  const result = await listCultureEvents(
    { organizationId, cultureId, page: 1, pageSize: 20 },
    repo(async () => { throw new Error("database detail"); }),
  );
  assert.deepEqual(result, { ok: false, error: "read_failed" });
});
