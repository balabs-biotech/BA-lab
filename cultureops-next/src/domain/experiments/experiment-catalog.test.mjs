import test from "node:test";
import assert from "node:assert/strict";
import { mapExperimentCatalog, filterExperimentCatalog, getExperimentDetail } from "./experiment-catalog.js";

test("maps experiments with their units and related batches/cultures", () => {
  const rows = mapExperimentCatalog({
    experiments: [{id:"ex-1",project_id:"pr-1",code:"EXP-01",name:"Croissance",design:{factor:"temperature"},created_at:"2026-11-01"}],
    projects: [{id:"pr-1",code:"PROJ-01",name:"Pleurote"}],
    units: [{id:"u-1",experiment_id:"ex-1",unit_code:"U-01",replicate_no:2,treatment_code:"T-A",batch_id:"b-1",metadata:{temperature:24}}],
    batches: [{id:"b-1",batch_code:"LOT-01",protocol_version_id:"pv-1"}],
    cultures: [{id:"c-1",code:"PLEU-01",experimental_unit_id:"u-1",protocol_version_id:"pv-2"}],
    protocols: [{id:"p-1",code:"PROT-01",name:"Préparation"}],
    protocolVersions: [
      {id:"pv-1",protocol_id:"p-1",version:"1.0"},
      {id:"pv-2",protocol_id:"p-1",version:"2.0"}
    ]
  });
  assert.equal(rows.length,1);
  assert.equal(rows[0].code,"EXP-01");
  assert.equal(rows[0].unitCount,1);
  assert.deepEqual(rows[0].units[0], {
    id:"u-1", code:"U-01", replicate:2, treatment:"T-A",
    batch:{id:"b-1",code:"LOT-01"}, culture:{id:"c-1",code:"PLEU-01"}, metadata:{temperature:24},
    appliedProtocols:[
      {source:"lot",id:"pv-1",version:"1.0",code:"PROT-01",name:"Préparation"},
      {source:"culture",id:"pv-2",version:"2.0",code:"PROT-01",name:"Préparation"}
    ],
    journal:[]
  });
  assert.deepEqual(rows[0].design,{factor:"temperature"});
  assert.deepEqual(rows[0].project,{id:"pr-1",code:"PROJ-01",name:"Pleurote"});
});

test("maps protocols with their ordered versions and preserves version content", () => {
  const rows = mapExperimentCatalog({
    protocols:[{id:"p-1",code:"PROT-01",name:"Préparation",protocol_type:"media",description:"Fiche opératoire"}],
    protocolVersions:[{id:"pv-1",protocol_id:"p-1",version:"1.2",content:"Étapes",parameters:{temperature:24,humidity:85},created_at:"2026-11-02"}]
  });
  assert.equal(rows[0].code,"PROT-01");
  assert.deepEqual(rows[0].versions,[{id:"pv-1",version:"1.2",content:"Étapes",parameters:{temperature:24,humidity:85},createdAt:"2026-11-02"}]);
});

test("filters experiments and protocols by text query", () => {
  const rows = mapExperimentCatalog({
    experiments:[{id:"e1",code:"EXP-01",name:"Croissance fongique"}],
    protocols:[{id:"p1",code:"P-01",name:"Stérilisation"}]
  });
  assert.deepEqual(filterExperimentCatalog(rows,{kind:"experiment",query:"fongique"}).map(x=>x.code),["EXP-01"]);
  assert.deepEqual(filterExperimentCatalog(rows,{kind:"protocol",query:"stérilisation"}).map(x=>x.code),["P-01"]);
});

test("compares structured parameters between consecutive protocol versions", async () => {
  const { compareProtocolParameters } = await import("./experiment-catalog.js");
  assert.deepEqual(compareProtocolParameters(
    {temperature:24,humidity:80,medium:"PDA"},
    {temperature:25,medium:"PDA",light:false}
  ),[
    {key:"temperature",previous:24,current:25},
    {key:"humidity",previous:80,current:undefined},
    {key:"light",previous:undefined,current:false}
  ]);
});

test("returns no parameter changes when versions are identical", async () => {
  const { compareProtocolParameters } = await import("./experiment-catalog.js");
  assert.deepEqual(compareProtocolParameters({temperature:24},{temperature:24}),[]);
});

test("links protocol versions back to the experiment units, batches and cultures that use them", () => {
  const rows = mapExperimentCatalog({
    experiments:[{id:"e-1",code:"EXP-01",name:"Essai"}],
    units:[{id:"u-1",experiment_id:"e-1",unit_code:"U-01",batch_id:"b-1"}],
    batches:[{id:"b-1",batch_code:"LOT-01",protocol_version_id:"pv-1"}],
    cultures:[{id:"c-1",code:"CUL-01",experimental_unit_id:"u-1",protocol_version_id:"pv-2"}],
    protocols:[{id:"p-1",code:"P-01",name:"Protocole"}],
    protocolVersions:[
      {id:"pv-1",protocol_id:"p-1",version:"1.0"},
      {id:"pv-2",protocol_id:"p-1",version:"2.0"}
    ]
  });
  const protocol=rows.find(row=>row.kind==="protocol");
  assert.deepEqual(protocol.usages,[
    {versionId:"pv-1",version:"1.0",experimentCode:"EXP-01",unitCode:"U-01",source:"lot",referenceId:"b-1",referenceCode:"LOT-01"},
    {versionId:"pv-2",version:"2.0",experimentCode:"EXP-01",unitCode:"U-01",source:"culture",referenceId:"c-1",referenceCode:"CUL-01"}
  ]);
});

test("selects one experiment detail by ID and returns null for missing IDs", () => {
  const rows = mapExperimentCatalog({
    experiments:[{id:"e-1",code:"EXP-01",name:"Essai A"},{id:"e-2",code:"EXP-02",name:"Essai B"}],
    units:[{id:"u-1",experiment_id:"e-2",unit_code:"U-02"}]
  });
  assert.equal(getExperimentDetail(rows,"e-2").code,"EXP-02");
  assert.equal(getExperimentDetail(rows,"e-2").units.length,1);
  assert.equal(getExperimentDetail(rows,"missing"),null);
});


test("exposes an empty usage list when a protocol version has no linked experimental unit", () => {
  const rows = mapExperimentCatalog({
    protocols:[{id:"p-1",code:"P-01",name:"Protocole"}],
    protocolVersions:[{id:"pv-1",protocol_id:"p-1",version:"1.0"}]
  });
  assert.deepEqual(rows[0].usages,[]);
});


test("attaches unit observations, measurements and events to a chronological scientific journal", () => {
  const rows = mapExperimentCatalog({
    experiments:[{id:"e-1",code:"EXP-01",name:"Essai"}],
    units:[{id:"u-1",experiment_id:"e-1",unit_code:"U-01"}],
    events:[{id:"ev-1",experimental_unit_id:"u-1",event_type:"incubation",occurred_at:"2026-11-01T09:00:00Z",payload:{temperature:24}}],
    observations:[{id:"o-1",experimental_unit_id:"u-1",event_id:"ev-1",variable_code:"aspect",value_text:"Blanc",observed_at:"2026-11-01T10:00:00Z",quality_state:"valid"}],
    measurements:[{id:"m-1",experimental_unit_id:"u-1",variable_code:"temperature",raw_value:24,raw_unit_code:"C",normalized_value:24,normalized_unit_code:"C",measured_at:"2026-11-01T11:00:00Z",method:"probe",instrument:"T-1",quality_state:"valid"}]
  });
  assert.deepEqual(rows[0].units[0].journal.map(item=>item.kind),["event","observation","measurement"]);
  assert.deepEqual(rows[0].units[0].journal.map(item=>item.id),["ev-1","o-1","m-1"]);
  assert.equal(rows[0].units[0].journal[1].value,"Blanc");
  assert.equal(rows[0].units[0].journal[2].unitCode,"C");
});

test("deduplicates event-linked and directly linked observations and measurements", () => {
  const rows = mapExperimentCatalog({
    experiments:[{id:"e-1",code:"EXP-01",name:"Essai"}],
    units:[{id:"u-1",experiment_id:"e-1",unit_code:"U-01"}],
    events:[{id:"ev-1",experimental_unit_id:"u-1",occurred_at:"2026-11-01T09:00:00Z"}],
    observations:[{id:"o-1",experimental_unit_id:"u-1",event_id:"ev-1",observed_at:"2026-11-01T10:00:00Z",value_text:"OK"}],
    measurements:[{id:"m-1",experimental_unit_id:"u-1",event_id:"ev-1",measured_at:"2026-11-01T11:00:00Z",raw_value:1}]
  });
  assert.equal(rows[0].units[0].journal.filter(item=>item.id==="o-1").length,1);
  assert.equal(rows[0].units[0].journal.filter(item=>item.id==="m-1").length,1);
});
