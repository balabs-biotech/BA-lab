import test from "node:test";
import assert from "node:assert/strict";
import { mapBatchDetail } from "./batch-detail.js";

test("maps a batch dossier with ordered stages, inputs, substrate, QC and observations",()=>{
 const result=mapBatchDetail({
  batch:{id:"b1",batch_code:"LOT-1",name:"Pleurotus",batch_type:"production",status:"active",current_stage:"incubation",planned_at:null,started_at:"2026-12-01",completed_at:null,quantity_planned:"10",quantity_actual:null,quantity_unit_code:"kg",culture_id:"c1",material_id:"m1",protocol_version_id:null,location_id:null,environment_id:null,metadata:{}},
  stages:[{id:"s2",stage_code:"incubation",sequence_no:2,status:"active",started_at:null,completed_at:null,planned_start_at:null,notes:null,metadata:{}},{id:"s1",stage_code:"preparation",sequence_no:1,status:"completed",started_at:null,completed_at:"2026-12-01",planned_start_at:null,notes:"OK",metadata:{}}],
  inputs:[{id:"i1",role:"inoculum",quantity:"2",unit_code:"kg",input_batch_id:null,input_material_id:"m1",metadata:{}}],
  qcChecks:[{id:"q1",check_code:"moisture",label:"Humidité",status:"passed",value_text:null,measured_value:"65",unit_code:"%",notes:null,checked_at:"2026-12-01"}],
  substrateProfile:{id:"p1",substrate_family:"straw",substrate_label:"Paille",target_moisture_pct:"65",measured_moisture_pct:"63",initial_dry_mass_kg:"5",initial_wet_mass_kg:"12",final_wet_mass_kg:null,ph_value:"6.2",ec_ms_cm:null,supplementation:{bran:10},preparation_notes:"Hydratation",record_status:"verified",composition_basis:"dry_mass"},
  substrateComponents:[{id:"sc1",component_name:"Paille",component_role:"base",quantity:"5",unit_code:"kg",percentage:"80",percentage_basis:"dry_mass",moisture_pct:null,supplier_lot:"P-22",notes:null,sequence_no:1}],
  performanceObservations:[{id:"o1",metric_code:"yield",numeric_value:"3.5",text_value:null,unit_code:"kg",observed_at:"2026-12-02",measurement_method:"weighing",instrument:"scale",quality_state:"valid",exclusion_reason:null}]
 });
 assert.equal(result.batch.code,"LOT-1");
 assert.deepEqual(result.stages.map(x=>x.code),["preparation","incubation"]);
 assert.equal(result.stages[0].notes,"OK");
 assert.equal(result.inputs[0].quantity,2);
 assert.equal(result.qcChecks[0].measuredValue,65);
 assert.equal(result.substrate.components[0].percentage,80);
 assert.equal(result.performanceObservations[0].numericValue,3.5);
});

test("preserves absent measurements as null and does not mutate source records",()=>{
 const source={batch:{id:"b",batch_code:"B",name:"Batch",batch_type:"x",status:"planned",metadata:{}},stages:[],inputs:[],qcChecks:[],substrateProfile:null,substrateComponents:[],performanceObservations:[]};
 const before=structuredClone(source);
 const result=mapBatchDetail(source);
 assert.equal(result.batch.quantityPlanned,null);
 assert.equal(result.substrate,null);
 assert.deepEqual(source,before);
});

test("resolves culture, material and input references to readable codes without losing raw ids",()=>{
 const result=mapBatchDetail({
  batch:{id:"b1",batch_code:"LOT-1",culture_id:"c1",material_id:"m1",metadata:{}},
  linkedCultures:[{id:"c1",code:"CUL-001",culture_type:"liquid"}],
  linkedMaterials:[{id:"m1",material_code:"MAT-001",material_type:"grain",state:"active",generation:2}],
  linkedBatches:[{id:"b2",batch_code:"LOT-2",name:"Lot source"}],
  inputs:[{id:"i1",role:"spawn",input_batch_id:"b2",input_material_id:null},{id:"i2",role:"grain",input_batch_id:null,input_material_id:"m1"}]
 });
 assert.equal(result.batch.culture.code,"CUL-001");
 assert.equal(result.batch.material.code,"MAT-001");
 assert.equal(result.batch.material.generation,2);
 assert.equal(result.inputs[0].linkedBatch.code,"LOT-2");
 assert.equal(result.inputs[1].linkedMaterial.code,"MAT-001");
 assert.equal(result.inputs[0].inputBatchId,"b2");
});

test("exposes batch performance and lifecycle events through the shared activity model",()=>{
 const result=mapBatchDetail({
  batch:{id:"b1",batch_code:"LOT-1",metadata:{}},
  events:[{id:"e1",event_type:"inoculation",occurred_at:"2026-12-01",payload:{operator:"A"}}],
  performanceObservations:[{id:"p1",metric_code:"yield",numeric_value:"4.2",text_value:null,unit_code:"kg",observed_at:"2026-12-02",measurement_method:"weighing",instrument:"scale",quality_state:"valid",metadata:{replicate:1}}]
 });
 assert.deepEqual(result.activity.map(item=>item.sourceType),["batch_performance_observation","event"]);
 assert.equal(result.activity[0].value,"4.2 kg");
 assert.equal(result.activity[1].details.operator,"A");
});

\ntest("includes experimental-unit observations and measurements in the batch journal",()=>{\n const result=mapBatchDetail({\n  batch:{id:"b1",batch_code:"LOT-1",metadata:{}},\n  observations:[{id:"o1",variable_code:"surface",value_text:"white mycelium",observed_at:"2026-12-03",quality_state:"valid",metadata:{sample:"top"}}],\n  measurements:[{id:"m1",variable_code:"temperature",raw_value:24,raw_unit_code:"degC",normalized_value:24,normalized_unit_code:"degC",measured_at:"2026-12-04",method:"probe",instrument:"T1",quality_state:"valid",metadata:{}}]\n });\n assert.deepEqual(result.activity.map(item=>item.sourceType),["measurement","observation"]);\n assert.equal(result.activity[0].value,"24 degC");\n assert.equal(result.activity[1].value,"white mycelium");\n});\n