import assert from "node:assert/strict";
import { createGreenTechData, buildWeatherWindow } from "../apps/web/greentech/data.mjs";

function queryClient({ sites = [], observations = [], refreshData = { ok: true }, refreshError = null, siteError = null, observationError = null } = {}) {
  const calls = [];
  const client = {
    from(table) {
      calls.push({ type: "from", table });
      let selected = null;
      let inserted = null;
      const filters = [];
      const builder = {
        select(columns) { selected = columns; calls.push({ type: "select", columns }); return builder; },
        eq(column, value) { filters.push([column, value]); calls.push({ type: "eq", column, value }); return builder; },
        gte(column, value) { calls.push({ type: "gte", column, value }); return builder; },
        lte(column, value) { calls.push({ type: "lte", column, value }); return builder; },
        order(column, options) { calls.push({ type: "order", column, options }); return builder; },
        limit(value) { calls.push({ type: "limit", value }); return builder; },
        insert(value) { inserted = value; calls.push({ type: "insert", value }); return builder; },
        single() { return Promise.resolve({ data: inserted ? { ...inserted, id: "site-new" } : null, error: siteError }); },
        then(resolve, reject) {
          const rows = table === "locations" ? sites : observations;
          const error = table === "locations" ? siteError : observationError;
          return Promise.resolve({ data: error ? null : rows, error }).then(resolve, reject);
        },
      };
      return builder;
    },
    functions: {
      async invoke(name, options) {
        calls.push({ type: "invoke", name, options });
        return { data: refreshData, error: refreshError };
      },
    },
  };
  return { client, calls };
}

{
  const window = buildWeatherWindow(new Date("2026-12-23T15:00:00.000Z"), 7);
  assert.deepEqual(window, { startDate: "2026-12-16", endDate: "2026-12-22" });
}

{
  const { client, calls } = queryClient({ sites: [{ id: "site-1", name: "Parcelle A" }] });
  const data = createGreenTechData(client);
  const sites = await data.loadSites("org-1");
  assert.equal(sites.length, 1);
  assert(calls.some(call => call.type === "eq" && call.column === "organization_id" && call.value === "org-1"));
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  await assert.rejects(
    data.createSite("org-1", { code: "A1", name: "Parcelle A", latitude: 36.7 }),
    /latitude et longitude/i,
  );
  assert.equal(calls.some(call => call.type === "insert"), false);
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  const site = await data.createSite("org-1", {
    code: "A1", name: "Parcelle A", locationType: "plot",
    latitude: 36.75, longitude: 5.08,
  });
  assert.equal(site.id, "site-new");
  const insert = calls.find(call => call.type === "insert");
  assert.equal(insert.value.organization_id, "org-1");
  assert.equal(insert.value.latitude, 36.75);
  assert.equal(insert.value.longitude, 5.08);
}

{
  const { client, calls } = queryClient({
    observations: [{ id: "obs-1", variable_code: "air_temperature_mean", value: 18.2, unit_code: "degC" }],
  });
  const data = createGreenTechData(client);
  const result = await data.loadWeather("site-1", { startDate: "2026-12-01", endDate: "2026-12-07" });
  assert.equal(result.observations.length, 1);
  assert(calls.some(call => call.type === "invoke" && call.name === "nasa-power-agroclimate"));
  assert(calls.some(call => call.type === "eq" && call.column === "provider_code" && call.value === "NASA_POWER"));
  assert(calls.some(call => call.type === "eq" && call.column === "dataset_code" && call.value === "POWER_DAILY_AGRO"));
}

console.log("GreenTech data boundary verified.");
