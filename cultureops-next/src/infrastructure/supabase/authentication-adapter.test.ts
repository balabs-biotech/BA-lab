import assert from "node:assert/strict";
import test from "node:test";
import type { SupabaseClient } from "@supabase/supabase-js";
import { SupabaseAuthenticationAdapter } from "./authentication-adapter.ts";

type MockClient = {
  auth: {
    getSession: () => Promise<unknown>;
    getUser: () => Promise<unknown>;
    signInWithPassword: (credentials: unknown) => Promise<unknown>;
    signUp: (credentials: unknown) => Promise<unknown>;
    signOut: () => Promise<unknown>;
    onAuthStateChange: (listener: (event: string, session: unknown) => void) => unknown;
  };
  functions: {
    invoke: (name: string, options: unknown) => Promise<unknown>;
  };
};

function createAdapter(mock: MockClient): SupabaseAuthenticationAdapter {
  return new SupabaseAuthenticationAdapter(mock as unknown as SupabaseClient);
}

function baseMock(overrides: Partial<MockClient> = {}): MockClient {
  return {
    auth: {
      getSession: async () => ({ data: { session: null }, error: null }),
      getUser: async () => ({ data: { user: null }, error: null }),
      signInWithPassword: async () => ({ data: { user: null, session: null }, error: null }),
      signUp: async () => ({ data: { user: null, session: null }, error: null }),
      signOut: async () => ({ error: null }),
      onAuthStateChange: () => ({ data: { subscription: { unsubscribe: () => undefined } } }),
    },
    functions: {
      invoke: async () => ({ data: null, error: null }),
    },
    ...overrides,
  };
}

test("maps a locally persisted session without treating it as verified identity", async () => {
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      getSession: async () => ({
        data: {
          session: {
            expires_at: 1_800_000_000,
            user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" },
          },
        },
        error: null,
      }),
    },
  }));

  assert.deepEqual(await adapter.getSession(), {
    user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" },
    expiresAt: 1_800_000_000,
  });
});

test("uses getUser for the network-verified identity lookup", async () => {
  let calls = 0;
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      getUser: async () => {
        calls += 1;
        return {
          data: { user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: null } },
          error: null,
        };
      },
    },
  }));

  assert.deepEqual(await adapter.getVerifiedUser(), {
    id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a",
    email: null,
  });
  assert.equal(calls, 1);
});

test("returns a safe authentication error instead of the provider's raw message", async () => {
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      signInWithPassword: async () => ({
        data: { user: null, session: null },
        error: { code: "invalid_credentials", message: "provider response with internal details" },
      }),
    },
  }));

  assert.deepEqual(
    await adapter.signInWithPassword({ email: "operator@example.test", password: "not-a-real-password" }),
    {
      ok: false,
      error: {
        code: "invalid_credentials",
        message: "Adresse e-mail ou mot de passe incorrect.",
      },
    },
  );
});

test("represents signup with email confirmation and no active session", async () => {
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      signUp: async () => ({
        data: { user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" }, session: null },
        error: null,
      }),
    },
  }));

  assert.deepEqual(
    await adapter.signUp({ email: "operator@example.test", password: "test-only-password" }),
    {
      ok: true,
      user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" },
      hasActiveSession: false,
    },
  );
});

test("throws a stable logout error without leaking provider details", async () => {
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      signOut: async () => ({ error: { message: "provider internal details" } }),
    },
  }));

  await assert.rejects(adapter.signOut(), { message: "sign_out_failed" });
});

test("forwards auth-state changes and returns an unsubscribe function", () => {
  let listener: ((event: string, session: unknown) => void) | null = null;
  let unsubscribed = false;
  const adapter = createAdapter(baseMock({
    auth: {
      ...baseMock().auth,
      onAuthStateChange: (callback) => {
        listener = callback;
        return { data: { subscription: { unsubscribe: () => { unsubscribed = true; } } } };
      },
    },
  }));
  const states: unknown[] = [];
  const unsubscribe = adapter.onAuthStateChange((state) => states.push(state));

  assert.equal(typeof listener, "function");
  listener!("SIGNED_IN", {
    expires_at: 1_800_000_000,
    user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" },
  });
  listener!("SIGNED_OUT", null);
  unsubscribe();

  assert.deepEqual(states, [
    {
      event: "SIGNED_IN",
      status: "signed_in",
      session: {
        user: { id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a", email: "operator@example.test" },
        expiresAt: 1_800_000_000,
      },
    },
    { event: "SIGNED_OUT", status: "signed_out" },
  ]);
  assert.equal(unsubscribed, true);
});

test("invokes only the existing organization claim Edge Function and validates its response", async () => {
  let invokedName = "";
  let invokedBody: unknown;
  const adapter = createAdapter({
    ...baseMock(),
    functions: {
      invoke: async (name, options) => {
        invokedName = name;
        invokedBody = (options as { body?: unknown }).body;
        return {
          data: {
            ok: true,
            already_member: true,
            role: "member",
            organization: {
              id: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
              code: "BA-LABS",
              name: "BA Labs",
            },
          },
          error: null,
        };
      },
    },
  });

  const result = await adapter.claimDefaultOrganization();
  assert.equal(invokedName, "claim-ba-labs");
  assert.deepEqual(invokedBody, {});
  assert.deepEqual(result, {
    ok: true,
    value: {
      kind: "already_member",
      role: "member",
      organization: {
        id: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
        code: "BA-LABS",
        name: "BA Labs",
      },
    },
  });
});

test("does not expose raw Edge Function errors", async () => {
  const adapter = createAdapter({
    ...baseMock(),
    functions: {
      invoke: async () => ({ data: null, error: { message: "internal gateway details" } }),
    },
  });

  await assert.rejects(adapter.claimDefaultOrganization(), {
    message: "organization_bootstrap_unavailable",
  });
});

test("returns an invalid contract result instead of trusting malformed Edge data", async () => {
  const adapter = createAdapter({
    ...baseMock(),
    functions: {
      invoke: async () => ({
        data: { ok: true, created: true, role: "owner", organization: { id: "bad", code: "BA-LABS", name: "BA Labs" } },
        error: null,
      }),
    },
  });

  assert.deepEqual(await adapter.claimDefaultOrganization(), {
    ok: false,
    error: "invalid_organization",
  });
});
