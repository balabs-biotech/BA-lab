import assert from "node:assert/strict";
import test from "node:test";
import { createOperationEnvelope } from "./operation-envelope.ts";

const validInput = {
  operationId: "0b98b2c7-92c5-4d12-8a2a-1e7e5b2c3d44",
  organizationId: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
  actorUserId: "c7a2f192-4d58-4b10-ae9c-25f2d0a98914",
  aggregateType: "culture",
  aggregateId: "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80",
  operationType: "culture.observation.recorded",
  schemaVersion: 1,
  occurredAt: "2026-12-02T18:00:00.000Z",
  payload: {
    observationType: "contamination_check",
    result: "clear",
    notes: "Aucune contamination visible",
  },
};

test("creates a stable, versioned operation envelope from valid input", () => {
  const result = createOperationEnvelope(validInput);

  assert.deepEqual(result, {
    ok: true,
    value: validInput,
    idempotencyKey: validInput.operationId,
  });
});

test("rejects malformed operation and organization identifiers", () => {
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, operationId: "not-an-id" }),
    { ok: false, error: "invalid_identifier" },
  );
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, organizationId: "not-an-id" }),
    { ok: false, error: "invalid_identifier" },
  );
});

test("rejects invalid event names and unsupported schema versions", () => {
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, operationType: "DELETE * FROM cultures" }),
    { ok: false, error: "invalid_operation_type" },
  );
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, schemaVersion: 0 }),
    { ok: false, error: "unsupported_schema_version" },
  );
});

test("rejects invalid timestamps", () => {
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, occurredAt: "yesterday" }),
    { ok: false, error: "invalid_timestamp" },
  );
});

test("rejects non-JSON payloads and non-finite numbers", () => {
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, payload: { value: Number.NaN } }),
    { ok: false, error: "invalid_payload" },
  );
  const cyclic: { self?: unknown } = {};
  cyclic.self = cyclic;
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, payload: cyclic }),
    { ok: false, error: "invalid_payload" },
  );
});

test("rejects oversized or excessively nested payloads", () => {
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, payload: { text: "x".repeat(65_537) } }),
    { ok: false, error: "invalid_payload" },
  );
  let nested: unknown = "end";
  for (let index = 0; index < 15; index += 1) nested = { child: nested };
  assert.deepEqual(
    createOperationEnvelope({ ...validInput, payload: nested }),
    { ok: false, error: "invalid_payload" },
  );
});
