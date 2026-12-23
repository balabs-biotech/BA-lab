import assert from "node:assert/strict";
import { createGreenTechData, buildWeatherWindow, buildSatelliteWindow } from "../apps/web/greentech/data.mjs";

function queryClient({ sites = [], observations = [], refreshData = { ok: true }, refreshError = null, siteError = null, observationError = null } = {}) {
  const calls = [];
  const client = {
    auth: {
      async getSession() { return { data: { session: { access_token: "user-session-token" } }, error: null }; },
      async getUser() { return { data: { user: { id: "user-1" } }, error: null }; },
    },
    from(table) {
      calls.push({ type: "from", table });
      let selected = null;
      let inserted = null;
      let updated = null;
      const filters = [];
      const builder = {
        select(columns) { selected = columns; calls.push({ type: "select", columns }); return builder; },
        eq(column, value) { filters.push([column, value]); calls.push({ type: "eq", column, value }); return builder; },
        gte(column, value) { calls.push({ type: "gte", column, value }); return builder; },
        lte(column, value) { calls.push({ type: "lte", column, value }); return builder; },
        order(column, options) { calls.push({ type: "order", column, options }); return builder; },
        limit(value) { calls.push({ type: "limit", value }); return builder; },
        insert(value) { inserted = value; calls.push({ type: "insert", value }); return builder; },
        update(value) { updated = value; calls.push({ type: "update", value }); return builder; },
        single() { return Promise.resolve({ data: inserted ? { ...inserted, id: "site-new" } : updated ? { ...updated, id: "site-1" } : null, error: siteError }); },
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
  assert.deepEqual(buildSatelliteWindow(new Date("2026-12-23T15:00:00.000Z"), 90), { startDate: "2026-09-24", endDate: "2026-12-22" });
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
    /latitude et la longitude/i,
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
  assert.deepEqual(insert.value.metadata, {});
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  await data.createSite("org-1", {
    code: "A2", name: "Verger", locationType: "farm",
    metadata: { crop: "olivier", area_ha: 2.5, notes: "Goutte à goutte", ignored: "must not persist" },
  });
  const insert = calls.find(call => call.type === "insert");
  assert.deepEqual(insert.value.metadata, { crop: "olivier", area_ha: 2.5, notes: "Goutte à goutte" });
  await assert.rejects(data.createSite("org-1", {
    code: "A3", name: "Bad area", metadata: { area_ha: -1 },
  }), /surface/i);
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  const updated = await data.updateSiteCoordinates("org-1", "site-1", {
    latitude: 36.75, longitude: 5.08,
  });
  assert.equal(updated.id, "site-1");
  const update = calls.find(call => call.type === "update");
  assert.equal(update.value.latitude, 36.75);
  assert.equal(update.value.longitude, 5.08);
  assert.equal(update.value.coordinate_source, "user_confirmed");
  assert(calls.some(call => call.type === "eq" && call.column === "organization_id" && call.value === "org-1"));
  assert(calls.some(call => call.type === "eq" && call.column === "id" && call.value === "site-1"));
}

{
  const { client, calls } = queryClient({
    observations: [{
      id: "note-1", organization_id: "org-1", location_id: "site-1",
      title: "Sol humide", description: "Le sol reste humide.",
      category: "soil", observed_at: "2026-12-22T00:00:00.000Z",
      input_method: "manual", recorded_by: "user-1",
    }],
  });
  const data = createGreenTechData(client);
  const notes = await data.loadFieldNotes("org-1", "site-1");
  assert.equal(notes.length, 1);
  assert(calls.some(call => call.type === "from" && call.table === "greentech_field_notes"));
  assert(calls.some(call => call.type === "eq" && call.column === "organization_id" && call.value === "org-1"));
  assert(calls.some(call => call.type === "eq" && call.column === "location_id" && call.value === "site-1"));
  assert(calls.some(call => call.type === "limit" && call.value === 100));
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  const note = await data.createFieldNote("org-1", "site-1", {
    title: "Feuilles jaunies",
    description: "Quelques feuilles jaunissent sur le rang nord.",
    category: "crop",
    observedAt: "2026-12-22",
  }, "external_llm");
  assert.equal(note.id, "site-new");
  const insert = calls.find(call => call.type === "insert");
  assert.equal(insert.value.organization_id, "org-1");
  assert.equal(insert.value.location_id, "site-1");
  assert.equal("recorded_by" in insert.value, false);
  assert.equal(insert.value.observed_at, "2026-12-22T00:00:00.000Z");
  assert.equal(insert.value.input_method, "external_llm");
  assert.deepEqual(insert.value.metadata, { origin: "external_llm_user_confirmed" });
}

{
  const { client, calls } = queryClient();
  const data = createGreenTechData(client);
  await assert.rejects(data.createFieldNote("org-1", "site-1", {
    title: "Observation", description: "Texte", category: "diagnosis",
  }), /informations invalides/i);
  await assert.rejects(data.createFieldNote("org-1", "site-1", {
    title: "Observation", description: "Texte", observedAt: "2026-99-99",
  }), /date/i);
  assert.equal(calls.some(call => call.type === "insert"), false);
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

{
  const { client, calls } = queryClient({ refreshData: { ok: true, scenes_found: 1, scenes: [{ id: "scene-1" }] } });
  const data = createGreenTechData(client);
  const result = await data.searchSatellite("site-1", {
    startDate: "2026-10-01", endDate: "2026-12-01",
  }, { maxCloudCover: 65, limit: 8 });
  assert.equal(result.scenes_found, 1);
  const call = calls.find(item => item.type === "invoke" && item.name === "copernicus-sentinel-catalogue");
  assert.equal(call.options.body.location_id, "site-1");
  assert.equal(call.options.body.max_cloud_cover, 65);
  assert.equal(call.options.body.limit, 8);
}

{
  const { client } = queryClient();
  let request;
  const fakeFetch = async (url, options) => {
    request = { url, options };
    return {
      ok: true,
      headers: { get(name) {
        if (name === "X-NDVI-Stats") return JSON.stringify({ mean_ndvi: 0.42, valid_pixel_percent: 91.5 });
        if (name === "X-Image-Date") return "2026-12-20T10:00:00Z";
        return null;
      } },
      async blob() { return new Blob(["png"], { type: "image/png" }); },
    };
  };
  const data = createGreenTechData(client, {
    supabaseUrl: "https://project.supabase.co",
    publishableKey: "publishable",
    fetchImpl: fakeFetch,
  });
  const result = await data.previewNdvi("site-1", "2026-12-20");
  assert.equal(result.stats.mean_ndvi, 0.42);
  assert.equal(result.blob.type, "image/png");
  assert.equal(request.options.headers.Authorization, "Bearer user-session-token");
  assert.equal(JSON.parse(request.options.body).location_id, "site-1");
}

console.log("GreenTech data boundary verified.");
