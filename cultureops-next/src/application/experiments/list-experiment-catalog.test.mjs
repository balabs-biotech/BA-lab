import test from "node:test";
import assert from "node:assert/strict";
import { createListExperimentCatalog } from "./list-experiment-catalog.js";

test("requires an organization before listing the scientific registry", async () => {
  const useCase = createListExperimentCatalog({list:async()=>[]});
  await assert.rejects(useCase.execute(), /organisation/);
});

test("does not call the repository for a stale request", async () => {
  let called = false;
  const useCase = createListExperimentCatalog({list:async()=>{called=true;return [];}});
  assert.deepEqual(await useCase.execute({organizationId:"org-1",isCurrent:()=>false}), []);
  assert.equal(called, false);
});

test("passes organization scope and freshness guard to the repository", async () => {
  let received;
  const useCase = createListExperimentCatalog({list:async args=>{received=args;return [{id:"ex-1"}];}});
  const guard = () => true;
  assert.deepEqual(await useCase.execute({organizationId:"org-1",isCurrent:guard}), [{id:"ex-1"}]);
  assert.equal(received.organizationId, "org-1");
  assert.equal(received.isCurrent, guard);
});
