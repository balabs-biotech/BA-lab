export const SUPABASE_URL = "https://axcouwiodqsauwnsiotn.supabase.co";
export const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992";

/**
 * Uses the official Supabase browser bundle loaded by index.html.
 * The publishable key is intentionally public; authorization is enforced by RLS.
 */
export function createSupabaseClient(sdk = globalThis.supabase) {
  if (typeof sdk?.createClient !== "function") {
    throw new Error("La bibliothèque Supabase n'est pas disponible.");
  }
  return sdk.createClient(SUPABASE_URL, SUPABASE_PUBLISHABLE_KEY, {
    auth: {
      persistSession: true,
      autoRefreshToken: true,
      detectSessionInUrl: true
    }
  });
}
