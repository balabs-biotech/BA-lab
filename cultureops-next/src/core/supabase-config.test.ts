import assert from "node:assert/strict";
import test from "node:test";
import { readPublicSupabaseConfig } from "./supabase-config.ts";

test("reports missing configuration without throwing", () => {
  assert.deepEqual(readPublicSupabaseConfig({}), { status: "missing" });
});

test("reports which public setting is missing", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://project.supabase.co" }),
    { status: "incomplete", missing: ["key"] },
  );
});

test("rejects malformed project URLs", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({ VITE_SUPABASE_URL: "not-a-url", VITE_SUPABASE_ANON_KEY: "public-key" }),
    { status: "invalid", reason: "invalid_url" },
  );
});

test("rejects insecure remote endpoints", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({ VITE_SUPABASE_URL: "http://db.example.com", VITE_SUPABASE_ANON_KEY: "public-key" }),
    { status: "invalid", reason: "insecure_remote_url" },
  );
});

test("allows local HTTP endpoints for local development", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({ VITE_SUPABASE_URL: "http://127.0.0.1:54321", VITE_SUPABASE_ANON_KEY: "sb_publishable_local" }),
    { status: "ready", url: "http://127.0.0.1:54321", publishableKey: "sb_publishable_local" },
  );
});

test("rejects URL paths and embedded credentials", () => {
  const pathResult = readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://project.supabase.co/custom", VITE_SUPABASE_ANON_KEY: "public-key" });
  const credentialsResult = readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://user:pass@project.supabase.co", VITE_SUPABASE_ANON_KEY: "public-key" });
  assert.deepEqual(pathResult, { status: "invalid", reason: "url_path_not_allowed" });
  assert.deepEqual(credentialsResult, { status: "invalid", reason: "url_path_not_allowed" });
});

test("rejects Supabase secret keys and legacy service-role JWTs", () => {
  const secret = readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://project.supabase.co", VITE_SUPABASE_ANON_KEY: ["sb", "secret_do_not_ship"].join("_") });
  const payload = btoa(JSON.stringify({ role: "service_role" })).replace(/=/g, "");
  const jwt = readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://project.supabase.co", VITE_SUPABASE_ANON_KEY: `header.${payload}.signature` });
  assert.deepEqual(secret, { status: "invalid", reason: "privileged_key_not_allowed" });
  assert.deepEqual(jwt, { status: "invalid", reason: "privileged_key_not_allowed" });
});

test("accepts HTTPS and a browser-safe key", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({ VITE_SUPABASE_URL: "https://project.supabase.co", VITE_SUPABASE_ANON_KEY: "sb_publishable_example" }),
    { status: "ready", url: "https://project.supabase.co", publishableKey: "sb_publishable_example" },
  );
});


test("accepts legacy anon JWTs but rejects unknown browser credentials", () => {
  const publicPayload = btoa(JSON.stringify({ role: "anon" })).replace(/=/g, "");
  const legacyAnonJwt = `header.${publicPayload}.signature`;
  const accepted = readPublicSupabaseConfig({
    VITE_SUPABASE_URL: "https://project.supabase.co",
    VITE_SUPABASE_ANON_KEY: legacyAnonJwt,
  });
  const rejected = readPublicSupabaseConfig({
    VITE_SUPABASE_URL: "https://project.supabase.co",
    VITE_SUPABASE_ANON_KEY: "not-a-supabase-public-key",
  });
  assert.deepEqual(accepted, {
    status: "ready",
    url: "https://project.supabase.co",
    publishableKey: legacyAnonJwt,
  });
  assert.deepEqual(rejected, {
    status: "invalid",
    reason: "invalid_public_key",
  });
});


test("accepts the current publishable-key environment variable", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({
      VITE_SUPABASE_URL: "https://project.supabase.co",
      VITE_SUPABASE_PUBLISHABLE_KEY: "sb_publishable_current",
    }),
    { status: "ready", url: "https://project.supabase.co", publishableKey: "sb_publishable_current" },
  );
});

test("prefers the current publishable key when both key variables are present", () => {
  assert.deepEqual(
    readPublicSupabaseConfig({
      VITE_SUPABASE_URL: "https://project.supabase.co",
      VITE_SUPABASE_PUBLISHABLE_KEY: "sb_publishable_current",
      VITE_SUPABASE_ANON_KEY: "sb_publishable_legacy",
    }),
    { status: "ready", url: "https://project.supabase.co", publishableKey: "sb_publishable_current" },
  );
});
