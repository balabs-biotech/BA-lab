import { createClient, type SupabaseClient } from "@supabase/supabase-js";
import type { PublicSupabaseConfig } from "../../core/supabase-config.ts";
import type { Database } from "./database.types.ts";

type ReadySupabaseConfig = Extract<PublicSupabaseConfig, { status: "ready" }>;

/**
 * The single browser client for CultureOps Next.
 * The factory accepts only a validated publishable/legacy-anon key.
 */
export function createCultureOpsSupabaseClient(
  config: ReadySupabaseConfig,
): SupabaseClient<Database> {
  return createClient<Database>(config.url, config.publishableKey, {
    auth: {
      persistSession: true,
      autoRefreshToken: true,
      detectSessionInUrl: true,
      flowType: "pkce",
    },
  });
}
