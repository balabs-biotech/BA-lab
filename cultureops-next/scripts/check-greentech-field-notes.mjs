import assert from "node:assert/strict";
import { createGreenTechData } from "../apps/web/greentech/data.mjs";

function makeClient({ rows = [], inserted = null } = {}) {
  const calls = [];
  const builder = {
    table: null,
    from(table) { this.table = table; calls.push({ method: "from", table }); return this; },
    select(columns) { calls.push({ method: "select", columns }); return this; },
    eq(column, value) { calls.push({ method: "eq", column, value }); return this; },
    order(column, options) { calls.push({ method: "order", column, options }); return this; },
    limit(value) { calls.push({ method: "limit", value }); return this; },
    insert(payload) { calls.push({ method: "insert", payload }); return this; },
    single() { return Promise.resolve({ data: inserted, error: null }); },
    then(resolve, reject) { return Promise.resolve({ data: rows, error: null }).then(resolve, reject); },
  };
  return {
    calls,
    client: {
      from: (table) => { builder.table = null; return builder.from(table); },
      functions: { invoke: async () => ({ data: {}, error: null }) },
    },
  };
}

const note = {
  id: "note-1",
  organization_id: "org-1",
  location_id: "site-1",
  title: "Sol humide",
  description: "Le sol reste humide le lendemain.",
  category: "soil",
  observed_at: "2026-12-22T00:00:00.000Z",
  input_method: "external_llm",
  recorded_by: "user-1",
  metadata: { origin: "external_llm_user_confirmed" },
  created_at: "2026-12-22T10:00:00.000Z",
};

{
  const fake = makeClient({ rows: [note] });
  const data = createGreenTechData(fake.client);
  const result = await data.loadFieldNotes("org-1", "site-1");
  assert.deepEqual(result, [note]);
  assert.ok(fake.calls.some((call) => call.method === "eq" && call.column === "organization_id" && call.value === "org-1"));
  assert.ok(fake.calls.some((call) => call.method === "eq" && call.column === "location_id" && call.value === "site-1"));
  assert.ok(fake.calls.some((call) => call.method === "limit" && call.value === 100));
  assert.ok(fake.calls.some((call) => call.method === "order" && call.column === "observed_at" && call.options.nullsFirst === false));
}

{
  const fake = makeClient({ inserted: note });
  const data = createGreenTechData(fake.client);
  const saved = await data.createFieldNote("org-1", "site-1", {
    title: "Sol humide",
    description: "Le sol reste humide le lendemain.",
    category: "soil",
    observedAt: "2026-12-22",
  }, "external_llm");
  assert.equal(saved.id, "note-1");
  const payload = fake.calls.find((call) => call.method === "insert").payload;
  assert.equal(payload.organization_id, "org-1");
  assert.equal(payload.location_id, "site-1");
  assert.equal(payload.input_method, "external_llm");
  assert.equal(payload.metadata.origin, "external_llm_user_confirmed");
  assert.equal(payload.observed_at, "2026-12-22T00:00:00.000Z");
}

{
  const fake = makeClient();
  const data = createGreenTechData(fake.client);
  await assert.rejects(
    data.createFieldNote("org-1", "site-1", {
      title: "Observation",
      description: "Fait observé.",
      category: "diagnosis",
    }),
    TypeError,
  );
  assert.equal(fake.calls.some((call) => call.method === "insert"), false);
  await assert.rejects(
    data.createFieldNote("org-1", "site-1", {
      title: "Observation",
      description: "Fait observé.",
      observedAt: "2026-99-99",
    }),
    TypeError,
  );
  assert.equal(fake.calls.some((call) => call.method === "insert"), false);
}

console.log("GreenTech field-note data adapter behavior verified.");
