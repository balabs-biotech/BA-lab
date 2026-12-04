import assert from "node:assert/strict";
import test from "node:test";
import type { CultureDetailRepositoryPort } from "../ports/culture-detail-repository.ts";
import { CultureDetailController } from "./culture-detail-controller.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";
const firstId = "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80";
const secondId = "c7a2f192-4d58-4b10-ae9c-25f2d0a98914";
const detail = {
  id: firstId,
  code: "MYC-024",
  cultureType: "liquid_culture",
  materialId: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
  parentCultureId: null,
  startedAt: null,
  createdAt: "2026-11-20T09:30:00.000Z",
  experimentId: null,
  experimentalUnitId: null,
  protocolVersionId: null,
  environmentId: null,
  mediumBatchId: null,
  material: {
    id: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
    code: "MAT-024",
    type: "liquid_culture",
    state: "active",
    generation: 2,
    parentMaterialId: null,
    strainId: null,
  },
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => { resolve = res; });
  return { promise, resolve };
}

function repository(
  getById: CultureDetailRepositoryPort["getById"],
): CultureDetailRepositoryPort {
  return { getById };
}

test("publishes loading then ready for the selected culture", async () => {
  const controller = new CultureDetailController(repository(async () => ({
    ok: true,
    detail,
  })));
  const statuses: string[] = [];
  controller.subscribe((state) => statuses.push(state.status));

  await controller.load(organizationId, firstId);

  assert.deepEqual(statuses, ["idle", "loading", "ready"]);
  assert.deepEqual(controller.getState(), {
    status: "ready",
    organizationId,
    cultureId: firstId,
    detail,
  });
});

test("discards a slower detail response after another culture is selected", async () => {
  const first = deferred<Awaited<ReturnType<CultureDetailRepositoryPort["getById"]>>>();
  let calls = 0;
  const controller = new CultureDetailController(repository(() => {
    calls += 1;
    return calls === 1
      ? first.promise
      : Promise.resolve({ ok: true, detail: { ...detail, id: secondId, code: "MYC-025" } });
  }));

  const oldLoad = controller.load(organizationId, firstId);
  await controller.load(organizationId, secondId);
  first.resolve({ ok: true, detail });
  await oldLoad;

  assert.equal(controller.getState().status, "ready");
  if (controller.getState().status === "ready") {
    assert.equal(controller.getState().cultureId, secondId);
    assert.equal(controller.getState().detail.code, "MYC-025");
  }
});

test("clear invalidates a pending detail request", async () => {
  const pending = deferred<Awaited<ReturnType<CultureDetailRepositoryPort["getById"]>>>();
  const controller = new CultureDetailController(repository(() => pending.promise));

  const loading = controller.load(organizationId, firstId);
  controller.clear();
  pending.resolve({ ok: true, detail });
  await loading;

  assert.deepEqual(controller.getState(), { status: "idle" });
});

test("publishes a stable not-found state", async () => {
  const controller = new CultureDetailController(repository(async () => ({
    ok: false,
    error: "not_found",
  })));

  await controller.load(organizationId, firstId);

  assert.deepEqual(controller.getState(), {
    status: "error",
    organizationId,
    cultureId: firstId,
    error: "not_found",
  });
});
