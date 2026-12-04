import assert from "node:assert/strict";
import test from "node:test";
import { transitionSyncState } from "./sync-state.ts";

test("starts an operation in the pending state", () => {
  assert.deepEqual(transitionSyncState("pending", "begin"), {
    ok: true,
    state: "syncing",
  });
});

test("allows a retryable failure to return to syncing", () => {
  assert.deepEqual(transitionSyncState("retryable_error", "begin"), {
    ok: true,
    state: "syncing",
  });
});

test("marks successful operations as terminally synchronized", () => {
  assert.deepEqual(transitionSyncState("syncing", "succeed"), {
    ok: true,
    state: "synced",
  });
  assert.deepEqual(transitionSyncState("synced", "succeed"), {
    ok: true,
    state: "synced",
  });
});

test("distinguishes retryable and permanent failures", () => {
  assert.deepEqual(transitionSyncState("syncing", "retry"), {
    ok: true,
    state: "retryable_error",
  });
  assert.deepEqual(transitionSyncState("syncing", "reject"), {
    ok: true,
    state: "permanent_error",
  });
});

test("rejects impossible state transitions", () => {
  assert.deepEqual(transitionSyncState("pending", "succeed"), {
    ok: false,
    error: "invalid_transition",
  });
  assert.deepEqual(transitionSyncState("synced", "begin"), {
    ok: false,
    error: "invalid_transition",
  });
  assert.deepEqual(transitionSyncState("permanent_error", "begin"), {
    ok: false,
    error: "invalid_transition",
  });
});
