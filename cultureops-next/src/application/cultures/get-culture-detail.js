/**
 * Loads a culture detail through the repository boundary.
 */
export function createGetCultureDetail(cultureRepository) {
  if (typeof cultureRepository?.getById !== "function") {
    throw new TypeError("Un dépôt de cultures avec lecture détaillée est requis.");
  }

  return {
    async execute({ organizationId, cultureId, domain = "mycology", isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!cultureId) throw new Error("L'identifiant de culture est obligatoire.");
      if (!isCurrent()) return null;
      return cultureRepository.getById({ organizationId, cultureId, domain, isCurrent });
    }
  };
}
