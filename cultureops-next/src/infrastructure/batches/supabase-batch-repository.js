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
}\n
    async getById({ organizationId, batchId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire pour lire un lot.");
      if (!batchId) throw new Error("L'identifiant du lot est obligatoire.");
      if (!isCurrent()) return null;

      const readOne = async (table, columns, filters = []) => {
        let query = supabase.from(table).select(columns).eq("organization_id", organizationId);
        for (const [method, column, value] of filters) query = query[method](column, value);
        const { data, error } = await query;
        if (error) throw new BatchRepositoryError(table, error);
        if (!isCurrent()) return null;
        return data ?? [];
      };

      const batchRows = await readOne("batches", "*", [["eq", "id", batchId]]);
      if (!batchRows?.length) return null;
      const batch = batchRows[0];
      const [stages, inputs, qcChecks, profiles, performanceObservations] = await Promise.all([
        readOne("batch_stages", "*", [["eq", "batch_id", batchId]]),
        readOne("batch_inputs", "*", [["eq", "batch_id", batchId]]),
        readOne("batch_qc_checks", "*", [["eq", "batch_id", batchId]]),
        readOne("batch_substrate_profiles", "*", [["eq", "batch_id", batchId]]),
        readOne("batch_performance_observations", "*", [["eq", "batch_id", batchId]])
      ]);
      if (!isCurrent() || [stages, inputs, qcChecks, profiles, performanceObservations].some(value => value === null)) return null;

      const profileIds = profiles.map(profile => profile.id);
      let substrateComponents = [];
      if (profileIds.length) {
        substrateComponents = await readOne("batch_substrate_components", "*", [["in", "substrate_profile_id", profileIds]]);
        if (!substrateComponents || !isCurrent()) return null;
      }

      return {
        batch, stages, inputs, qcChecks,
        substrateProfile: profiles[0] ?? null,
        substrateComponents,
        performanceObservations
      };
    }

