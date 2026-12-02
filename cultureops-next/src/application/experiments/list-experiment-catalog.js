/** Organization-scoped experiment and protocol registry use case. */
export function createListExperimentCatalog(repository) {
  if (typeof repository?.list !== "function") {
    throw new TypeError("Un dépôt d'expériences et de protocoles est requis.");
  }
  return {
    async execute({ organizationId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!isCurrent()) return [];
      return repository.list({ organizationId, isCurrent });
    }
  };
}
