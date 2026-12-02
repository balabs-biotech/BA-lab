import type { AuthUser } from "../../domain/auth/user.ts";
import type { OrganizationBootstrapParseResult } from "../../domain/auth/organization.ts";

export interface AuthSessionSnapshot {
  readonly user: AuthUser;
  readonly expiresAt: number | null;
}

export interface AuthCredentials {
  readonly email: string;
  readonly password: string;
}

export interface AuthFailure {
  readonly code: string;
  readonly message: string;
}

export type AuthCommandResult =
  | {
      readonly ok: true;
      readonly user: AuthUser | null;
      readonly hasActiveSession: boolean;
    }
  | {
      readonly ok: false;
      readonly error: AuthFailure;
    };

export type AuthEvent =
  | "INITIAL_SESSION"
  | "SIGNED_IN"
  | "SIGNED_OUT"
  | "TOKEN_REFRESHED"
  | "USER_UPDATED"
  | "PASSWORD_RECOVERY"
  | "MFA_CHALLENGE_VERIFIED";

export type AuthStateChange =
  | { readonly event: AuthEvent; readonly status: "signed_out" }
  | {
      readonly event: AuthEvent;
      readonly status: "signed_in";
      readonly session: AuthSessionSnapshot;
    };

export interface AuthenticationPort {
  /**
   * Returns the locally persisted session snapshot. This is UI state,
   * not proof of authorization for a database operation.
   */
  getSession(): Promise<AuthSessionSnapshot | null>;

  /**
   * Performs a network-verified identity lookup (Supabase auth.getUser()).
   * Call before establishing any trusted user context.
   */
  getVerifiedUser(): Promise<AuthUser | null>;

  signInWithPassword(credentials: AuthCredentials): Promise<AuthCommandResult>;

  signUp(credentials: AuthCredentials): Promise<AuthCommandResult>;

  signOut(): Promise<void>;

  onAuthStateChange(listener: (state: AuthStateChange) => void): () => void;
}

export interface OrganizationBootstrapPort {
  /**
   * Calls the existing authenticated claim-ba-labs Edge Function and
   * validates its response. It does not provide a general invite/member API.
   */
  claimDefaultOrganization(): Promise<OrganizationBootstrapParseResult>;
}
