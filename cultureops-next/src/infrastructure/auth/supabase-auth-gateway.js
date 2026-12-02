/**
 * Thin adapter over the existing Supabase Auth and claim-ba-labs function.
 * Organization membership is never inferred from a client-supplied ID.
 */
export function createCultureOpsAuthGateway(supabase) {
  if (!supabase?.auth || !supabase?.functions) {
    throw new TypeError("Le client Supabase Auth et Functions est requis.");
  }

  return {
    async getSession() {
      const { data, error } = await supabase.auth.getSession();
      if (!error) return data?.session ?? null;

      const message = String(error.message ?? error);
      if (/invalid refresh token|refresh token not found/i.test(message)) {
        const { error: cleanupError } = await supabase.auth.signOut({ scope: "local" });
        if (cleanupError) {
          throw new Error("La session locale est invalide et son nettoyage a échoué. Reconnectez-vous après rechargement.");
        }
        throw new Error("La session enregistrée sur cet appareil n’est plus valide. Reconnectez-vous.");
      }
      throw error;
    },

    onAuthStateChange(callback) {
      const result = supabase.auth.onAuthStateChange(callback);
      return result?.data?.subscription ?? result?.subscription ?? null;
    },

    async claimOrganization() {
      const { data, error } = await supabase.functions.invoke("claim-ba-labs", { body: {} });
      if (error) throw new Error(error.message || "Le rattachement à BA-LABS a échoué.");
      if (!data) throw new Error("Le service de rattachement n'a retourné aucune donnée.");
      if (!data.ok) throw new Error(data.error || "Le compte n'a pas pu être rattaché à BA-LABS.");
      if (!data.organization?.id) throw new Error("Le service de rattachement n'a pas retourné d'identifiant d'organisation.");
      return {
        id: data.organization.id,
        code: data.organization.code ?? null,
        role: data.role ?? null
      };
    },

    async signIn({ email, password }) {
      const { error } = await supabase.auth.signInWithPassword({ email, password });
      if (error) throw error;
    },

    async signUp({ email, password, emailRedirectTo }) {
      const { data, error } = await supabase.auth.signUp({
        email,
        password,
        options: { emailRedirectTo }
      });
      if (error) throw error;
      return data;
    },

    async signOut() {
      const { error } = await supabase.auth.signOut();
      if (error) throw error;
    }
  };
}
