const INITIAL_STATE = Object.freeze({
  status: "initializing",
  email: "",
  organizationId: "",
  message: "Vérification de la session…",
});

export function createGreenTechAuth(client, onChange = () => {}) {
  let state = { ...INITIAL_STATE };
  let subscription = null;
  let revision = 0;

  function publish(next) {
    state = { ...next };
    onChange({ ...state });
  }

  function errorState(message) {
    publish({
      status: "error",
      email: "",
      organizationId: "",
      message,
    });
  }

  async function resolveIdentity() {
    const currentRevision = ++revision;
    try {
    publish({
      status: "checking",
      email: "",
      organizationId: "",
      message: "Validation de l’identité et de l’organisation…",
    });

    const sessionResult = await client.auth.getSession();
    if (currentRevision !== revision) return;
    if (sessionResult.error) {
      errorState("Impossible de lire la session. Reconnectez-vous.");
      return;
    }
    if (!sessionResult.data?.session) {
      publish({
        status: "signed_out",
        email: "",
        organizationId: "",
        message: "Connectez-vous pour accéder à votre espace GreenTech.",
      });
      return;
    }

    const userResult = await client.auth.getUser();
    if (currentRevision !== revision) return;
    if (userResult.error || !userResult.data?.user?.id) {
      errorState("Session invalide ou expirée. Veuillez vous reconnecter.");
      return;
    }

    const membershipResult = await client
      .from("organization_members")
      .select("organization_id")
      .limit(2);
    if (currentRevision !== revision) return;
    if (membershipResult.error || !Array.isArray(membershipResult.data)) {
      errorState("Impossible de vérifier votre appartenance à l’organisation.");
      return;
    }
    if (membershipResult.data.length === 0) {
      errorState("Ce compte ne possède aucune appartenance à une organisation CultureOps.");
      return;
    }
    if (membershipResult.data.length !== 1) {
      errorState("Ce compte appartient à plusieurs organisations. La sélection explicite n’est pas encore disponible.");
      return;
    }

    const organizationId = membershipResult.data[0]?.organization_id;
    if (typeof organizationId !== "string" || !organizationId.trim()) {
      errorState("La réponse d’appartenance à l’organisation est invalide.");
      return;
    }

    publish({
      status: "authenticated",
      email: userResult.data.user.email || "",
      organizationId,
      message: "Session vérifiée. Accès GreenTech autorisé.",
    });
    } catch {
      if (currentRevision === revision) {
        errorState("Le service d’identité est momentanément indisponible. Réessayez.");
      }
    }
  }

  async function initialize() {
    const authSubscription = client.auth.onAuthStateChange(() => {
      void resolveIdentity();
    });
    subscription = authSubscription?.data?.subscription || null;
    await resolveIdentity();
    return { ...state };
  }

  async function signIn(email, password) {
    publish({
      status: "signing_in",
      email: "",
      organizationId: "",
      message: "Connexion en cours…",
    });
    try {
      const result = await client.auth.signInWithPassword({
        email: email.trim(),
        password,
      });
      if (result.error) {
        errorState("Connexion refusée. Vérifiez vos identifiants ou réessayez plus tard.");
        return { ...state };
      }
      await resolveIdentity();
    } catch {
      errorState("Le service de connexion est momentanément indisponible.");
    }
    return { ...state };
  }

  async function signOut() {
    revision += 1;
    publish({
      status: "signing_out",
      email: "",
      organizationId: "",
      message: "Fermeture de la session…",
    });
    try {
      const result = await client.auth.signOut();
      if (result.error) {
        errorState("La déconnexion n’a pas pu être confirmée. Réessayez.");
        return { ...state };
      }
      publish({
        status: "signed_out",
        email: "",
        organizationId: "",
        message: "Session fermée.",
      });
    } catch {
      errorState("La déconnexion n’a pas pu être confirmée. Réessayez.");
    }
    return { ...state };
  }

  async function dispose() {
    revision += 1;
    subscription?.unsubscribe?.();
    subscription = null;
  }

  return {
    initialize,
    signIn,
    signOut,
    dispose,
    getState: () => ({ ...state }),
  };
}
