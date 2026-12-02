const SUPPORTED_DOMAINS = new Set(["mycology", "laboratory"]);

/**
 * Application use case: coordinates the catalogue read without depending
 * on Supabase, browser APIs or presentation details.
 */
export function createListCultures(cultureRepository) {
  if (typeof cultureRepository?.list !== "function") {
    throw new TypeError("Un dépôt de cultures est requis.");
  }

  return {
    async execute({ organizationId, domain = "mycology", isCurrent = () => true } = {}) {
      if (!organizationId) {
        throw new Error("Le contexte d'organisation est obligatoire.");
      }
      if (!SUPPORTED_DOMAINS.has(domain)) {
        throw new Error(`Espace biologique non pris en charge : ${domain}`);
      }
      if (!isCurrent()) return [];
      return cultureRepository.list({ organizationId, domain, isCurrent });
    }
  };
}
