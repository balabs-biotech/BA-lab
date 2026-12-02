import type { SupabaseClient } from "@supabase/supabase-js";
import type {
  AuthCommandResult,
  AuthCredentials,
  AuthFailure,
  AuthSessionSnapshot,
  AuthStateChange,
  AuthUser,
  AuthenticationPort,
  OrganizationBootstrapPort,
} from "../../application/ports/authentication";
import { parseOrganizationBootstrapResult } from "../../domain/auth/organization";

type SupabaseAuthError = NonNullable<
  Awaited<ReturnType<SupabaseClient["auth"]["signInWithPassword"]>>["error"]
>;

function toAuthUser(user: { id: string; email?: string | null } | null): AuthUser | null {
  if (!user) return null;
  return { id: user.id, email: user.email ?? null };
}

function toSessionSnapshot(
  session: Awaited<ReturnType<SupabaseClient["auth"]["getSession"]>>["data"]["session"],
): AuthSessionSnapshot | null {
  if (!session) return null;
  const user = toAuthUser(session.user);
  if (!user) return null;
  return { user, expiresAt: session.expires_at ?? null };
}

function toSafeAuthFailure(error: SupabaseAuthError): AuthFailure {
  const code = "code" in error && typeof error.code === "string"
    ? error.code
    : "auth_error";

  const message = code === "invalid_credentials"
    ? "Adresse e-mail ou mot de passe incorrect."
    : code === "email_not_confirmed"
      ? "Confirmez votre adresse e-mail avant de vous connecter."
      : "L'opération d'authentification n'a pas abouti.";

  return { code, message };
}

/**
 * Infrastructure adapter around the existing Supabase Auth and claim-ba-labs
 * Edge Function. It never uses a service-role or secret key in the browser.
 */
export class SupabaseAuthenticationAdapter
  implements AuthenticationPort, OrganizationBootstrapPort {
  constructor(private readonly client: SupabaseClient) {}

  async getSession(): Promise<AuthSessionSnapshot | null> {
    const { data, error } = await this.client.auth.getSession();
    if (error) throw new Error("session_lookup_failed");
    return toSessionSnapshot(data.session);
  }

  async getVerifiedUser(): Promise<AuthUser | null> {
    const { data, error } = await this.client.auth.getUser();
    if (error) throw new Error("identity_verification_failed");
    return toAuthUser(data.user);
  }

  async signInWithPassword(credentials: AuthCredentials): Promise<AuthCommandResult> {
    const { data, error } = await this.client.auth.signInWithPassword(credentials);
    if (error) return { ok: false, error: toSafeAuthFailure(error) };

    return {
      ok: true,
      user: toAuthUser(data.user),
      hasActiveSession: data.session !== null,
    };
  }

  async signUp(credentials: AuthCredentials): Promise<AuthCommandResult> {
    const { data, error } = await this.client.auth.signUp(credentials);
    if (error) return { ok: false, error: toSafeAuthFailure(error) };

    return {
      ok: true,
      user: toAuthUser(data.user),
      hasActiveSession: data.session !== null,
    };
  }

  async signOut(): Promise<void> {
    const { error } = await this.client.auth.signOut();
    if (error) throw new Error("sign_out_failed");
  }

  onAuthStateChange(listener: (state: AuthStateChange) => void): () => void {
    const { data } = this.client.auth.onAuthStateChange((_event, session) => {
      const snapshot = toSessionSnapshot(session);
      listener(snapshot
        ? { status: "signed_in", session: snapshot }
        : { status: "signed_out" });
    });

    return () => data.subscription.unsubscribe();
  }

  async claimDefaultOrganization() {
    const { data, error } = await this.client.functions.invoke("claim-ba-labs", {
      body: {},
    });
    if (error) throw new Error("organization_bootstrap_unavailable");
    return parseOrganizationBootstrapResult(data);
  }
}
