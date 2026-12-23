import assert from "node:assert/strict";
import { createGreenTechAuth } from "../apps/web/greentech/auth.mjs";

function fakeClient({ user = null, memberships = [], authError = null, membershipError = null } = {}) {
  const events = [];
  let signedOut = false;
  const client = {
    auth: {
      onAuthStateChange(callback) {
        client.auth.callback = callback;
        return { data: { subscription: { unsubscribe() {} } } };
      },
      async getSession() {
        return { data: { session: user ? { user } : null }, error: null };
      },
      async getUser() {
        return { data: { user: signedOut ? null : user }, error: authError };
      },
      async signInWithPassword() {
        return { data: { user }, error: authError };
      },
      async signOut() {
        signedOut = true;
        return { error: null };
      },
    },
    from(table) {
      assert.equal(table, "organization_members");
      return {
        select(column) {
          assert.equal(column, "organization_id");
          return {
            eq(column, value) {
              assert.equal(column, "user_id");
              assert.equal(value, user?.id);
              return this;
            },
            limit(value) {
              assert.equal(value, 2);
              return Promise.resolve({ data: memberships, error: membershipError });
            },
          };
        },
      };
    },
  };
  return { client, events };
}

{
  const { client } = fakeClient({
    user: { id: "user-1", email: "field@example.test" },
    memberships: [{ organization_id: "org-1" }],
  });
  const auth = createGreenTechAuth(client);
  await auth.initialize();
  assert.deepEqual(auth.getState(), {
    status: "authenticated",
    email: "field@example.test",
    organizationId: "org-1",
    message: "Session vérifiée. Accès GreenTech autorisé.",
  });
  await auth.dispose();
}

{
  const { client } = fakeClient({ user: { id: "user-1" }, memberships: [] });
  const auth = createGreenTechAuth(client);
  await auth.initialize();
  assert.equal(auth.getState().status, "error");
  assert.match(auth.getState().message, /aucune organisation/i);
  await auth.dispose();
}

{
  const { client } = fakeClient({
    user: { id: "user-1" },
    memberships: [{ organization_id: "org-1" }, { organization_id: "org-2" }],
  });
  const auth = createGreenTechAuth(client);
  await auth.initialize();
  assert.equal(auth.getState().status, "error");
  assert.match(auth.getState().message, /plusieurs organisations/i);
  await auth.dispose();
}

{
  const { client } = fakeClient({ user: null });
  const auth = createGreenTechAuth(client);
  await auth.initialize();
  assert.equal(auth.getState().status, "signed_out");
  await auth.signOut();
  assert.equal(auth.getState().status, "signed_out");
  await auth.dispose();
}

{
  const { client } = fakeClient({
    user: { id: "user-1" },
    memberships: [{ organization_id: "org-1" }],
    membershipError: new Error("RLS denied"),
  });
  const auth = createGreenTechAuth(client);
  await auth.initialize();
  assert.equal(auth.getState().status, "error");
  assert.match(auth.getState().message, /organisation/i);
  await auth.dispose();
}

console.log("GreenTech authentication boundary verified.");
