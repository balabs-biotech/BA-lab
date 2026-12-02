import assert from "node:assert/strict";
import test from "node:test";
import { createCultureOpsRuntime } from "./create-runtime.ts";

test("does not instantiate Supabase when public configuration is missing", () => {
  const runtime = createCultureOpsRuntime({});
  assert.deepEqual(runtime, {
    status: "configuration_required",
    configuration: { status: "missing" },
  });
});

test("fails closed when an invalid browser key is supplied", () => {
  const runtime = createCultureOpsRuntime({
    VITE_SUPABASE_URL: "https://project.supabase.co",
    VITE_SUPABASE_PUBLISHABLE_KEY: "service_role",
  });
  assert.deepEqual(runtime, {
    status: "configuration_required",
    configuration: {
      status: "invalid",
      reason: "privileged_key_not_allowed",
    },
  });
});

test("creates one ready runtime from a browser-safe Supabase configuration", () => {
  const runtime = createCultureOpsRuntime({
    VITE_SUPABASE_URL: "https://project.supabase.co",
    VITE_SUPABASE_PUBLISHABLE_KEY: "sb_publishable_example",
  });

  assert.equal(runtime.status, "ready");
  if (runtime.status !== "ready") return;

  assert.equal(typeof runtime.authentication.signInWithPassword, "function");
  assert.equal(typeof runtime.authentication.signOut, "function");
  assert.equal(typeof runtime.sessionController.start, "function");
  assert.equal(typeof runtime.cultureCatalog.load, "function");
  assert.equal(typeof runtime.cultureCatalog.clear, "function");
  assert.equal(typeof runtime.cultureDetail.load, "function");
  assert.equal(typeof runtime.cultureDetail.clear, "function");
});
