import type { AuthenticationPort, OrganizationBootstrapPort } from "../../application/ports/authentication.ts";
import type { PublicSupabaseEnvironment, PublicSupabaseConfig } from "../../core/supabase-config.ts";
import { readPublicSupabaseConfig } from "../../core/supabase-config.ts";
import { AuthSessionController } from "../../application/auth/auth-session-controller.ts";
import { createCultureOpsSupabaseClient } from "../../infrastructure/supabase/client.ts";
import { SupabaseAuthenticationAdapter } from "../../infrastructure/supabase/authentication-adapter.ts";
import { SupabaseCultureRepository } from "../../infrastructure/supabase/culture-repository.ts";
import { CultureCatalogController } from "../../application/cultures/culture-catalog-controller.ts";
import { CultureDetailController } from "../../application/cultures/culture-detail-controller.ts";
import { SupabaseCultureDetailRepository } from "../../infrastructure/supabase/culture-detail-repository.ts";

export interface CultureOpsReadyRuntime {
  readonly status: "ready";
  readonly authentication: AuthenticationPort;
  readonly organizationBootstrap: OrganizationBootstrapPort;
  readonly sessionController: AuthSessionController;
  readonly cultureCatalog: CultureCatalogController;
  readonly cultureDetail: CultureDetailController;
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
  const cultureRepository = new SupabaseCultureRepository(client);
  const cultureDetailRepository = new SupabaseCultureDetailRepository(client);

  return {
    status: "ready",
    authentication: adapter,
    organizationBootstrap: adapter,
    sessionController: new AuthSessionController(adapter, adapter),
    cultureCatalog: new CultureCatalogController(cultureRepository),
    cultureDetail: new CultureDetailController(cultureDetailRepository),
  };
}
