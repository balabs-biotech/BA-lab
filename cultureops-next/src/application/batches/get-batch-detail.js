import { mapBatchDetail } from "../../domain/batches/batch-detail.js";

export function createGetBatchDetail(batchRepository) {
  if (typeof batchRepository?.getById !== "function") throw new TypeError("Un dépôt de lots est requis.");
  return {
    async execute({organizationId,batchId,isCurrent=()=>true}={}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!batchId) throw new Error("L'identifiant du lot est obligatoire.");
      if (!isCurrent()) return null;
      const detail=await batchRepository.getById({organizationId,batchId,isCurrent});
      if (!isCurrent() || !detail) return null;
      return mapBatchDetail(detail);
    }
  };
}
