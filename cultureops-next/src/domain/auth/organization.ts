export const ORGANIZATION_ROLES = [
  "owner",
  "admin",
  "member",
  "viewer",
] as const;

export type OrganizationRole = (typeof ORGANIZATION_ROLES)[number];

export interface OrganizationSummary {
  readonly id: string;
  readonly code: "BA-LABS";
  readonly name: string;
}

export interface OrganizationMembershipContext {
  readonly kind: "created" | "already_member";
  readonly role: OrganizationRole;
  readonly organization: OrganizationSummary;
}

export type OrganizationBootstrapError =
  | "invalid_payload"
  | "bootstrap_rejected"
  | "invalid_membership_role"
  | "invalid_organization"
  | "ambiguous_bootstrap_state";

export type OrganizationBootstrapParseResult =
  | { readonly ok: true; readonly value: OrganizationMembershipContext }
  | { readonly ok: false; readonly error: OrganizationBootstrapError };

type UnknownRecord = Record<string, unknown>;

function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isOrganizationRole(value: unknown): value is OrganizationRole {
  return typeof value === "string" &&
    (ORGANIZATION_ROLES as readonly string[]).includes(value);
}

function isUuid(value: unknown): value is string {
  return typeof value === "string" &&
    /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(value);
}

/**
 * Validate only the response contract of the existing claim-ba-labs Edge Function.
 *
 * This does not authorize the user or make organization_id trustworthy.
 * Database RLS and server-side function checks remain the authorization boundary.
 */
export function parseOrganizationBootstrapResult(
  input: unknown,
): OrganizationBootstrapParseResult {
  if (!isRecord(input)) return { ok: false, error: "invalid_payload" };
  if (input.ok !== true) return { ok: false, error: "bootstrap_rejected" };

  if (!isOrganizationRole(input.role)) {
    return { ok: false, error: "invalid_membership_role" };
  }

  const created = input.created === true;
  const alreadyMember = input.already_member === true;
  if (created === alreadyMember) {
    return { ok: false, error: "ambiguous_bootstrap_state" };
  }

  if (
    (input.created !== undefined && typeof input.created !== "boolean") ||
    (input.already_member !== undefined && typeof input.already_member !== "boolean")
  ) {
    return { ok: false, error: "ambiguous_bootstrap_state" };
  }

  const organization = input.organization;
  if (
    !isRecord(organization) ||
    !isUuid(organization.id) ||
    organization.code !== "BA-LABS" ||
    typeof organization.name !== "string" ||
    !organization.name.trim()
  ) {
    return { ok: false, error: "invalid_organization" };
  }

  return {
    ok: true,
    value: {
      kind: created ? "created" : "already_member",
      role: input.role,
      organization: {
        id: organization.id,
        code: "BA-LABS",
        name: organization.name.trim(),
      },
    },
  };
}
