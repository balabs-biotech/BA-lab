import assert from "node:assert/strict";
import test from "node:test";
import { parseOrganizationBootstrapResult } from "./organization.ts";

const organization = {
  id: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
  code: "BA-LABS",
  name: "BA Labs",
};

test("accepts a newly created owner membership", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      created: true,
      role: "owner",
      organization,
    }),
    {
      ok: true,
      value: {
        kind: "created",
        role: "owner",
        organization,
      },
    },
  );
});

test("accepts an existing organization member", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      already_member: true,
      role: "member",
      organization,
    }),
    {
      ok: true,
      value: {
        kind: "already_member",
        role: "member",
        organization,
      },
    },
  );
});

test("rejects an Edge Function business denial without exposing its body", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: false,
      error: "restricted bootstrap",
    }),
    { ok: false, error: "bootstrap_rejected" },
  );
});

test("rejects missing and unknown membership roles", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({ ok: true, created: true, organization }),
    { ok: false, error: "invalid_membership_role" },
  );
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      created: true,
      role: "superuser",
      organization,
    }),
    { ok: false, error: "invalid_membership_role" },
  );
});

test("rejects a different organization and malformed organization identifiers", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      created: true,
      role: "owner",
      organization: { ...organization, code: "OTHER" },
    }),
    { ok: false, error: "invalid_organization" },
  );
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      created: true,
      role: "owner",
      organization: { ...organization, id: "not-a-uuid" },
    }),
    { ok: false, error: "invalid_organization" },
  );
});

test("rejects conflicting bootstrap state flags", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      created: true,
      already_member: true,
      role: "owner",
      organization,
    }),
    { ok: false, error: "ambiguous_bootstrap_state" },
  );
});

test("rejects payloads with no successful bootstrap state", () => {
  assert.deepEqual(
    parseOrganizationBootstrapResult({
      ok: true,
      role: "owner",
      organization,
    }),
    { ok: false, error: "ambiguous_bootstrap_state" },
  );
});
