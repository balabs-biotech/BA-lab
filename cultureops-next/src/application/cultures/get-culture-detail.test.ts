import assert from "node:assert/strict";
import test from "node:test";
import type { CultureDetailRepositoryPort } from "../ports/culture-detail-repository.ts";
import { getCultureDetail } from "./get-culture-detail.ts";

const organizationId = "8a85c45a-791f-48e1-b8f1-9b885a51cb17";
const cultureId = "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80";
const detail = {
  id: cultureId,
  code: "MYC-024",
  cultureType: "liquid_culture",
  materialId: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
  parentCultureId: null,
  startedAt: "2026-11-20T09:30:00.000Z",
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

function repository(
  getById: CultureDetailRepositoryPort["getById"],
): CultureDetailRepositoryPort {
  return { getById };
}

test("rejects invalid organization and culture identifiers before repository access", async () => {
  let calls = 0;
  const repo = repository(async () => {
    calls += 1;
    return { ok: true, detail };
  });

  assert.deepEqual(
    await getCultureDetail({ organizationId: "bad", cultureId }, repo),
    { ok: false, error: "invalid_identifier" },
  );
  assert.deepEqual(
    await getCultureDetail({ organizationId, cultureId: "bad" }, repo),
    { ok: false, error: "invalid_identifier" },
  );
  assert.equal(calls, 0);
});

test("returns not_found when the requested culture is not visible in the organization", async () => {
  const result = await getCultureDetail(
    { organizationId, cultureId },
    repository(async () => ({ ok: false, error: "not_found" })),
  );

  assert.deepEqual(result, { ok: false, error: "not_found" });
});

test("returns the culture record and its material context", async () => {
  const result = await getCultureDetail(
    { organizationId, cultureId },
    repository(async () => ({ ok: true, detail })),
  );

  assert.deepEqual(result, { ok: true, detail });
});

test("normalizes unexpected repository failures", async () => {
  const result = await getCultureDetail(
    { organizationId, cultureId },
    repository(async () => { throw new Error("database internals"); }),
  );

  assert.deepEqual(result, { ok: false, error: "read_failed" });
});
