const EMPTY_STATE = Object.freeze({
  status: "signed_out",
  email: "",
  organizationId: "",
  message: "Connectez-vous pour accéder à votre espace Myco.",
});

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

export function createMycologyBrowserSession({ projectUrl, publishableKey, fetchImpl = globalThis.fetch }) {
  const normalizedUrl = typeof projectUrl === "string" ? projectUrl.trim().replace(/\/$/, "") : "";
  if (!/^https:\/\/[a-z0-9.-]+(?::\d+)?$/i.test(normalizedUrl)) {
    throw new TypeError("Mycology Supabase project URL must use HTTPS.");
  }
  if (typeof publishableKey !== "string" || !publishableKey.trim()) {
    throw new TypeError("Mycology Supabase publishable key is required.");
  }
  if (typeof fetchImpl !== "function") {
    throw new TypeError("A Fetch implementation is required.");
  }

  // Credentials deliberately live only in this closure. No cookies, localStorage,
  // sessionStorage, IndexedDB, URL parameters, or cross-origin persistence.
  let credentials = null;
  let state = { ...EMPTY_STATE };
  let generation = 0;

  function publish(next) {
    state = { ...next };
    return { ...state };
  }

  function clearSession(message = EMPTY_STATE.message) {
    credentials = null;
    return publish({ ...EMPTY_STATE, message });
  }

  async function request(path, { method = "GET", token, body } = {}) {
    const headers = {
      apikey: publishableKey,
      Accept: "application/json",
    };
    if (token) headers.Authorization = `Bearer ${token}`;
    if (body !== undefined) headers["Content-Type"] = "application/json";

    const response = await fetchImpl(`${normalizedUrl}${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: "omit",
      cache: "no-store",
      redirect: "error",
      referrerPolicy: "no-referrer",
    });
    const raw = await response.text();
    let data = {};
    if (raw) {
      try {
        data = JSON.parse(raw);
      } catch {
        throw new Error("Réponse du service d’identité invalide.");
      }
    }
    return { status: response.status, ok: response.ok, data };
  }

  async function signIn(email, password) {
    const attempt = ++generation;
    clearSession("Connexion en cours…");
    if (typeof email !== "string" || !email.trim() || typeof password !== "string" || !password) {
      return clearSession("Renseignez votre adresse e-mail et votre mot de passe.");
    }

    try {
      const auth = await request("/auth/v1/token?grant_type=password", {
        method: "POST",
        body: { email: email.trim(), password },
      });
      if (attempt !== generation) return { ...state };
      const accessToken = auth.data?.access_token;
      const userId = auth.data?.user?.id;
      if (!auth.ok || typeof accessToken !== "string" || !accessToken ||
          !UUID_PATTERN.test(userId || "")) {
        return clearSession("Connexion refusée. Vérifiez vos identifiants ou réessayez plus tard.");
      }

      // Do not retain the refresh token until its rotation and revocation lifecycle is implemented.
      credentials = { accessToken, userId };
      const membership = await request(
        `/rest/v1/organization_members?select=organization_id&user_id=eq.${encodeURIComponent(userId)}&order=created_at.asc&limit=2`,
        { token: accessToken },
      );
      if (attempt !== generation) return { ...state };
      const rows = membership.data;
      if (!membership.ok || !Array.isArray(rows) || rows.length !== 1 ||
          !UUID_PATTERN.test(rows[0]?.organization_id || "")) {
        return clearSession(
          membership.ok && Array.isArray(rows) && rows.length > 1
            ? "Ce compte appartient à plusieurs organisations. La sélection explicite n’est pas encore disponible."
            : "Ce compte ne possède pas d’organisation autorisée ou celle-ci ne peut pas être vérifiée.",
        );
      }

      return publish({
        status: "authenticated",
        email: typeof auth.data.user.email === "string" ? auth.data.user.email : "",
        organizationId: rows[0].organization_id,
        message: "Identité et organisation vérifiées. Les opérations partagées restent contrôlées côté serveur.",
      });
    } catch {
      if (attempt !== generation) return { ...state };
      return clearSession("Le service d’identité est indisponible. Réessayez lorsque la connexion revient.");
    }
  }

  function signOut() {
    generation += 1;
    const current = credentials;
    credentials = null;
    const result = clearSession("Session locale fermée.");
    if (current?.accessToken) {
      // Local sign-out is immediate; remote revocation is best-effort and must not
      // keep the UI in an authenticated-looking state on a slow/offline network.
      void request("/auth/v1/logout", { method: "POST", token: current.accessToken }).catch(() => {});
    }
    return result;
  }

  function dispose() {
    generation += 1;
    clearSession("Session fermée à la fermeture de cet espace.");
  }

  return Object.freeze({
    signIn,
    signOut,
    dispose,
    getState: () => ({ ...state }),
    hasSession: () => Boolean(credentials?.accessToken),
  });
}
