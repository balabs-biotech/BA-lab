import test from "node:test";
import assert from "node:assert/strict";
import { createSupabaseCultureCatalogRepository } from "./supabase-culture-catalog-repository.js";

function createClient(fixtures, calls = []) {
  return {
    from(table) {
      const query = { table, filters: [] };
      query.select = columns => { query.columns = columns; return query; };
      query.eq = (column, value) => { query.filters.push(["eq", column, value]); return query; };
      query.in = (column, value) => { query.filters.push(["in", column, value]); return query; };
      query.or = expression => { query.filters.push(["or", expression]); return query; };
      query.order = (column, options) => { query.orders ??= []; query.orders.push([column, options]); return query; };
      query.range = (from, to) => { query.rangeValue = [from, to]; return query; };
      query.maybeSingle = async () => {
        calls.push(query);
        const result = fixtures[table] ?? { data:null, error:null };
        return { data: result.data?.[0] ?? null, error: result.error ?? null };
      };
      query.then = (resolve, reject) => {
        calls.push(query);
        const result = fixtures[table] ?? { data:[], error:null };
        return Promise.resolve(result).then(resolve, reject);
      };
      return query;
    }
  };
}

test("loads detail, lineage and scientific activity using the same organization scope", async () => {
  const calls = [];
  const client = createClient({
    cultures: { data: [
      { id:"c-1", code:"PLEU-001", culture_type:"broth", material_id:"m-1", parent_culture_id:"c-0", experiment_id:"ex-1", experimental_unit_id:"eu-1", protocol_version_id:"pv-1", started_at:"2026-11-01", created_at:"2026-10-30", metadata:{domain:"mycology"} }
    ], error:null },
    materials: { data:[{ id:"m-1", material_code:"LC-001", material_type:"liquid_culture", state:"active", generation:2 }], error:null },
    culture_types: { data:[{ code:"broth", label:"Culture liquide" }], error:null },
    events: { data:[{ id:"e-1", event_type:"transfer", occurred_at:"2026-11-04", payload:{note:"Transfer"}, sample_id:"s-1", experimental_unit_id:"eu-1" }], error:null },
    observations: { data:[{ id:"o-1", variable_code:"growth", value_text:"Dense mycelium", observed_at:"2026-11-05", quality_state:"valid", metadata:{}, sample_id:"s-1", experimental_unit_id:"eu-1" }], error:null },
    measurements: { data:[{ id:"me-1", variable_code:"temperature", raw_value:24, raw_unit_code:"degC", normalized_value:24, normalized_unit_code:"degC", measured_at:"2026-11-06", quality_state:"valid", sample_id:"s-1", experimental_unit_id:"eu-1" }], error:null },
    samples: { data:[{id:"s-1",code:"ECH-001",culture_id:"c-1"}], error:null },
    experimental_units: { data:[{id:"eu-1",unit_code:"UNIT-01",experiment_id:"ex-1"}], error:null },
    experiments: { data:[{id:"ex-1",code:"EXP-01",name:"Croissance comparée"}], error:null },
    protocol_versions: { data:[{id:"pv-1",protocol_id:"p-1",version:"2.1"}], error:null },
    protocols: { data:[{id:"p-1",code:"PROT-01",name:"Préparation du milieu"}], error:null },
    variables: { data:[{code:"growth",label:"Croissance"},{code:"temperature",label:"Température"}], error:null },
    units: { data:[{code:"degC",label:"°C"}], error:null }
  });
  // Parent and child reads use cultures too; fixture distinguishes by query predicate.
  const originalFrom = client.from.bind(client);
  client.from = table => {
    const query = originalFrom(table);
    const originalMaybeSingle = query.maybeSingle;
    query.maybeSingle = async () => {
      calls.push(query);
      if (table === "cultures") {
        const id = query.filters.find(f => f[1] === "id")?.[2];
        return { data: id === "c-0" ? { id:"c-0",code:"PLEU-000",culture_type:"agar" } : id === "c-1" ? { id:"c-1",code:"PLEU-001",culture_type:"broth",material_id:"m-1",parent_culture_id:"c-0",experiment_id:"ex-1",experimental_unit_id:"eu-1",protocol_version_id:"pv-1",started_at:"2026-11-01",created_at:"2026-10-30",metadata:{domain:"mycology"} } : null, error:null };
      }
      return originalMaybeSingle();
    };
    if (table === "cultures") {
      const originalThen = query.then;
      query.then = (resolve, reject) => {
        const parentId = query.filters.find(f => f[1] === "parent_culture_id")?.[2];
        const result = parentId === "c-1"
          ? { data:[{id:"c-2",code:"PLEU-002",culture_type:"grain"}], error:null }
          : { data:[], error:null };
        calls.push(query);
        return Promise.resolve(result).then(resolve,reject);
      };
    }
    return query;
  };

  const repository = createSupabaseCultureCatalogRepository(client);
  const detail = await repository.getById({ organizationId:"org-1", cultureId:"c-1" });

  assert.equal(detail.culture.code, "PLEU-001");
  assert.equal(detail.experiment.name, "Croissance comparée");
  assert.equal(detail.protocol.name, "Préparation du milieu");
  assert.equal(detail.protocol.version, "2.1");
  assert.equal(detail.lineage.parent.code, "PLEU-000");
  assert.equal(detail.lineage.children[0].code, "PLEU-002");
  assert.equal(detail.activity.length, 3);
  assert.ok(calls.some(q => q.table === "samples" && q.filters.some(f => f[0] === "eq" && f[1] === "culture_id" && f[2] === "c-1")));
  assert.ok(calls.some(q => q.table === "observations" && q.filters.some(f => f[0] === "in" && f[1] === "experimental_unit_id" && f[2].includes("eu-1"))));
  assert.ok(calls.filter(q => ["experiments","protocol_versions","protocols","samples","experimental_units","observations","measurements"].includes(q.table)).every(q => q.filters.some(f => f[0] === "eq" && f[1] === "organization_id" && f[2] === "org-1")));
  assert.ok(calls.filter(q => q.table === "cultures").every(q => q.filters.some(f => f[0] === "or" && f[1].includes("metadata->>domain.eq.mycology"))));
  assert.ok(calls.filter(q => ["cultures","materials","events","observations","measurements"].includes(q.table))
    .every(q => q.filters.some(f => f[0] === "eq" && f[1] === "organization_id" && f[2] === "org-1")));
});

test("does not query when the detail request is stale", async () => {
  const calls = [];
  const repository = createSupabaseCultureCatalogRepository(createClient({}, calls));
  assert.equal(await repository.getById({
    organizationId:"org-1", cultureId:"c-1", isCurrent:() => false
  }), null);
  assert.deepEqual(calls, []);
});

test("returns null when the culture is outside the organization or missing", async () => {
  const repository = createSupabaseCultureCatalogRepository(createClient({
    cultures: { data:[], error:null }
  }));
  assert.equal(await repository.getById({ organizationId:"org-1", cultureId:"c-404" }), null);
});
