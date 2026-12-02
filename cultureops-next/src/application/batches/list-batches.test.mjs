import test from "node:test";
import assert from "node:assert/strict";
import { createListBatches } from "./list-batches.js";

test("requires an organization before reading batches", async () => {
  const useCase = createListBatches({ list: async () => [] });
  await assert.rejects(useCase.execute(), /organisation/);
});

test("rejects stale requests and forwards the organization scope", async () => {
  let received;
  const useCase = createListBatches({ list: async input => { received = input; return [{ id:"b1" }]; } });
  const result = await useCase.execute({ organizationId:"org-1" });
  assert.equal(received.organizationId, "org-1");
  assert.deepEqual(result, [{ id:"b1" }]);
  assert.deepEqual(await useCase.execute({ organizationId:"org-1", isCurrent:()=>false }), []);
});
