import assert from "node:assert/strict";
import test from "node:test";
import type { OrganizationMembershipContext } from "../../domain/auth/organization.ts";
import type { CultureRepositoryPort } from "../ports/culture-repository.ts";
import { CultureCatalogController } from "./culture-catalog-controller.ts";

const membership = (id: string): OrganizationMembershipContext => ({
  kind: "already_member",
  role: "member",
  organization: {
    id,
    code: "BA-LABS",
    name: "BA Labs",
  },
});

const culture = {
  id: "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80",
  code: "MYC-024",
  cultureType: "liquid_culture",
  materialId: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
  parentCultureId: null,
  startedAt: "2026-11-20T09:30:00.000Z",
  createdAt: "2026-11-20T09:30:00.000Z",
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => { resolve = res; });
  return { promise, resolve };
}

function repository(
  list: CultureRepositoryPort["listForOrganization"],
): CultureRepositoryPort {
  return { listForOrganization: list };
}

test("publishes loading then ready with the requested organization page", async () => {
  const controller = new CultureCatalogController(repository(async () => ({
    ok: true,
    rows: [culture],
  })));
  const states: string[] = [];
  controller.subscribe((state) => states.push(state.status));

  await controller.load(membership("8a85c45a-791f-48e1-b8f1-9b885a51cb17"), 1, 20);

  assert.deepEqual(states, ["idle", "loading", "ready"]);
  assert.deepEqual(controller.getState(), {
    status: "ready",
    organizationId: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
    page: {
      items: [culture],
      page: 1,
      pageSize: 20,
      hasNextPage: false,
    },
  });
});

test("publishes a stable read error without leaking database details", async () => {
  const controller = new CultureCatalogController(repository(async () => ({
    ok: false,
    error: "read_failed",
  })));

  await controller.load(membership("8a85c45a-791f-48e1-b8f1-9b885a51cb17"), 1, 20);

  assert.deepEqual(controller.getState(), {
    status: "error",
    organizationId: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
    error: "read_failed",
  });
});

test("discards a slower response from the previous organization", async () => {
  const first = deferred<Awaited<ReturnType<CultureRepositoryPort["listForOrganization"]>>>();
  let callCount = 0;
  const controller = new CultureCatalogController(repository(() => {
    callCount += 1;
    return callCount === 1
      ? first.promise
      : Promise.resolve({ ok: true, rows: [culture] });
  }));

  const oldLoad = controller.load(
    membership("8a85c45a-791f-48e1-b8f1-9b885a51cb17"),
    1,
    20,
  );
  await controller.load(
    membership("c7a2f192-4d58-4b10-ae9c-25f2d0a98914"),
    1,
    20,
  );

  first.resolve({ ok: true, rows: [] });
  await oldLoad;

  assert.deepEqual(controller.getState(), {
    status: "ready",
    organizationId: "c7a2f192-4d58-4b10-ae9c-25f2d0a98914",
    page: {
      items: [culture],
      page: 1,
      pageSize: 20,
      hasNextPage: false,
    },
  });
});

test("clear invalidates an outstanding request and returns to idle", async () => {
  const pending = deferred<Awaited<ReturnType<CultureRepositoryPort["listForOrganization"]>>>();
  const controller = new CultureCatalogController(repository(() => pending.promise));

  const load = controller.load(
    membership("8a85c45a-791f-48e1-b8f1-9b885a51cb17"),
    1,
    20,
  );
  controller.clear();
  pending.resolve({ ok: true, rows: [culture] });
  await load;

  assert.deepEqual(controller.getState(), { status: "idle" });
});
