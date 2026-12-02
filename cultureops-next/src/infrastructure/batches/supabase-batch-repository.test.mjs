import test from "node:test";
import assert from "node:assert/strict";
import { createSupabaseBatchRepository } from "./supabase-batch-repository.js";

function client(fixtures, calls = []) {
  return { from(table) {
    const q = { filters: [], select(columns){this.columns=columns;return this;},
      eq(k,v){this.filters.push(["eq",k,v]);return this;},
      in(k,v){this.filters.push(["in",k,v]);return this;},
      order(k,v){this.orders??=[];this.orders.push([k,v]);return this;},
      range(a,b){this.rangeValue=[a,b];return this;},
      then(resolve,reject){calls.push({table,filters:this.filters,range:this.rangeValue});return Promise.resolve(fixtures[table]??{data:[],error:null}).then(resolve,reject);}
    }; return q;
  }};
}

test("requires organization scope before reading batches", async()=>{
  const calls=[]; const repo=createSupabaseBatchRepository(client({},calls));
  await assert.rejects(repo.list({organizationId:""}),/organisation/i);
  assert.deepEqual(calls,[]);
});

test("reads batches and their stages within the same organization", async()=>{
  const calls=[];
  const repo=createSupabaseBatchRepository(client({
    batches:{data:[{id:"b1",batch_code:"LOT-1",name:"Pleurotus",batch_type:"production",status:"active",current_stage:"incubation",planned_at:null,started_at:null,completed_at:null,quantity_planned:"12",quantity_actual:null,quantity_unit_code:"kg",created_at:"2026-12-01"}],error:null},
    batch_stages:{data:[{batch_id:"b1",status:"completed"},{batch_id:"b1",status:"active"}],error:null}
  },calls));
  const result=await repo.list({organizationId:"org-1"});
  assert.equal(result[0].code,"LOT-1");
  assert.equal(result[0].stageCount,2);
  assert.equal(result[0].completedStageCount,1);
  assert.ok(calls.every(c=>c.filters.some(f=>f[0]==="eq"&&f[1]==="organization_id"&&f[2]==="org-1")));
});

test("does not issue a stage query for an empty batch catalogue",async()=>{
  const calls=[]; const repo=createSupabaseBatchRepository(client({batches:{data:[],error:null}},calls));
  assert.deepEqual(await repo.list({organizationId:"org-1"}),[]);
  assert.equal(calls.filter(c=>c.table==="batch_stages").length,0);
});
