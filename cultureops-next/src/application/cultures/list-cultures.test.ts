import assert from "node:assert/strict";
import test from "node:test";
import type { OrganizationMembershipContext } from "../../domain/auth/organization.ts";
import type { CultureRepositoryPort } from "../ports/culture-repository.ts";
import { listCultures } from "./list-cultures.ts";

const membership: OrganizationMembershipContext = {
  kind: "already_member",
  role: "member",
  organization: {
    id: "8a85c45a-791f-48e1-b8f1-9b885a51cb17",
    code: "BA-LABS",
    name: "BA Labs",
  },
};

const row = {
  id: "bb4d7d42-55e7-4d9e-ae31-12b07b3f5f80",
  code: "MYC-024",
  cultureType: "liquid_culture",
  materialId: "a81dcb2e-8d20-4a11-9003-00a2a7f45a9d",
  parentCultureId: null,
  startedAt: "2026-11-20T09:30:00.000Z",
  createdAt: "2026-11-20T09:30:00.000Z",
};

function repository(
  response: Awaited<ReturnType<CultureRepositoryPort["listForOrganization"]>>,
  onQuery?: (query: Parameters<CultureRepositoryPort["listForOrganization"]>[0]) => void,
): CultureRepositoryPort {
  return {
    async listForOrganization(query) {
      onQuery?.(query);
      return response;
    },
  };
}

test("rejects a malformed organization context before repository access", async () => {
  let calls = 0;
  const invalidMembership = {
    ...membership,
    organization: { ...membership.organization, id: "not-a-uuid" },
  } as OrganizationMembershipContext;

  const result = await listCultures(
    { membership: invalidMembership, page: 1, pageSize: 20 },
    repository({ ok: true, rows: [] }, () => { calls += 1; }),
  );

  assert.deepEqual(result, { ok: false, error: "invalid_organization_context" });
  assert.equal(calls, 0);
});

test("rejects invalid page numbers and page sizes", async () => {
  const repo = repository({ ok: true, rows: [] });

  assert.deepEqual(
    await listCultures({ membership, page: 0, pageSize: 20 }, repo),
    { ok: false, error: "invalid_pagination" },
  );
  assert.deepEqual(
    await listCultures({ membership, page: 1, pageSize: 101 }, repo),
    { ok: false, error: "invalid_pagination" },
  );
  assert.deepEqual(
    await listCultures({ membership, page: 1.5, pageSize: 20 }, repo),
    { ok: false, error: "invalid_pagination" },
  );
});

test("uses the validated organization and bounded pagination", async () => {
  let captured: Parameters<CultureRepositoryPort["listForOrganization"]>[0] | undefined;
  const result = await listCultures(
    { membership, page: 3, pageSize: 20 },
    repository({ ok: true, rows: [row] }, (query) => { captured = query; }),
  );

  assert.deepEqual(captured, {
    organizationId: membership.organization.id,
    offset: 40,
    limit: 21,
  });
  assert.deepEqual(result, {
    ok: true,
    page: {
      page: 3,
      pageSize: 20,
      hasNextPage: false,
      items: [row],
    },
  });
});

test("detects a next page without returning the lookahead row", async () => {
  const rows = Array.from({ length: 3 }, (_, index) => ({
    ...row,
    id: `bb4d7d42-55e7-4d9e-ae31-12b07b3f5f8${index}`,
    code: `MYC-02${index}`,
  }));

  const result = await listCultures(
    { membership, page: 1, pageSize: 2 },
    repository({ ok: true, rows }),
  );

  assert.equal(result.ok, true);
  if (result.ok) {
    assert.equal(result.page.hasNextPage, true);
    assert.deepEqual(result.page.items, rows.slice(0, 2));
  }
});

test("does not leak database error details through the use case", async () => {
  const result = await listCultures(
    { membership, page: 1, pageSize: 20 },
    repository({ ok: false, error: "read_failed" }),
  );

  assert.deepEqual(result, { ok: false, error: "read_failed" });
});
