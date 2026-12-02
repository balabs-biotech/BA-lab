import test from "node:test";
import assert from "node:assert/strict";
import { createListCultures } from "./list-cultures.js";

test("requires an organization before delegating to the repository", async () => {
  const useCase = createListCultures({ list: async () => [] });
  await assert.rejects(useCase.execute({ domain: "mycology" }), /organisation/i);
});

test("returns the repository catalogue for the requested organization and domain", async () => {
  let received;
  const expected = [{ id: "c-1", code: "PLEU-001" }];
  const useCase = createListCultures({
    list: async input => { received = input; return expected; }
  });
  const result = await useCase.execute({
    organizationId: "org-1",
    domain: "mycology",
    isCurrent: () => true
  });
  assert.deepEqual(result, expected);
  assert.equal(received.organizationId, "org-1");
  assert.equal(received.domain, "mycology");
});

test("does not call the repository when the request is already stale", async () => {
  let called = false;
  const useCase = createListCultures({
    list: async () => { called = true; return []; }
  });
  assert.deepEqual(await useCase.execute({
    organizationId: "org-1",
    domain: "mycology",
    isCurrent: () => false
  }), []);
  assert.equal(called, false);
});

test("rejects unsupported sector domains at the application boundary", async () => {
  const useCase = createListCultures({ list: async () => [] });
  await assert.rejects(
    useCase.execute({ organizationId: "org-1", domain: "agronomy" }),
    /non pris en charge/i
  );
});
