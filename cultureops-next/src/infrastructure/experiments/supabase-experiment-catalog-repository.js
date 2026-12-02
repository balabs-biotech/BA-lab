import { mapExperimentCatalog } from "../../domain/experiments/experiment-catalog.js";

const PAGE_SIZE = 250;
const IN_CHUNK_SIZE = 100;

export class ExperimentCatalogRepositoryError extends Error {
  constructor(source, cause) {
    super(`Chargement du registre impossible depuis « ${source} » : ${cause?.message ?? "erreur inconnue"}`);
    this.name = "ExperimentCatalogRepositoryError";
    this.code = "EXPERIMENT_CATALOG_QUERY_FAILED";
    this.source = source;
    this.cause = cause;
  }
}

/** Read-only, organization-scoped Supabase adapter. */
export function createSupabaseExperimentCatalogRepository(supabase) {
  if (!supabase || typeof supabase.from !== "function") {
    throw new TypeError("Un client Supabase authentifié est requis.");
  }

  return {
    async list({ organizationId, isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!isCurrent()) return [];

      const [experiments, protocols, versions, units] = await Promise.all([
        readRows(supabase, "experiments", "id, project_id, code, name, design, created_at", organizationId, isCurrent),
        readRows(supabase, "protocols", "id, code, name, protocol_type, description, created_at", organizationId, isCurrent),
        readRows(supabase, "protocol_versions", "id, protocol_id, version, content, parameters, created_at", organizationId, isCurrent),
        readRows(supabase, "experimental_units", "id, experiment_id, unit_code, replicate_no, treatment_code, metadata, batch_id, created_at", organizationId, isCurrent)
      ]);
      if (!isCurrent()) return [];

      const batchIds = unique(units.map(unit => unit.batch_id));
      const unitIds = unique(units.map(unit => unit.id));
      const projectIds = unique(experiments.map(experiment => experiment.project_id));
      const [batches, cultures, projects] = await Promise.all([
        readByIds(supabase, "batches", "id, batch_code, protocol_version_id", organizationId, "id", batchIds, isCurrent),
        readByIds(supabase, "cultures", "id, code, experimental_unit_id, protocol_version_id", organizationId, "experimental_unit_id", unitIds, isCurrent),
        readByIds(supabase, "projects", "id, code, name", organizationId, "id", projectIds, isCurrent)
      ]);
      if (!isCurrent()) return [];

      const cultureIds = unique(cultures.map(culture => culture.id));
      const [events, directObservations, directMeasurements] = await Promise.all([
        readByIds(supabase, "events", "id, experimental_unit_id, event_type, occurred_at, payload, created_at", organizationId, "experimental_unit_id", unitIds, isCurrent),
        readByIds(supabase, "observations", "id, experimental_unit_id, event_id, variable_code, value_text, observed_at, quality_state, metadata", organizationId, "experimental_unit_id", unitIds, isCurrent),
        readByIds(supabase, "measurements", "id, experimental_unit_id, event_id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, method, instrument, quality_state, metadata", organizationId, "experimental_unit_id", unitIds, isCurrent)
      ]);
      if (!isCurrent()) return [];
      const eventIds = unique(events.map(event => event.id));
      const [cultureEvents, eventObservations, eventMeasurements] = await Promise.all([
        readByIds(supabase, "events", "id, experimental_unit_id, event_type, occurred_at, payload, created_at", organizationId, "culture_id", cultureIds, isCurrent),
        readByIds(supabase, "observations", "id, experimental_unit_id, event_id, variable_code, value_text, observed_at, quality_state, metadata", organizationId, "event_id", eventIds, isCurrent),
        readByIds(supabase, "measurements", "id, experimental_unit_id, event_id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, method, instrument, quality_state, metadata", organizationId, "event_id", eventIds, isCurrent)
      ]);
      if (!isCurrent()) return [];
      const allEvents = mergeById(events, cultureEvents);
      const allEventIds = unique(allEvents.map(event => event.id));
      const [cultureObservations, cultureMeasurements] = await Promise.all([
        readByIds(supabase, "observations", "id, experimental_unit_id, event_id, variable_code, value_text, observed_at, quality_state, metadata", organizationId, "culture_id", cultureIds, isCurrent),
        readByIds(supabase, "measurements", "id, experimental_unit_id, event_id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, method, instrument, quality_state, metadata", organizationId, "culture_id", cultureIds, isCurrent)
      ]);
      if (!isCurrent()) return [];
      const [allEventObservations, allEventMeasurements] = await Promise.all([
        readByIds(supabase, "observations", "id, experimental_unit_id, event_id, variable_code, value_text, observed_at, quality_state, metadata", organizationId, "event_id", allEventIds, isCurrent),
        readByIds(supabase, "measurements", "id, experimental_unit_id, event_id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, method, instrument, quality_state, metadata", organizationId, "event_id", allEventIds, isCurrent)
      ]);
      if (!isCurrent()) return [];
      const allObservations = mergeById(directObservations, eventObservations, cultureObservations, allEventObservations);
      const allMeasurements = mergeById(directMeasurements, eventMeasurements, cultureMeasurements, allEventMeasurements);

      return mapExperimentCatalog({
        experiments, projects, protocols, protocolVersions: versions, units, batches, cultures,
        events: allEvents, observations: allObservations, measurements: allMeasurements
      });
    }
  };
}

async function readRows(supabase, table, columns, organizationId, isCurrent) {
  const rows = [];
  for (let offset = 0; ; offset += PAGE_SIZE) {
    if (!isCurrent()) return [];
    const { data, error } = await supabase.from(table).select(columns)
      .eq("organization_id", organizationId)
      .order("created_at", { ascending: false })
      .order("id", { ascending: false })
      .range(offset, offset + PAGE_SIZE - 1);
    if (error) throw new ExperimentCatalogRepositoryError(table, error);
    if (!isCurrent()) return [];
    const page = data ?? [];
    rows.push(...page);
    if (page.length < PAGE_SIZE) return rows;
  }
}

async function readByIds(supabase, table, columns, organizationId, key, ids, isCurrent) {
  const rows = [];
  for (let offset = 0; offset < ids.length; offset += IN_CHUNK_SIZE) {
    if (!isCurrent()) return [];
    const chunk = ids.slice(offset, offset + IN_CHUNK_SIZE);
    const { data, error } = await supabase.from(table).select(columns)
      .eq("organization_id", organizationId).in(key, chunk);
    if (error) throw new ExperimentCatalogRepositoryError(table, error);
    if (!isCurrent()) return [];
    rows.push(...(data ?? []));
  }
  return rows;
}

function unique(values) {
  return [...new Set(values.filter(Boolean))];
}


function mergeById(...groups) {
  return [...new Map(groups.flat().map(row => [row.id, row])).values()];
}
