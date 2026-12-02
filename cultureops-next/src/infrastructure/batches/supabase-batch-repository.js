import { mapBatchCatalogRows } from "../../domain/batches/batch-catalog.js";

const PAGE_SIZE = 250;
const IN_CHUNK_SIZE = 100;

export class BatchRepositoryError extends Error {
  constructor(source, cause) {
    super(`Chargement de la production impossible depuis « ${source} » : ${cause?.message ?? "erreur inconnue"}`);
    this.name = "BatchRepositoryError";
    this.code = "BATCH_QUERY_FAILED";
    this.source = source;
    this.cause = cause;
  }
}

export function createSupabaseBatchRepository(supabase) {
  if (!supabase || typeof supabase.from !== "function") {
    throw new TypeError("Un client Supabase authentifié est requis.");
  }

  return {
    async list({ organizationId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire pour lire les lots.");
      if (!isCurrent()) return [];

      const batches = [];
      for (let offset = 0; ; offset += PAGE_SIZE) {
        if (!isCurrent()) return [];
        const { data, error } = await supabase.from("batches")
          .select("id, batch_code, name, batch_type, status, current_stage, planned_at, started_at, completed_at, quantity_planned, quantity_actual, quantity_unit_code, created_at")
          .eq("organization_id", organizationId)
          .order("created_at", { ascending: false })
          .order("id", { ascending: false })
          .range(offset, offset + PAGE_SIZE - 1);
        if (error) throw new BatchRepositoryError("batches", error);
        if (!isCurrent()) return [];
        const page = data ?? [];
        batches.push(...page);
        if (page.length < PAGE_SIZE) break;
      }

      if (!batches.length) return [];
      const stages = [];
      const ids = batches.map(batch => batch.id);
      for (let index = 0; index < ids.length; index += IN_CHUNK_SIZE) {
        if (!isCurrent()) return [];
        const chunk = ids.slice(index, index + IN_CHUNK_SIZE);
        const { data, error } = await supabase.from("batch_stages")
          .select("batch_id, status")
          .eq("organization_id", organizationId)
          .in("batch_id", chunk);
        if (error) throw new BatchRepositoryError("batch_stages", error);
        if (!isCurrent()) return [];
        stages.push(...(data ?? []));
      }

      return mapBatchCatalogRows(batches, stages);
    }
  };
}
