export interface PublicSupabaseEnvironment {
  VITE_SUPABASE_URL?: string;
  VITE_SUPABASE_PUBLISHABLE_KEY?: string;
  /** @deprecated Use VITE_SUPABASE_PUBLISHABLE_KEY instead. */
  VITE_SUPABASE_ANON_KEY?: string;
}

export type PublicSupabaseConfig =
  | { status: "missing" }
  | { status: "incomplete"; missing: Array<"url" | "key"> }
  | { status: "invalid"; reason: "invalid_url" | "insecure_remote_url" | "url_path_not_allowed" | "privileged_key_not_allowed" | "invalid_public_key" }
  | { status: "ready"; url: string; publishableKey: string };

function isLocalHostname(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return host === "localhost" || host === "127.0.0.1" || host === "[::1]";
}

type BrowserKeyClassification = "public" | "privileged" | "invalid";

function classifyBrowserKey(key: string): BrowserKeyClassification {
  if (key === "service_role" || key.startsWith("sb_secret_")) return "privileged";
  if (key.startsWith("sb_publishable_") && key.length > "sb_publishable_".length) return "public";

  const parts = key.split(".");
  if (parts.length !== 3 || !parts[1]) return "invalid";

  try {
    const base64 = parts[1].replace(/-/g, "+").replace(/_/g, "/");
    const padded = base64.padEnd(Math.ceil(base64.length / 4) * 4, "=");
    const payload = JSON.parse(atob(padded)) as { role?: unknown };
    if (payload.role === "service_role") return "privileged";
    if (payload.role === "anon") return "public";
    return "invalid";
  } catch {
    return "invalid";
  }
}

/**
 * Read only browser-safe Supabase credentials.
 * Service-role and secret keys must never be shipped to a browser bundle.
 */
export function readPublicSupabaseConfig(
  environment: PublicSupabaseEnvironment,
): PublicSupabaseConfig {
  const rawUrl = environment.VITE_SUPABASE_URL?.trim() ?? "";
  const publishableKey =
    environment.VITE_SUPABASE_PUBLISHABLE_KEY?.trim() ??
    environment.VITE_SUPABASE_ANON_KEY?.trim() ??
    "";

  if (!rawUrl && !publishableKey) return { status: "missing" };

  const missing: Array<"url" | "key"> = [];
  if (!rawUrl) missing.push("url");
  if (!publishableKey) missing.push("key");
  if (missing.length) return { status: "incomplete", missing };

  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return { status: "invalid", reason: "invalid_url" };
  }

  if (parsed.protocol !== "https:" && !(parsed.protocol === "http:" && isLocalHostname(parsed.hostname))) {
    return { status: "invalid", reason: "insecure_remote_url" };
  }

  if (parsed.username || parsed.password || parsed.pathname !== "/" || parsed.search || parsed.hash) {
    return { status: "invalid", reason: "url_path_not_allowed" };
  }

  const keyClassification = classifyBrowserKey(publishableKey);
  if (keyClassification === "privileged") {
    return { status: "invalid", reason: "privileged_key_not_allowed" };
  }
  if (keyClassification !== "public") {
    return { status: "invalid", reason: "invalid_public_key" };
  }

  return { status: "ready", url: parsed.origin, publishableKey };
}
