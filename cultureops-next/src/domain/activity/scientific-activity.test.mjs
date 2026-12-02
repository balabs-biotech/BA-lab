import test from "node:test";
import assert from "node:assert/strict";
import { mapScientificActivity } from "./scientific-activity.js";

test("normalizes culture events, observations and measurements into one newest-first stream", () => {
  const activity = mapScientificActivity({
    events: [{ id:"e1", event_type:"transfer", occurred_at:"2026-12-01T08:00:00Z", payload:{ note:"Passage" } }],
    observations: [{ id:"o1", variable_code:"growth", value_text:"Dense", observed_at:"2026-12-03T08:00:00Z", quality_state:"valid", metadata:{ zone:"A" } }],
    measurements: [{ id:"m1", variable_code:"temperature", raw_value:23, raw_unit_code:"degC", normalized_value:23, normalized_unit_code:"degC", measured_at:"2026-12-02T08:00:00Z", method:"probe", instrument:"T1", quality_state:"valid", exclusion_reason:null }]
  });

  assert.deepEqual(activity.map(item => item.kind), ["observation", "measurement", "event"]);
  assert.equal(activity[0].sourceType, "observation");
  assert.equal(activity[0].value, "Dense");
  assert.deepEqual(activity[0].details, { zone:"A" });
  assert.equal(activity[1].value, "23 degC");
  assert.equal(activity[1].details.method, "probe");
  assert.deepEqual(activity[2].details, { note:"Passage" });
});

test("normalizes batch performance records with numeric and text values", () => {
  const [record] = mapScientificActivity({
    performanceObservations: [{
      id:"p1", metric_code:"yield", numeric_value:"3.5", text_value:null,
      unit_code:"kg", observed_at:"2026-12-02", measurement_method:"weighing",
      instrument:"scale", quality_state:"valid", exclusion_reason:null, metadata:{replicate:2}
    }]
  });
  assert.equal(record.kind, "performance");
  assert.equal(record.code, "yield");
  assert.equal(record.value, "3.5 kg");
  assert.equal(record.details.method, "weighing");
  assert.equal(record.details.replicate, 2);
});

test("keeps missing timestamps last and does not mutate source records", () => {
  const source = {
    events: [{ id:"e1", event_type:"note", occurred_at:null, payload:{} }],
    observations: [{ id:"o1", variable_code:"appearance", value_text:"white", observed_at:"2026-12-01" }]
  };
  const before = structuredClone(source);
  const activity = mapScientificActivity(source);
  assert.deepEqual(activity.map(item => item.id), ["o1", "e1"]);
  assert.deepEqual(source, before);
});

test("returns an empty list when no scientific records exist", () => {
  assert.deepEqual(mapScientificActivity({}), []);
});
