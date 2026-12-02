import test from "node:test";
import assert from "node:assert/strict";
import { createSupabaseBatchRepository } from "./supabase-batch-repository.js";

function client(fixtures,calls=[]){return{from(table){const q={filters:[],select(columns){this.columns=columns;return this;},eq(k,v){this.filters.push(["eq",k,v]);return this;},in(k,v){this.filters.push(["in",k,v]);return this;},order(k,v){this.orders??=[];this.orders.push([k,v]);return this;},then(resolve,reject){calls.push({table,filters:this.filters,orders:this.orders});return Promise.resolve(fixtures[table]??{data:[],error:null}).then(resolve,reject);}};return q;}};}

test("loads a batch dossier and all linked production records under organization scope",async()=>{
 const calls=[];
 const fixtures={
  batches:{data:[{id:"b1",batch_code:"LOT-1",name:"Pleurotus",batch_type:"production",status:"active",culture_id:"c1",material_id:"m1",metadata:{}}],error:null},
  batch_stages:{data:[{id:"s1",batch_id:"b1",sequence_no:1,stage_code:"prep",status:"completed"}],error:null},
  batch_inputs:{data:[{id:"i1",batch_id:"b1",role:"inoculum",input_batch_id:"b2",input_material_id:"m1"}],error:null},
  batch_qc_checks:{data:[{id:"q1",batch_id:"b1",label:"Humidité"}],error:null},
  batch_substrate_profiles:{data:[{id:"p1",batch_id:"b1",substrate_family:"straw"}],error:null},
  batch_substrate_components:{data:[{id:"c1",substrate_profile_id:"p1",component_name:"Paille"}],error:null},
  batch_performance_observations:{data:[{id:"o1",batch_id:"b1",metric_code:"yield"}],error:null},
  events:{data:[{id:"e1",batch_id:"b1",sample_id:"s1",event_type:"inoculation",occurred_at:"2026-12-01",payload:{operator:"A"}}],error:null},
  experimental_units:{data:[{id:"u1",batch_id:"b1",unit_code:"U-1",replicate_no:1}],error:null},
  observations:{data:[{id:"obs1",experimental_unit_id:"u1",sample_id:"s1",variable_code:"growth",value_text:"dense",observed_at:"2026-12-02"}],error:null},
  measurements:{data:[{id:"meas1",experimental_unit_id:"u1",sample_id:"s1",variable_code:"temperature",raw_value:24,raw_unit_code:"degC",measured_at:"2026-12-02"}],error:null},
  variables:{data:[{code:"growth",label:"Croissance"},{code:"temperature",label:"Température"}],error:null},
  units:{data:[{code:"degC",label:"°C"}],error:null},
  samples:{data:[{id:"s1",code:"ECH-001"}],error:null},
  cultures:{data:[{id:"c1",code:"CUL-1",culture_type:"liquid"}],error:null},
  materials:{data:[{id:"m1",material_code:"MAT-1",material_type:"grain",state:"active",generation:1}],error:null}
 };
 const repo=createSupabaseBatchRepository(client(fixtures,calls));
 const result=await repo.getById({organizationId:"org1",batchId:"b1"});
 assert.equal(result.batch.id,"b1");
 assert.equal(result.stages[0].id,"s1");
 assert.equal(result.inputs[0].id,"i1");
 assert.equal(result.qcChecks[0].id,"q1");
 assert.equal(result.substrateProfile.id,"p1");
 assert.equal(result.substrateComponents[0].id,"c1");
 assert.equal(result.performanceObservations[0].id,"o1");
 assert.equal(result.events[0].id,"e1");
 assert.equal(result.experimentalUnits[0].id,"u1");
 assert.equal(result.observations[0].id,"obs1");
 assert.equal(result.measurements[0].id,"meas1");
 assert.equal(result.variables[0].label,"Croissance");
 assert.equal(result.units[0].label,"°C");
 assert.equal(result.samples[0].code,"ECH-001");
 assert.equal(result.linkedCultures[0].code,"CUL-1");
 assert.equal(result.linkedMaterials[0].material_code,"MAT-1");
 assert.ok(calls.some(c=>c.table==="cultures"&&c.filters.some(f=>f[0]==="in"&&f[1]==="id"&&f[2].includes("c1"))));
 assert.ok(calls.some(c=>c.table==="materials"&&c.filters.some(f=>f[0]==="in"&&f[1]==="id"&&f[2].includes("m1"))));
 assert.ok(calls.some(c=>c.table==="batches"&&c.filters.some(f=>f[0]==="in"&&f[1]==="id"&&f[2].includes("b2"))));
 assert.ok(calls.some(c=>c.table==="events"&&c.filters.some(f=>f[0]==="eq"&&f[1]==="batch_id"&&f[2]==="b1")));
 assert.ok(calls.some(c=>c.table==="experimental_units"&&c.filters.some(f=>f[0]==="eq"&&f[1]==="batch_id"&&f[2]==="b1")));
 assert.ok(calls.some(c=>c.table==="observations"&&c.filters.some(f=>f[0]==="in"&&f[1]==="experimental_unit_id"&&f[2].includes("u1"))));
 assert.ok(calls.some(c=>c.table==="measurements"&&c.filters.some(f=>f[0]==="in"&&f[1]==="experimental_unit_id"&&f[2].includes("u1"))));
 assert.ok(calls.filter(c=>!["variables","units"].includes(c.table)).every(c=>c.filters.some(f=>f[0]==="eq"&&f[1]==="organization_id"&&f[2]==="org1")));
 assert.ok(calls.some(c=>c.table==="samples"&&c.filters.some(f=>f[0]==="in"&&f[1]==="id"&&f[2].includes("s1"))));
});

test("returns null for a batch outside the requested organization and performs no child reads",async()=>{
 const calls=[];
 const repo=createSupabaseBatchRepository(client({batches:{data:[],error:null}},calls));
 assert.equal(await repo.getById({organizationId:"org1",batchId:"foreign"}),null);
 assert.deepEqual(calls.map(c=>c.table),["batches"]);
});

test("stops between reads when the request becomes stale",async()=>{
 const calls=[];
 const repo=createSupabaseBatchRepository(client({batches:{data:[{id:"b1"}],error:null}},calls));
 assert.equal(await repo.getById({organizationId:"org1",batchId:"b1",isCurrent:()=>false}),null);
 assert.deepEqual(calls.map(c=>c.table),["batches"]);
});
