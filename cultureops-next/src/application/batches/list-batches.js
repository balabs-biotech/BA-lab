export function createListBatches(batchRepository) {
  if (typeof batchRepository?.list !== "function") {
    throw new TypeError("Un dépôt de lots est requis.");
  }

  return {
    async execute({ organizationId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!isCurrent()) return [];
      return batchRepository.list({ organizationId, isCurrent });
    }
  };
}
