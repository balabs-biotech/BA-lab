import type { AuthenticationPort, OrganizationBootstrapPort } from "../../application/ports/authentication";
import type { PublicSupabaseEnvironment, PublicSupabaseConfig } from "../../core/supabase-config";
import { readPublicSupabaseConfig } from "../../core/supabase-config";
import { AuthSessionController } from "../../application/auth/auth-session-controller";
import { createCultureOpsSupabaseClient } from "../../infrastructure/supabase/client";
import { SupabaseAuthenticationAdapter } from "../../infrastructure/supabase/authentication-adapter";

export interface CultureOpsReadyRuntime {
  readonly status: "ready";
  readonly authentication: AuthenticationPort;
  readonly organizationBootstrap: OrganizationBootstrapPort;
  readonly sessionController: AuthSessionController;
}

export interface CultureOpsConfigurationRuntime {
  readonly status: "configuration_required";
  readonly configuration: Exclude<PublicSupabaseConfig, { status: "ready" }>;
}

export type CultureOpsRuntime =
  | CultureOpsReadyRuntime
  | CultureOpsConfigurationRuntime;

/**
 * Builds the single shared browser runtime.
 *
 * An invalid or missing configuration never creates a client. There is no
 * fallback to production credentials or privileged keys in source code.
 */
export function createCultureOpsRuntime(
  environment: PublicSupabaseEnvironment,
): CultureOpsRuntime {
  const configuration = readPublicSupabaseConfig(environment);

  if (configuration.status !== "ready") {
    return {
      status: "configuration_required",
      configuration,
    };
  }

  const client = createCultureOpsSupabaseClient(configuration);
  const adapter = new SupabaseAuthenticationAdapter(client);

  return {
    status: "ready",
    authentication: adapter,
    organizationBootstrap: adapter,
    sessionController: new AuthSessionController(adapter, adapter),
  };
}
