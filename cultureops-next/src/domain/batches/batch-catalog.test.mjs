import test from "node:test";
import assert from "node:assert/strict";
import { mapBatchCatalogRows, filterBatches } from "./batch-catalog.js";

const rows = [
  { id:"b1", batch_code:"LOT-001", name:"Pleurotus", batch_type:"incubation", status:"active", current_stage:"incubation", planned_at:"2026-12-01", started_at:"2026-12-02", completed_at:null, quantity_planned:20, quantity_actual:18, quantity_unit_code:"kg", created_at:"2026-11-30", metadata:{} },
  { id:"b2", batch_code:"LOT-002", name:"Trichoderma", batch_type:"production", status:"completed", current_stage:null, planned_at:null, started_at:null, completed_at:"2026-11-29", quantity_planned:null, quantity_actual:null, quantity_unit_code:null, created_at:"2026-11-28", metadata:{} }
];

test("maps persisted batch fields and related stage summaries without inventing values", () => {
  const result = mapBatchCatalogRows(rows, [{ batch_id:"b1", status:"completed" }, { batch_id:"b1", status:"active" }]);
  assert.equal(result[0].code, "LOT-001");
  assert.equal(result[0].name, "Pleurotus");
  assert.equal(result[0].stageCount, 2);
  assert.equal(result[0].completedStageCount, 1);
  assert.equal(result[0].quantityPlanned, 20);
  assert.equal(result[1].quantityPlanned, null);
});

test("filters batches by code, name, type, status and current stage", () => {
  const batches = mapBatchCatalogRows(rows, []);
  assert.deepEqual(filterBatches(batches, { query:"tricho" }).map(x=>x.id), ["b2"]);
  assert.deepEqual(filterBatches(batches, { status:"active" }).map(x=>x.id), ["b1"]);
  assert.deepEqual(filterBatches(batches, { query:"incubation", status:"active" }).map(x=>x.id), ["b1"]);
});

test("does not mutate source rows", () => {
  const original = structuredClone(rows);
  mapBatchCatalogRows(rows, []);
  assert.deepEqual(rows, original);
});
