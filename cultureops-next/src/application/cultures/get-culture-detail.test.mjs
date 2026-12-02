import test from "node:test";
import assert from "node:assert/strict";
import { createGetCultureDetail } from "./get-culture-detail.js";

test("requires organization and culture identifiers", async () => {
  const useCase = createGetCultureDetail({ getById: async () => ({}) });
  await assert.rejects(useCase.execute({ organizationId:"org-1" }), /culture/i);
  await assert.rejects(useCase.execute({ cultureId:"c-1" }), /organisation/i);
});

test("loads a detail only within the requested organization", async () => {
  let input;
  const expected = { culture: { id:"c-1" }, activity: [] };
  const useCase = createGetCultureDetail({
    getById: async args => { input = args; return expected; }
  });
  assert.equal(await useCase.execute({ organizationId:"org-1", cultureId:"c-1" }), expected);
  assert.equal(input.organizationId, "org-1");
  assert.equal(input.cultureId, "c-1");
});

test("does not load a detail for a stale navigation request", async () => {
  let called = false;
  const useCase = createGetCultureDetail({
    getById: async () => { called = true; return {}; }
  });
  assert.equal(await useCase.execute({
    organizationId:"org-1", cultureId:"c-1", isCurrent:() => false
  }), null);
  assert.equal(called, false);
});

test("rejects unsupported biological domains", async () => {
  const useCase = createGetCultureDetail({ getById: async () => ({}) });
  await assert.rejects(
    useCase.execute({ organizationId:"org-1", cultureId:"c-1", domain:"agronomy" }),
    /non pris en charge/i
  );
});
