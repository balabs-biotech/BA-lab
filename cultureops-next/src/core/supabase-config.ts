export interface PublicSupabaseEnvironment {
  VITE_SUPABASE_URL?: string;
  VITE_SUPABASE_ANON_KEY?: string;
}

export type PublicSupabaseConfig =
  | { status: "missing" }
  | { status: "incomplete"; missing: Array<"url" | "key"> }
  | { status: "invalid"; reason: "invalid_url" | "insecure_remote_url" | "url_path_not_allowed" | "privileged_key_not_allowed" }
  | { status: "ready"; url: string; anonKey: string };

function isLocalHostname(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return host === "localhost" || host === "127.0.0.1" || host === "[::1]";
}

function isPrivilegedKey(key: string): boolean {
  if (key.startsWith("sb_secret_")) return true;

  const parts = key.split(".");
  if (parts.length !== 3) return key === "service_role";

  try {
    const payloadPart = parts[1];
    if (!payloadPart) return false;
    const base64 = payloadPart.replace(/-/g, "+").replace(/_/g, "/");
    const padded = base64.padEnd(Math.ceil(base64.length / 4) * 4, "=");
    const payload = JSON.parse(atob(padded)) as { role?: unknown };
    return payload.role === "service_role";
  } catch {
    return false;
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
  const anonKey = environment.VITE_SUPABASE_ANON_KEY?.trim() ?? "";

  if (!rawUrl && !anonKey) return { status: "missing" };

  const missing: Array<"url" | "key"> = [];
  if (!rawUrl) missing.push("url");
  if (!anonKey) missing.push("key");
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

  if (isPrivilegedKey(anonKey)) {
    return { status: "invalid", reason: "privileged_key_not_allowed" };
  }

  return { status: "ready", url: parsed.origin, anonKey };
}
