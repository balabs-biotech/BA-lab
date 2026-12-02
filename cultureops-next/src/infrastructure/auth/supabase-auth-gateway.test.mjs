import test from "node:test";
import assert from "node:assert/strict";
import { createCultureOpsAuthGateway } from "./supabase-auth-gateway.js";

function createSupabase(overrides = {}) {
  const calls = [];
  const supabase = {
    auth: {
      getSession: async () => ({ data: { session: { user: { id: "user-1" } } }, error: null }),
      signOut: async options => { calls.push(["signOut", options]); return { error: null }; },
      signInWithPassword: async credentials => { calls.push(["signIn", credentials]); return { error: null }; },
      signUp: async credentials => { calls.push(["signUp", credentials]); return { data: { session: null }, error: null }; },
      onAuthStateChange: callback => { calls.push(["subscribe", callback]); return { data: { subscription: { unsubscribe() {} } } }; },
      ...overrides.auth
    },
    functions: {
      invoke: async (name, options) => {
        calls.push(["invoke", name, options]);
        return { data: { ok: true, organization: { id: "org-1", code: "BA-LABS" }, role: "owner" }, error: null };
      },
      ...overrides.functions
    }
  };
  return { supabase, calls };
}

test("returns the current session without inventing an organization context", async () => {
  const { supabase } = createSupabase();
  const gateway = createCultureOpsAuthGateway(supabase);
  assert.deepEqual(await gateway.getSession(), { user: { id: "user-1" } });
});

test("claims the existing BA-LABS organization through the existing Edge Function", async () => {
  const { supabase, calls } = createSupabase();
  const gateway = createCultureOpsAuthGateway(supabase);
  assert.deepEqual(await gateway.claimOrganization(), {
    id: "org-1", code: "BA-LABS", role: "owner"
  });
  assert.deepEqual(calls.find(call => call[0] === "invoke"), ["invoke", "claim-ba-labs", { body: {} }]);
});

test("rejects a claim response without an organization identifier", async () => {
  const { supabase } = createSupabase({
    functions: { invoke: async () => ({ data: { ok: true, organization: {} }, error: null }) }
  });
  const gateway = createCultureOpsAuthGateway(supabase);
  await assert.rejects(gateway.claimOrganization(), /identifiant/i);
});

test("clears only the local session when the refresh token is invalid", async () => {
  const { supabase, calls } = createSupabase({
    auth: { getSession: async () => ({ data: null, error: { message: "Invalid Refresh Token: Already Used" } }) }
  });
  const gateway = createCultureOpsAuthGateway(supabase);
  await assert.rejects(gateway.getSession(), /session.*plus valide/i);
  assert.deepEqual(calls.find(call => call[0] === "signOut"), ["signOut", { scope: "local" }]);
});

test("forwards auth-state subscriptions and returns the Supabase subscription", () => {
  const { supabase } = createSupabase();
  const gateway = createCultureOpsAuthGateway(supabase);
  const callback = () => {};
  const subscription = gateway.onAuthStateChange(callback);
  assert.equal(typeof subscription.unsubscribe, "function");
});

test("rejects sign-up and sign-in errors rather than hiding them", async () => {
  const { supabase } = createSupabase({
    auth: {
      signInWithPassword: async () => ({ error: new Error("bad credentials") }),
      signUp: async () => ({ data: null, error: new Error("signup blocked") })
    }
  });
  const gateway = createCultureOpsAuthGateway(supabase);
  await assert.rejects(gateway.signIn({ email: "a@b.c", password: "x" }), /bad credentials/);
  await assert.rejects(gateway.signUp({ email: "a@b.c", password: "123456", emailRedirectTo: "https://example.test" }), /signup blocked/);
});
