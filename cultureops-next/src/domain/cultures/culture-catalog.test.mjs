import test from "node:test";
import assert from "node:assert/strict";
import { filterCultures } from "./culture-catalog.js";

const cultures = [
  { id: "c-1", code: "PLEU-001", name: "Pleurotus ostreatus", status: "active" },
  { id: "c-2", code: "GAN-002", name: "Ganoderma lucidum", status: "archived" },
  { id: "c-3", code: "PLEU-003", name: "Pleurotus eryngii", status: "active" }
];

test("returns every culture when the search and status filters are empty", () => {
  assert.deepEqual(filterCultures(cultures), cultures);
});

test("searches by code and name without case sensitivity", () => {
  assert.deepEqual(
    filterCultures(cultures, { query: "pleu" }).map(item => item.id),
    ["c-1", "c-3"]
  );
  assert.deepEqual(
    filterCultures(cultures, { query: "GAN-002" }).map(item => item.id),
    ["c-2"]
  );
});

test("filters by status independently of the search query", () => {
  assert.deepEqual(
    filterCultures(cultures, { status: "active" }).map(item => item.id),
    ["c-1", "c-3"]
  );
});

test("combines search and status filters", () => {
  assert.deepEqual(
    filterCultures(cultures, { query: "pleurotus", status: "active" }).map(item => item.id),
    ["c-1", "c-3"]
  );
  assert.deepEqual(
    filterCultures(cultures, { query: "pleurotus", status: "archived" }).map(item => item.id),
    []
  );
});

test("does not mutate the source collection", () => {
  const original = cultures.map(item => ({ ...item }));
  filterCultures(cultures, { query: "pleurotus" });
  assert.deepEqual(cultures, original);
});

test("handles empty input and unknown status values safely", () => {
  assert.deepEqual(filterCultures([]), []);
  assert.deepEqual(filterCultures(cultures, { status: "unknown" }), []);
});
