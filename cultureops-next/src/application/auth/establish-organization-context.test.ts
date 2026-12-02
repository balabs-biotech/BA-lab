import assert from "node:assert/strict";
import test from "node:test";
import type {
  AuthenticationPort,
  OrganizationBootstrapPort,
} from "../ports/authentication.ts";
import type { AuthUser } from "../../domain/auth/user.ts";
import { establishOrganizationContext } from "./establish-organization-context.ts";

const user: AuthUser = {
  id: "d4a06ca0-2e13-42f2-a0b9-fd353b1b8d8a",
  email: "operator@example.test",
};

const membership = {
  kind: "already_member" as const,
  role: "member" as const,
  organization: {
    id: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
    code: "BA-LABS" as const,
    name: "BA Labs",
  },
};

function createAuthPort(
  verify: () => Promise<AuthUser | null>,
): AuthenticationPort {
  return {
    getSession: async () => null,
    getVerifiedUser: verify,
    signInWithPassword: async () => ({ ok: false, error: { code: "not_implemented", message: "Not implemented" } }),
    signUp: async () => ({ ok: false, error: { code: "not_implemented", message: "Not implemented" } }),
    signOut: async () => undefined,
    onAuthStateChange: () => () => undefined,
  };
}

function createOrganizationPort(
  claim: OrganizationBootstrapPort["claimDefaultOrganization"],
): OrganizationBootstrapPort {
  return { claimDefaultOrganization: claim };
}

test("does not claim an organization when identity is not verified", async () => {
  let claimCalls = 0;
  const result = await establishOrganizationContext(
    createAuthPort(async () => null),
    createOrganizationPort(async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    }),
  );

  assert.deepEqual(result, { ok: false, reason: "authentication_required" });
  assert.equal(claimCalls, 0);
});

test("returns a verified user and membership only after both boundaries succeed", async () => {
  let claimCalls = 0;
  const result = await establishOrganizationContext(
    createAuthPort(async () => user),
    createOrganizationPort(async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    }),
  );

  assert.deepEqual(result, { ok: true, user, membership });
  assert.equal(claimCalls, 1);
});

test("does not create an organization context when the bootstrap function rejects", async () => {
  const result = await establishOrganizationContext(
    createAuthPort(async () => user),
    createOrganizationPort(async () => ({
      ok: false,
      error: "bootstrap_rejected",
    })),
  );

  assert.deepEqual(result, {
    ok: false,
    reason: "organization_bootstrap_rejected",
    error: "bootstrap_rejected",
  });
});

test("fails closed when identity verification is unavailable", async () => {
  let claimCalls = 0;
  const result = await establishOrganizationContext(
    createAuthPort(async () => { throw new Error("network details must not be exposed"); }),
    createOrganizationPort(async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    }),
  );

  assert.deepEqual(result, { ok: false, reason: "identity_verification_unavailable" });
  assert.equal(claimCalls, 0);
});

test("fails closed when the organization bootstrap call is unavailable", async () => {
  const result = await establishOrganizationContext(
    createAuthPort(async () => user),
    createOrganizationPort(async () => { throw new Error("edge details must not be exposed"); }),
  );

  assert.deepEqual(result, { ok: false, reason: "organization_bootstrap_unavailable" });
});


test("does not start an organization claim after the auth operation is superseded", async () => {
  let claimCalls = 0;
  const result = await establishOrganizationContext(
    createAuthPort(async () => user),
    createOrganizationPort(async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    }),
    () => false,
  );

  assert.deepEqual(result, { ok: false, reason: "operation_superseded" });
  assert.equal(claimCalls, 0);
});
