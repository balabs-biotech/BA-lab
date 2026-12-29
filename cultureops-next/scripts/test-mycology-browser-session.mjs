import test from "node:test";
import assert from "node:assert/strict";
import { createMycologyBrowserSession } from "../apps/web/mycology/session.mjs";

const USER_ID = "11111111-1111-4111-8111-111111111111";
const ORG_ID = "22222222-2222-4222-8222-222222222222";
const PROJECT_URL = "https://example.supabase.co";
const PUBLISHABLE_KEY = "sb_publishable_test_key";

function response(status, body = {}) {
  return {
    status,
    ok: status >= 200 && status < 300,
    async text() { return JSON.stringify(body); },
  };
}

function fakeFetch(responses) {
  const calls = [];
  const queue = [...responses];
  const fetchImpl = async (url, options) => {
    calls.push({ url: String(url), options });
    const next = queue.shift();
    if (!next) throw new Error("Unexpected network request");
    return response(next.status, next.body);
  };
  return { fetchImpl, calls, remaining: () => queue.length };
}

test("requires HTTPS project URL and a publishable key", () => {
  assert.throws(
    () => createMycologyBrowserSession({
      projectUrl: "http://example.supabase.co",
      publishableKey: PUBLISHABLE_KEY,
      fetchImpl: async () => response(200),
    }),
    /HTTPS/,
  );
  assert.throws(
    () => createMycologyBrowserSession({
      projectUrl: PROJECT_URL,
      publishableKey: "",
      fetchImpl: async () => response(200),
    }),
    /publishable key/,
  );
});

test("sign-in validates Auth and one RLS membership without persistent browser storage", async () => {
  const fake = fakeFetch([
    { status: 200, body: { access_token: "access-secret", refresh_token: "refresh-secret", user: { id: USER_ID, email: "lab@example.test" } } },
    { status: 200, body: [{ organization_id: ORG_ID }] },
  ]);
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl: fake.fetchImpl,
  });

  const state = await session.signIn(" lab@example.test ", "password");
  assert.equal(state.status, "authenticated");
  assert.equal(state.email, "lab@example.test");
  assert.equal(state.organizationId, ORG_ID);
  assert.equal("accessToken" in state, false);
  assert.equal("refreshToken" in state, false);
  assert.equal(fake.remaining(), 0);
  assert.equal(fake.calls[0].url, `${PROJECT_URL}/auth/v1/token?grant_type=password`);
  assert.equal(fake.calls[0].options.credentials, "omit");
  assert.equal(fake.calls[0].options.cache, "no-store");
  assert.equal(fake.calls[1].options.credentials, "omit");
  assert.equal(fake.calls[1].options.headers.Authorization, "Bearer access-secret");
  assert.equal(fake.calls.some(({ options }) => options.credentials !== "omit"), false);
  assert.equal(typeof globalThis.localStorage, "undefined");
  assert.equal(typeof globalThis.document, "undefined");
});

test("fails closed when Auth returns no organization membership", async () => {
  const fake = fakeFetch([
    { status: 200, body: { access_token: "access-secret", refresh_token: "refresh-secret", user: { id: USER_ID } } },
    { status: 200, body: [] },
  ]);
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl: fake.fetchImpl,
  });

  const state = await session.signIn("lab@example.test", "password");
  assert.equal(state.status, "signed_out");
  assert.equal(state.organizationId, "");
  assert.equal(session.hasSession(), false);
});

test("fails closed when a user has ambiguous organization memberships", async () => {
  const fake = fakeFetch([
    { status: 200, body: { access_token: "access-secret", refresh_token: "refresh-secret", user: { id: USER_ID } } },
    { status: 200, body: [{ organization_id: ORG_ID }, { organization_id: "33333333-3333-4333-8333-333333333333" }] },
  ]);
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl: fake.fetchImpl,
  });

  const state = await session.signIn("lab@example.test", "password");
  assert.equal(state.status, "signed_out");
  assert.equal(session.hasSession(), false);
});

test("sign-out clears the in-memory session even when remote logout fails", async () => {
  const fake = fakeFetch([
    { status: 200, body: { access_token: "access-secret", refresh_token: "refresh-secret", user: { id: USER_ID } } },
    { status: 200, body: [{ organization_id: ORG_ID }] },
    { status: 503, body: {} },
  ]);
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl: fake.fetchImpl,
  });
  await session.signIn("lab@example.test", "password");
  const state = await session.signOut();
  assert.equal(state.status, "signed_out");
  assert.equal(session.hasSession(), false);
});

test("dispose drops the in-memory session without writing browser storage", async () => {
  const fake = fakeFetch([
    { status: 200, body: { access_token: "access-secret", refresh_token: "refresh-secret", user: { id: USER_ID } } },
    { status: 200, body: [{ organization_id: ORG_ID }] },
  ]);
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl: fake.fetchImpl,
  });
  await session.signIn("lab@example.test", "password");
  session.dispose();
  assert.equal(session.hasSession(), false);
  assert.equal(session.getState().status, "signed_out");
});

test("a late membership response cannot resurrect a session after sign-out", async () => {
  let resolveMembership;
  const membershipPending = new Promise((resolve) => { resolveMembership = resolve; });
  let call = 0;
  const fetchImpl = async () => {
    call += 1;
    if (call === 1) return response(200, {
      access_token: "access-secret",
      user: { id: USER_ID, email: "lab@example.test" },
    });
    if (call === 2) return membershipPending;
    return response(204);
  };
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl,
  });

  const signInPending = session.signIn("lab@example.test", "password");
  await Promise.resolve();
  await session.signOut();
  resolveMembership(response(200, [{ organization_id: ORG_ID }]));
  const signInResult = await signInPending;

  assert.equal(signInResult.status, "signed_out");
  assert.equal(session.hasSession(), false);
  assert.equal(session.getState().status, "signed_out");
});

test("local sign-out does not wait for remote token revocation", async () => {
  let call = 0;
  const fetchImpl = async () => {
    call += 1;
    if (call === 1) return response(200, {
      access_token: "access-secret",
      user: { id: USER_ID, email: "lab@example.test" },
    });
    if (call === 2) return response(200, [{ organization_id: ORG_ID }]);
    return new Promise(() => {});
  };
  const session = createMycologyBrowserSession({
    projectUrl: PROJECT_URL,
    publishableKey: PUBLISHABLE_KEY,
    fetchImpl,
  });
  await session.signIn("lab@example.test", "password");

  const state = await Promise.race([
    session.signOut(),
    new Promise((_, reject) => setTimeout(() => reject(new Error("local sign-out waited for remote revocation")), 100)),
  ]);
  assert.equal(state.status, "signed_out");
  assert.equal(session.hasSession(), false);
});
