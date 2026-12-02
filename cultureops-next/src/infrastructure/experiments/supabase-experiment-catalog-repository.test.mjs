import test from "node:test";
import assert from "node:assert/strict";
import { createSupabaseExperimentCatalogRepository } from "./supabase-experiment-catalog-repository.js";

function createClient(fixtures, calls = []) {
  return {
    from(table) {
      const query = { table, filters: [] };
      query.select = columns => { query.columns = columns; return query; };
      query.eq = (column,value) => { query.filters.push(["eq",column,value]); return query; };
      query.in = (column,value) => { query.filters.push(["in",column,value]); return query; };
      query.order = (column,options) => { query.orders ??=[]; query.orders.push([column,options]); return query; };
      query.range = (from,to) => { query.rangeValue=[from,to]; return query; };
      query.then = (resolve,reject) => {
        calls.push(query);
        const result = fixtures[table] ?? {data:[],error:null};
        return Promise.resolve(result).then(resolve,reject);
      };
      return query;
    }
  };
}

test("loads schema-confirmed design, project, unit metadata and protocol parameters within organization scope", async () => {
  const calls = [];
  const fixtures = {
    experiments:{data:[{id:"ex-1",project_id:"pr-1",code:"EXP-01",name:"Croissance",design:{factor:"temperature"},created_at:"2026-11-01"}],error:null},
    projects:{data:[{id:"pr-1",code:"PROJ-01",name:"Pleurote"}],error:null},
    experimental_units:{data:[{id:"u-1",experiment_id:"ex-1",unit_code:"U-01",replicate_no:2,treatment_code:"T-A",metadata:{temperature:24},batch_id:"b-1",created_at:"2026-11-02"}],error:null},
    batches:{data:[{id:"b-1",batch_code:"LOT-01",protocol_version_id:"pv-1"}],error:null},
    cultures:{data:[{id:"c-1",code:"PLEU-01",experimental_unit_id:"u-1",protocol_version_id:"pv-2"}],error:null},
    protocols:{data:[{id:"p-1",code:"PROT-01",name:"Préparation",protocol_type:"media",description:"Milieu"}],error:null},
    protocol_versions:{data:[
      {id:"pv-1",protocol_id:"p-1",version:"1.2",content:"Étapes",parameters:{temperature:24},created_at:"2026-11-03"},
      {id:"pv-2",protocol_id:"p-1",version:"2.0",content:"Révision",parameters:{temperature:25},created_at:"2026-11-04"}
    ],error:null}
  };
  const repository = createSupabaseExperimentCatalogRepository(createClient(fixtures,calls));
  const rows = await repository.list({organizationId:"org-1"});
  const experiment = rows.find(row=>row.kind==="experiment");
  const protocol = rows.find(row=>row.kind==="protocol");
  assert.deepEqual(experiment.design,{factor:"temperature"});
  assert.deepEqual(experiment.project,{id:"pr-1",code:"PROJ-01",name:"Pleurote"});
  assert.deepEqual(experiment.units[0].metadata,{temperature:24});
  assert.deepEqual(experiment.units[0].appliedProtocols.map(item=>item.version),["1.2","2.0"]);
  assert.deepEqual(protocol.versions[0].parameters,{temperature:24});
  assert.ok(calls.every(query=>query.filters.some(filter=>filter[0]==="eq"&&filter[1]==="organization_id"&&filter[2]==="org-1")));
  assert.ok(calls.some(query=>query.table==="projects"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="id"&&filter[2].includes("pr-1"))));
  assert.ok(calls.find(query=>query.table==="experiments").columns.includes("design"));
  assert.ok(calls.find(query=>query.table==="protocol_versions").columns.includes("parameters"));
  assert.ok(calls.find(query=>query.table==="experimental_units").columns.includes("metadata"));
  assert.ok(calls.find(query=>query.table==="batches").columns.includes("protocol_version_id"));
  assert.ok(calls.find(query=>query.table==="cultures").columns.includes("protocol_version_id"));
});

test("does not query Supabase when the request is stale", async () => {
  const calls = [];
  const repository = createSupabaseExperimentCatalogRepository(createClient({},calls));
  assert.deepEqual(await repository.list({organizationId:"org-1",isCurrent:()=>false}),[]);
  assert.deepEqual(calls,[]);
});

test("requires an organization context", async () => {
  const repository = createSupabaseExperimentCatalogRepository(createClient({}));
  await assert.rejects(repository.list(),/organisation/);
});


test("loads unit-linked events, observations and measurements within organization scope", async () => {
  const calls=[];
  const fixtures={
    experiments:{data:[{id:"ex-1",code:"EXP-01",name:"Essai"}],error:null},
    experimental_units:{data:[{id:"u-1",experiment_id:"ex-1",unit_code:"U-01",created_at:"2026-11-01"}],error:null},
    events:{data:[{id:"ev-1",experimental_unit_id:"u-1",event_type:"incubation",occurred_at:"2026-11-01"}],error:null},
    observations:{data:[{id:"o-1",experimental_unit_id:"u-1",event_id:"ev-1",value_text:"Blanc",observed_at:"2026-11-02"}],error:null},
    measurements:{data:[{id:"m-1",experimental_unit_id:"u-1",event_id:"ev-1",raw_value:24,measured_at:"2026-11-03"}],error:null}
  };
  const repository=createSupabaseExperimentCatalogRepository(createClient(fixtures,calls));
  const rows=await repository.list({organizationId:"org-1"});
  const unit=rows.find(row=>row.kind==="experiment").units[0];
  assert.deepEqual(unit.journal.map(item=>item.id),["ev-1","o-1","m-1"]);
  for (const table of ["events","observations","measurements"]) {
    assert.ok(calls.some(query=>query.table===table&&query.filters.some(filter=>filter[0]==="eq"&&filter[1]==="organization_id"&&filter[2]==="org-1")));
  }
  assert.ok(calls.some(query=>query.table==="events"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="experimental_unit_id")));
  assert.ok(calls.some(query=>query.table==="observations"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="experimental_unit_id")));
  assert.ok(calls.some(query=>query.table==="measurements"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="experimental_unit_id")));
  assert.ok(calls.some(query=>query.table==="observations"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="event_id")));
  assert.ok(calls.some(query=>query.table==="measurements"&&query.filters.some(filter=>filter[0]==="in"&&filter[1]==="event_id")));
});
