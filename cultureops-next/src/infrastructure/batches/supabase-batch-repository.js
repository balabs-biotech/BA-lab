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

  const readRows = async (table, organizationId, filters = [], isCurrent = () => true) => {
    if (!isCurrent()) return null;
    let query = supabase.from(table).select("*").eq("organization_id", organizationId);
    for (const [method, column, value] of filters) query = query[method](column, value);
    const { data, error } = await query;
    if (error) throw new BatchRepositoryError(table, error);
    if (!isCurrent()) return null;
    return data ?? [];
  };

  const readReferenceRows = async (table, codes, isCurrent = () => true) => {
    if (!codes.length || !isCurrent()) return [];
    const { data, error } = await supabase.from(table).select("code, label").in("code", codes);
    if (error) throw new BatchRepositoryError(table, error);
    if (!isCurrent()) return null;
    return data ?? [];
  };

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
    },

    async getById({ organizationId, batchId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire pour lire un lot.");
      if (!batchId) throw new Error("L'identifiant du lot est obligatoire.");
      if (!isCurrent()) return null;

      const batchRows = await readRows("batches", organizationId, [["eq", "id", batchId]], isCurrent);
      if (!batchRows?.length) return null;
      const [stages, inputs, qcChecks, profiles, performanceObservations, events, experimentalUnits] = await Promise.all([
        readRows("batch_stages", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("batch_inputs", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("batch_qc_checks", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("batch_substrate_profiles", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("batch_performance_observations", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("events", organizationId, [["eq", "batch_id", batchId]], isCurrent),
        readRows("experimental_units", organizationId, [["eq", "batch_id", batchId]], isCurrent)
      ]);
      if (!isCurrent() || [stages, inputs, qcChecks, profiles, performanceObservations, events, experimentalUnits].some(value => value === null)) return null;

      const profileIds = profiles.map(profile => profile.id);
      const substrateComponents = profileIds.length
        ? await readRows("batch_substrate_components", organizationId, [["in", "substrate_profile_id", profileIds]], isCurrent)
        : [];
      if (!isCurrent() || substrateComponents === null) return null;

      const experimentalUnitIds = [...new Set(experimentalUnits.map(unit => unit.id).filter(Boolean))];
      const eventIds = [...new Set(events.map(event => event.id).filter(Boolean))];
      const [unitObservations, eventObservations, unitMeasurements, eventMeasurements] = await Promise.all([
        experimentalUnitIds.length ? readRows("observations", organizationId, [["in", "experimental_unit_id", experimentalUnitIds]], isCurrent) : [],
        eventIds.length ? readRows("observations", organizationId, [["in", "event_id", eventIds]], isCurrent) : [],
        experimentalUnitIds.length ? readRows("measurements", organizationId, [["in", "experimental_unit_id", experimentalUnitIds]], isCurrent) : [],
        eventIds.length ? readRows("measurements", organizationId, [["in", "event_id", eventIds]], isCurrent) : []
      ]);
      if (!isCurrent() || [unitObservations, eventObservations, unitMeasurements, eventMeasurements].some(value => value === null)) return null;
      const observations = uniqueRows([...unitObservations, ...eventObservations]);
      const measurements = uniqueRows([...unitMeasurements, ...eventMeasurements]);

      const batch = batchRows[0];
      const cultureIds = [...new Set([batch.culture_id].filter(Boolean))];
      const materialIds = [...new Set([batch.material_id, ...inputs.map(input => input.input_material_id)].filter(Boolean))];
      const linkedBatchIds = [...new Set(inputs.map(input => input.input_batch_id).filter(Boolean))];
      const sampleIds = [...new Set([
        ...events.map(event => event.sample_id),
        ...observations.map(observation => observation.sample_id),
        ...measurements.map(measurement => measurement.sample_id)
      ].filter(Boolean))];
      const variableCodes = [...new Set([
        ...observations.map(row => row.variable_code),
        ...measurements.map(row => row.variable_code)
      ].filter(Boolean))];
      const unitCodes = [...new Set(measurements.flatMap(row => [row.raw_unit_code, row.normalized_unit_code]).filter(Boolean))];
      const [linkedCultures, linkedMaterials, linkedBatches, samples, variables, units] = await Promise.all([
        cultureIds.length ? readRows("cultures", organizationId, [["in", "id", cultureIds]], isCurrent) : [],
        materialIds.length ? readRows("materials", organizationId, [["in", "id", materialIds]], isCurrent) : [],
        linkedBatchIds.length ? readRows("batches", organizationId, [["in", "id", linkedBatchIds]], isCurrent) : [],
        sampleIds.length ? readRows("samples", organizationId, [["in", "id", sampleIds]], isCurrent) : [],
        readReferenceRows("variables", variableCodes, isCurrent),
        readReferenceRows("units", unitCodes, isCurrent)
      ]);
      if (!isCurrent() || [linkedCultures, linkedMaterials, linkedBatches, samples, variables, units].some(value => value === null)) return null;

      return {
        batch,
        linkedCultures,
        linkedMaterials,
        linkedBatches,
        stages,
        inputs,
        qcChecks,
        substrateProfile: profiles[0] ?? null,
        substrateComponents,
        performanceObservations,
        events,
        experimentalUnits,
        observations,
        measurements,
        samples,
        variables,
        units
      };
    }
  };
}


function uniqueRows(rows) {
  return [...new Map(rows.filter(row => row?.id).map(row => [row.id, row])).values()];
}
