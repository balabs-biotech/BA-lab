import assert from "node:assert/strict";
import test from "node:test";
import type {
  AuthStateChange,
  AuthenticationPort,
  OrganizationBootstrapPort,
} from "../ports/authentication.ts";
import type { AuthUser } from "../../domain/auth/user.ts";
import { AuthSessionController } from "./auth-session-controller.ts";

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function harness(options: {
  verify?: () => Promise<AuthUser | null>;
  claim?: () => ReturnType<OrganizationBootstrapPort["claimDefaultOrganization"]>;
} = {}) {
  let authListener: ((change: AuthStateChange) => void) | null = null;
  let unsubscribeCount = 0;
  const auth: AuthenticationPort = {
    getSession: async () => null,
    getVerifiedUser: options.verify ?? (async () => user),
    signInWithPassword: async () => ({ ok: true, user, hasActiveSession: true }),
    signUp: async () => ({ ok: true, user, hasActiveSession: false }),
    signOut: async () => undefined,
    onAuthStateChange: (listener) => {
      authListener = listener;
      return () => { unsubscribeCount += 1; };
    },
  };
  const organization: OrganizationBootstrapPort = {
    claimDefaultOrganization: options.claim ?? (async () => ({ ok: true, value: membership })),
  };
  const controller = new AuthSessionController(auth, organization);
  const states: ReturnType<AuthSessionController["getState"]>[] = [];
  controller.subscribe((state) => states.push(state));

  return {
    controller,
    states,
    emit(change: AuthStateChange) {
      assert.equal(typeof authListener, "function", "controller must subscribe to Supabase auth changes");
      authListener!(change);
    },
    get unsubscribeCount() { return unsubscribeCount; },
  };
}

function signedIn(event: "INITIAL_SESSION" | "SIGNED_IN" = "SIGNED_IN"): AuthStateChange {
  return {
    event,
    status: "signed_in",
    session: {
      user,
      expiresAt: 1_800_000_000,
    },
  };
}

function signedOut(): AuthStateChange {
  return { event: "SIGNED_OUT", status: "signed_out" };
}

async function flush() {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

test("establishes a ready organization context from the initial authenticated session", async () => {
  const h = harness();
  h.controller.start();
  h.emit(signedIn("INITIAL_SESSION"));
  await flush();

  assert.deepEqual(h.controller.getState(), {
    status: "ready",
    user,
    membership,
  });
});

test("fails closed when the initial session is absent", () => {
  const h = harness();
  h.controller.start();
  h.emit(signedOut());

  assert.deepEqual(h.controller.getState(), { status: "signed_out" });
});

test("a sign-out invalidates a pending organization bootstrap", async () => {
  const claim = deferred<Awaited<ReturnType<OrganizationBootstrapPort["claimDefaultOrganization"]>>>();
  const h = harness({ claim: () => claim.promise });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  assert.equal(h.controller.getState().status, "establishing_context");

  h.emit(signedOut());
  claim.resolve({ ok: true, value: membership });
  await flush();

  assert.deepEqual(h.controller.getState(), { status: "signed_out" });
});

test("a later sign-in from another user supersedes a slower previous session", async () => {
  const otherUser: AuthUser = {
    id: "c7a2f192-4d58-4b10-ae9c-25f2d0a98914",
    email: "another@example.test",
  };
  const firstClaim = deferred<Awaited<ReturnType<OrganizationBootstrapPort["claimDefaultOrganization"]>>>();
  let claimCount = 0;
  let verificationCalls = 0;
  const h = harness({
    verify: async () => {
      verificationCalls += 1;
      return verificationCalls === 1 ? user : otherUser;
    },
    claim: () => {
      claimCount += 1;
      return claimCount === 1
        ? firstClaim.promise
        : Promise.resolve({ ok: true, value: membership });
    },
  });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  h.emit({
    event: "SIGNED_IN",
    status: "signed_in",
    session: { user: otherUser, expiresAt: 1_800_000_000 },
  });
  await flush();

  assert.equal(verificationCalls, 2);
  assert.deepEqual(h.controller.getState(), {
    status: "ready",
    user: otherUser,
    membership,
  });

  firstClaim.resolve({ ok: false, error: "bootstrap_rejected" });
  await flush();

  assert.deepEqual(h.controller.getState(), {
    status: "ready",
    user: otherUser,
    membership,
  });
});

test("token refresh does not re-run the organization bootstrap for an established session", async () => {
  let claimCount = 0;
  const h = harness({
    claim: async () => {
      claimCount += 1;
      return { ok: true, value: membership };
    },
  });
  h.controller.start();
  h.emit(signedIn("INITIAL_SESSION"));
  await flush();
  h.emit({ ...signedIn(), event: "TOKEN_REFRESHED" });
  await flush();

  assert.equal(claimCount, 1);
  assert.equal(h.controller.getState().status, "ready");
});

test("surfaces a stable error when organization bootstrap is rejected", async () => {
  const h = harness({
    claim: async () => ({ ok: false, error: "bootstrap_rejected" }),
  });
  h.controller.start();
  h.emit(signedIn());
  await flush();

  assert.deepEqual(h.controller.getState(), {
    status: "error",
    code: "organization_bootstrap_rejected",
    detail: "bootstrap_rejected",
  });
});

test("stopping the controller unsubscribes and invalidates outstanding work", async () => {
  const claim = deferred<Awaited<ReturnType<OrganizationBootstrapPort["claimDefaultOrganization"]>>>();
  const h = harness({ claim: () => claim.promise });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  h.controller.stop();

  claim.resolve({ ok: true, value: membership });
  await flush();

  assert.equal(h.unsubscribeCount, 1);
  assert.equal(h.controller.getState().status, "initializing");
});

test("repeated start calls do not add duplicate Supabase listeners", () => {
  const h = harness();
  h.controller.start();
  h.controller.start();
  h.controller.stop();

  assert.equal(h.unsubscribeCount, 1);
});


test("does not call organization bootstrap when sign-out occurs during identity verification", async () => {
  const verification = deferred<AuthUser | null>();
  let claimCalls = 0;
  const h = harness({
    verify: () => verification.promise,
    claim: async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    },
  });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  assert.equal(h.controller.getState().status, "establishing_context");
  h.emit(signedOut());
  verification.resolve(user);
  await flush();

  assert.equal(claimCalls, 0);
  assert.deepEqual(h.controller.getState(), { status: "signed_out" });
});


test("defers network verification until after the Supabase auth callback returns", async () => {
  let verificationCalls = 0;
  const h = harness({
    verify: async () => {
      verificationCalls += 1;
      return user;
    },
  });
  h.controller.start();
  h.emit(signedIn());

  assert.equal(verificationCalls, 0);
  assert.equal(h.controller.getState().status, "establishing_context");

  await flush();
  assert.equal(verificationCalls, 1);
  assert.equal(h.controller.getState().status, "ready");
});

test("a sign-out received before a deferred sign-in invalidates that sign-in", async () => {
  let verificationCalls = 0;
  const h = harness({
    verify: async () => {
      verificationCalls += 1;
      return user;
    },
  });
  h.controller.start();
  h.emit(signedIn());
  h.emit(signedOut());
  await flush();

  assert.equal(verificationCalls, 0);
  assert.deepEqual(h.controller.getState(), { status: "signed_out" });
});


test("does not repeat organization bootstrap for a duplicate signed-in event from the same user", async () => {
  let claimCalls = 0;
  const h = harness({
    claim: async () => {
      claimCalls += 1;
      return { ok: true, value: membership };
    },
  });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  h.emit(signedIn());
  await flush();

  assert.equal(claimCalls, 1);
  assert.equal(h.controller.getState().status, "ready");
});

test("does not ignore a sign-in event for a different user", async () => {
  const otherUser: AuthUser = {
    id: "c7a2f192-4d58-4b10-ae9c-25f2d0a98914",
    email: "another@example.test",
  };
  let verificationCalls = 0;
  const h = harness({
    verify: async () => {
      verificationCalls += 1;
      return verificationCalls === 1 ? user : otherUser;
    },
  });
  h.controller.start();
  h.emit(signedIn());
  await flush();
  h.emit({
    event: "SIGNED_IN",
    status: "signed_in",
    session: { user: otherUser, expiresAt: 1_800_000_000 },
  });
  await flush();

  assert.equal(verificationCalls, 2);
  assert.equal(h.controller.getState().status, "ready");
  assert.equal(h.controller.getState().status === "ready" ? h.controller.getState().user.id : "", otherUser.id);
});
