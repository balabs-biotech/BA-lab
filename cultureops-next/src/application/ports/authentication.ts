import type { OrganizationBootstrapParseResult } from "../../domain/auth/organization";

export interface AuthUser {
  readonly id: string;
  readonly email: string | null;
}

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

export type AuthStateChange =
  | { readonly status: "signed_out" }
  | { readonly status: "signed_in"; readonly session: AuthSessionSnapshot };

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
