import test from "node:test";
import assert from "node:assert/strict";
import { mapCultureDetail } from "./culture-detail.js";

test("maps the culture, lineage and scientific record into one stable detail model", () => {
  const detail = mapCultureDetail({
    culture: { id:"c-1", code:"PLEU-001", culture_type:"broth", material_id:"m-1", parent_culture_id:"c-0", started_at:"2026-11-01", created_at:"2026-10-30", metadata:{domain:"mycology",notes:"Initial isolation"} },
    material: { id:"m-1", material_code:"LC-001", state:"active", generation:2, material_type:"liquid_culture" },
    cultureType: { code:"broth", label:"Culture liquide" },
    parent: { id:"c-0", code:"PLEU-000", culture_type:"agar" },
    children: [{ id:"c-2", code:"PLEU-002", culture_type:"grain" }],
    events: [{ id:"e-1", event_type:"transfer", occurred_at:"2026-11-04", payload:{note:"Transfer"} }],
    measurements: [{ id:"m-2", variable_code:"temperature", raw_value:24, raw_unit_code:"degC", normalized_value:24, normalized_unit_code:"degC", measured_at:"2026-11-06", quality_state:"valid", sample_id:"s-1" }],
    observations: [{ id:"o-2", variable_code:"growth", value_text:"Dense mycelium", observed_at:"2026-11-05", quality_state:"valid", sample_id:"s-1" }],
    variables: [{ code:"temperature", label:"Température" }, { code:"growth", label:"Croissance" }],
    units: [{ code:"degC", label:"°C" }],
    samples: [{ id:"s-1", code:"ECH-001" }]
  });

  assert.equal(detail.culture.code, "PLEU-001");
  assert.equal(detail.material.state, "active");
  assert.equal(detail.lineage.parent.code, "PLEU-000");
  assert.equal(detail.lineage.children[0].code, "PLEU-002");
  assert.deepEqual(detail.activity.map(item => item.kind), ["measurement", "observation", "event"]);
  assert.equal(detail.activity[0].value, "24 °C");
  assert.equal(detail.activity[0].label, "Température");
  assert.equal(detail.activity[0].code, "temperature");
  assert.equal(detail.activity[0].details.sampleCode, "ECH-001");
  assert.equal(detail.activity[1].label, "Croissance");
});

test("rejects incomplete culture references instead of inventing missing relations", () => {
  assert.throws(() => mapCultureDetail({
    culture: { id:"c-1", code:"PLEU-001", culture_type:"broth", material_id:"m-1" },
    material: null,
    cultureType: { code:"broth", label:"Culture liquide" },
    events: [], observations: [], measurements: []
  }), error => error.code === "CULTURE_DETAIL_MATERIAL_MISSING");
});

test("supports a culture with no parent, children or activity", () => {
  const detail = mapCultureDetail({
    culture: { id:"c-1", code:"PLEU-001", culture_type:"broth", material_id:"m-1", metadata:{} },
    material: { id:"m-1", material_code:"LC-001", state:"active", generation:null },
    cultureType: { code:"broth", label:"Culture liquide" },
    parent: null, children: [], events: [], observations: [], measurements: []
  });
  assert.equal(detail.lineage.parent, null);
  assert.deepEqual(detail.lineage.children, []);
  assert.deepEqual(detail.activity, []);
});


test("maps linked experiment and the exact protocol version used by the culture", () => {
  const detail = mapCultureDetail({
    culture: { id:"c-1", code:"PLEU-001", culture_type:"broth", material_id:"m-1", experiment_id:"ex-1", protocol_version_id:"pv-1" },
    material: { id:"m-1", material_code:"LC-001", state:"active" },
    cultureType: { code:"broth", label:"Culture liquide" },
    experiment: { id:"ex-1", code:"EXP-01", name:"Croissance comparée" },
    protocolVersion: { id:"pv-1", protocol_id:"p-1", version:"2.1" },
    protocol: { id:"p-1", code:"PROT-01", name:"Préparation du milieu" }
  });
  assert.deepEqual(detail.experiment, { id:"ex-1", code:"EXP-01", name:"Croissance comparée" });
  assert.deepEqual(detail.protocol, { id:"p-1", code:"PROT-01", name:"Préparation du milieu", version:"2.1", versionId:"pv-1" });
});
