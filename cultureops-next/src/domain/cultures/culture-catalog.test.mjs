import test from "node:test";
import assert from "node:assert/strict";
import { filterCultures } from "./culture-catalog.js";

const cultures = [
  { id: "c-1", code: "PLEU-001", cultureTypeLabel: "Liquid", materialCode: "LC-001", materialState: "active" },
  { id: "c-2", code: "GAN-002", cultureTypeLabel: "Agar", materialCode: "AG-002", materialState: "archived" },
  { id: "c-3", code: "PLEU-003", cultureTypeLabel: "Grain spawn", materialCode: "GS-003", materialState: "depleted" }
];

test("returns every culture when the search and material-state filters are empty", () => {
  assert.deepEqual(filterCultures(cultures), cultures);
});

test("searches by culture code, material code and culture type without case sensitivity", () => {
  assert.deepEqual(filterCultures(cultures, { query: "pleu" }).map(item => item.id), ["c-1", "c-3"]);
  assert.deepEqual(filterCultures(cultures, { query: "lc-001" }).map(item => item.id), ["c-1"]);
  assert.deepEqual(filterCultures(cultures, { query: "AGAR" }).map(item => item.id), ["c-2"]);
});

test("filters by the linked material state", () => {
  assert.deepEqual(filterCultures(cultures, { materialState: "active" }).map(item => item.id), ["c-1"]);
  assert.deepEqual(filterCultures(cultures, { materialState: "depleted" }).map(item => item.id), ["c-3"]);
});

test("combines search and material-state filters", () => {
  assert.deepEqual(filterCultures(cultures, { query: "pleurotus", materialState: "active" }), []);
  assert.deepEqual(filterCultures(cultures, { query: "pleu", materialState: "depleted" }).map(item => item.id), ["c-3"]);
});

test("does not mutate the source collection", () => {
  const original = cultures.map(item => ({ ...item }));
  filterCultures(cultures, { query: "pleu" });
  assert.deepEqual(cultures, original);
});

test("handles empty input and unknown material states safely", () => {
  assert.deepEqual(filterCultures([]), []);
  assert.deepEqual(filterCultures(cultures, { materialState: "unknown" }), []);
});
