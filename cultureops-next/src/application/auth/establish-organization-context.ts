import type { AuthenticationPort, OrganizationBootstrapPort } from "../ports/authentication.ts";
import type { AuthUser } from "../../domain/auth/user.ts";
import type {
  OrganizationBootstrapError,
  OrganizationMembershipContext,
} from "../../domain/auth/organization.ts";

export type EstablishOrganizationContextResult =
  | {
      readonly ok: true;
      readonly user: AuthUser;
      readonly membership: OrganizationMembershipContext;
    }
  | { readonly ok: false; readonly reason: "authentication_required" }
  | { readonly ok: false; readonly reason: "operation_superseded" }
  | { readonly ok: false; readonly reason: "identity_verification_unavailable" }
  | { readonly ok: false; readonly reason: "organization_bootstrap_unavailable" }
  | {
      readonly ok: false;
      readonly reason: "organization_bootstrap_rejected";
      readonly error: OrganizationBootstrapError;
    };

/**
 * Establish the UI's active BA Labs context in two explicit trust steps:
 * network-verified Auth identity, then the existing authenticated Edge Function.
 *
 * A successful result is application context, not an authorization grant.
 * All data access must still be scoped and enforced by Supabase RLS/RPC.
 */
export async function establishOrganizationContext(
  authentication: AuthenticationPort,
  organizationBootstrap: OrganizationBootstrapPort,
  isCurrent: () => boolean = () => true,
): Promise<EstablishOrganizationContextResult> {
  let user: AuthUser | null;

  try {
    user = await authentication.getVerifiedUser();
  } catch {
    return { ok: false, reason: "identity_verification_unavailable" };
  }

  if (!isCurrent()) return { ok: false, reason: "operation_superseded" };
  if (!user) return { ok: false, reason: "authentication_required" };
  if (!isCurrent()) return { ok: false, reason: "operation_superseded" };

  let claim;
  try {
    claim = await organizationBootstrap.claimDefaultOrganization();
  } catch {
    return { ok: false, reason: "organization_bootstrap_unavailable" };
  }

  if (!isCurrent()) return { ok: false, reason: "operation_superseded" };

  if (!claim.ok) {
    return {
      ok: false,
      reason: "organization_bootstrap_rejected",
      error: claim.error,
    };
  }

  return {
    ok: true,
    user,
    membership: claim.value,
  };
}
