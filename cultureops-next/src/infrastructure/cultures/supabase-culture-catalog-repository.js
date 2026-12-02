import { mapCultureCatalogRows } from "../../domain/cultures/culture-catalog-mapper.js";
import { mapCultureDetail } from "../../domain/cultures/culture-detail.js";

const PAGE_SIZE = 250;
const IN_FILTER_CHUNK_SIZE = 100;
const SUPPORTED_DOMAINS = new Set(["mycology", "laboratory"]);

export class CultureCatalogRepositoryError extends Error {
  constructor(source, cause) {
    super(`Chargement du catalogue impossible depuis « ${source} » : ${cause?.message ?? "erreur inconnue"}`);
    this.name = "CultureCatalogRepositoryError";
    this.code = "CULTURE_CATALOG_QUERY_FAILED";
    this.source = source;
    this.cause = cause;
  }
}

/**
 * Supabase adapter. The authenticated client is injected by the application
 * composition root; this module never creates a client or stores credentials.
 */
export function createSupabaseCultureCatalogRepository(supabase) {
  if (!supabase || typeof supabase.from !== "function") {
    throw new TypeError("Un client Supabase authentifié est requis.");
  }

  return {
    async list({ organizationId, domain = "mycology", isCurrent = () => true } = {}) {
      if (!organizationId) {
        throw new Error("Le contexte d'organisation est obligatoire pour lire les cultures.");
      }
      if (!SUPPORTED_DOMAINS.has(domain)) {
        throw new Error(`Espace biologique non pris en charge : ${domain}`);
      }
      if (!isCurrent()) return [];

      const cultures = await loadCulturePages(supabase, organizationId, domain, isCurrent);
      if (!isCurrent()) return [];

      // Historical records without metadata.domain belong to mycology, matching
      // the established filtering rule in batch-tracker/tracker.js.
      const scopedCultures = cultures.filter(culture => {
        const recordDomain = culture.metadata?.domain;
        return recordDomain ? recordDomain === domain : domain === "mycology";
      });
      if (!scopedCultures.length) return [];

      const materialIds = unique(scopedCultures.map(culture => culture.material_id));
      const typeCodes = unique(scopedCultures.map(culture => culture.culture_type));

      const [materials, cultureTypes] = await Promise.all([
        loadByIds(supabase, "materials", "id", materialIds, organizationId, isCurrent),
        loadByIds(supabase, "culture_types", "code", typeCodes, null, isCurrent)
      ]);
      if (!isCurrent()) return [];

      return mapCultureCatalogRows(scopedCultures, materials, cultureTypes);
    },

    async getById({ organizationId, cultureId, domain = "mycology", isCurrent = () => true } = {}) {
      if (!organizationId) throw new Error("Le contexte d'organisation est obligatoire.");
      if (!cultureId) throw new Error("L'identifiant de culture est obligatoire.");
      if (!SUPPORTED_DOMAINS.has(domain)) throw new Error("Espace biologique non pris en charge : " + domain);
      if (!isCurrent()) return null;

      const culture = await loadOne(
        supabase, "cultures",
        "id, code, culture_type, material_id, parent_culture_id, started_at, created_at, metadata, experiment_id, experimental_unit_id, protocol_version_id",
        organizationId, "id", cultureId, domain
      );
      if (!isCurrent() || !culture) return null;

      const [material, cultureType, parent, children, events, observations, measurements, samples, experimentalUnits, experiment, protocolVersion] = await Promise.all([
        loadOne(supabase, "materials", "id, material_code, material_type, state, generation", organizationId, "id", culture.material_id),
        loadOne(supabase, "culture_types", "code, label", null, "code", culture.culture_type),
        culture.parent_culture_id
          ? loadOne(supabase, "cultures", "id, code, culture_type, started_at", organizationId, "id", culture.parent_culture_id, domain)
          : Promise.resolve(null),
        loadRows(supabase, "cultures", "id, code, culture_type, started_at", organizationId, "parent_culture_id", cultureId, "created_at", isCurrent, domain),
        loadRows(supabase, "events", "id, event_type, occurred_at, payload, sample_id, experimental_unit_id", organizationId, "culture_id", cultureId, "occurred_at", isCurrent),
        loadRows(supabase, "observations", "id, variable_code, value_text, observed_at, quality_state, metadata, sample_id, event_id, experimental_unit_id", organizationId, "culture_id", cultureId, "observed_at", isCurrent),
        loadRows(supabase, "measurements", "id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, quality_state, method, instrument, exclusion_reason, sample_id, event_id, experimental_unit_id", organizationId, "culture_id", cultureId, "measured_at", isCurrent),
        loadRows(supabase, "samples", "id, code, culture_id", organizationId, "culture_id", cultureId, "created_at", isCurrent),
        culture.experimental_unit_id
          ? loadRowsByIds(supabase, "experimental_units", "id, unit_code, experiment_id", organizationId, "id", [culture.experimental_unit_id], isCurrent)
          : culture.experiment_id
            ? loadRows(supabase, "experimental_units", "id, unit_code, experiment_id", organizationId, "experiment_id", culture.experiment_id, "created_at", isCurrent)
            : Promise.resolve([]),
        culture.experiment_id
          ? loadOne(supabase, "experiments", "id, code, name", organizationId, "id", culture.experiment_id)
          : Promise.resolve(null),
        culture.protocol_version_id
          ? loadOne(supabase, "protocol_versions", "id, protocol_id, version", organizationId, "id", culture.protocol_version_id)
          : Promise.resolve(null)
      ]);
      if (!isCurrent()) return null;
      const protocol = protocolVersion
        ? await loadOne(supabase, "protocols", "id, code, name", organizationId, "id", protocolVersion.protocol_id)
        : null;
      if (!isCurrent()) return null;

      const sampleIds = unique([
        ...samples.map(sample => sample.id),
        ...events.map(event => event.sample_id),
        ...observations.map(row => row.sample_id),
        ...measurements.map(row => row.sample_id)
      ]);
      const eventIds = unique(events.map(event => event.id));
      const experimentalUnitIds = unique([
        culture.experimental_unit_id,
        ...experimentalUnits.map(unit => unit.id),
        ...events.map(event => event.experimental_unit_id)
      ]);
      const [sampleObservations, eventObservations, unitObservations, sampleMeasurements, eventMeasurements, unitMeasurements] = await Promise.all([
        loadRowsByIds(supabase, "observations", "id, variable_code, value_text, observed_at, quality_state, metadata, sample_id, event_id, experimental_unit_id", organizationId, "sample_id", sampleIds, isCurrent),
        loadRowsByIds(supabase, "observations", "id, variable_code, value_text, observed_at, quality_state, metadata, sample_id, event_id, experimental_unit_id", organizationId, "event_id", eventIds, isCurrent),
        loadRowsByIds(supabase, "observations", "id, variable_code, value_text, observed_at, quality_state, metadata, sample_id, event_id, experimental_unit_id", organizationId, "experimental_unit_id", experimentalUnitIds, isCurrent),
        loadRowsByIds(supabase, "measurements", "id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, quality_state, method, instrument, exclusion_reason, sample_id, event_id, experimental_unit_id", organizationId, "sample_id", sampleIds, isCurrent),
        loadRowsByIds(supabase, "measurements", "id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, quality_state, method, instrument, exclusion_reason, sample_id, event_id, experimental_unit_id", organizationId, "event_id", eventIds, isCurrent),
        loadRowsByIds(supabase, "measurements", "id, variable_code, raw_value, raw_unit_code, normalized_value, normalized_unit_code, measured_at, quality_state, method, instrument, exclusion_reason, sample_id, event_id, experimental_unit_id", organizationId, "experimental_unit_id", experimentalUnitIds, isCurrent)
      ]);
      if (!isCurrent()) return null;
      const allObservations = uniqueRows([...observations, ...sampleObservations, ...eventObservations, ...unitObservations]);
      const allMeasurements = uniqueRows([...measurements, ...sampleMeasurements, ...eventMeasurements, ...unitMeasurements]);
      const variableCodes = unique([...allObservations, ...allMeasurements].map(row => row.variable_code));
      const unitCodes = unique(allMeasurements.flatMap(row => [row.raw_unit_code, row.normalized_unit_code]));
      const [variables, units, linkedSamples] = await Promise.all([
        loadReferenceRows(supabase, "variables", variableCodes, isCurrent),
        loadReferenceRows(supabase, "units", unitCodes, isCurrent),
        sampleIds.length
          ? loadRowsByIds(supabase, "samples", "id, code", organizationId, "id", sampleIds, isCurrent)
          : Promise.resolve([])
      ]);
      if (!isCurrent()) return null;

      return mapCultureDetail({
        culture, material, cultureType, parent, children, events,
        observations: allObservations, measurements: allMeasurements,
        samples: uniqueRows([...samples, ...linkedSamples]), variables, units,
        experiment, protocolVersion, protocol
      });
    }
  };
}

async function loadOne(supabase, table, columns, organizationId, key, value, domain = null) {
  let query = supabase.from(table).select(columns).eq(key, value);
  if (organizationId) query = query.eq("organization_id", organizationId);
  if (table === "cultures" && domain === "mycology") {
    query = query.or("metadata->>domain.eq.mycology,metadata->>domain.is.null");
  } else if (table === "cultures" && domain) {
    query = query.eq("metadata->>domain", domain);
  }
  const { data, error } = await query.maybeSingle();
  if (error) throw new CultureCatalogRepositoryError(table, error);
  return data ?? null;
}

async function loadRows(supabase, table, columns, organizationId, key, value, sortColumn, isCurrent = () => true, domain = null) {
  const rows = [];
  for (let offset = 0; ; offset += PAGE_SIZE) {
    if (!isCurrent()) return [];
    let query = supabase.from(table).select(columns).eq("organization_id", organizationId).eq(key, value);
    if (table === "cultures" && domain === "mycology") {
      query = query.or("metadata->>domain.eq.mycology,metadata->>domain.is.null");
    } else if (table === "cultures" && domain) {
      query = query.eq("metadata->>domain", domain);
    }
    const { data, error } = await query
      .order(sortColumn, { ascending: false })
      .order("id", { ascending: false })
      .range(offset, offset + PAGE_SIZE - 1);
    if (error) throw new CultureCatalogRepositoryError(table, error);
    if (!isCurrent()) return [];
    const page = data ?? [];
    rows.push(...page);
    if (page.length < PAGE_SIZE) return rows;
  }
}


async function loadRowsByIds(supabase, table, columns, organizationId, key, ids, isCurrent = () => true) {
  const rows = [];
  for (const chunk of chunkValues(ids, IN_FILTER_CHUNK_SIZE)) {
    if (!isCurrent()) return [];
    const { data, error } = await supabase.from(table).select(columns)
      .eq("organization_id", organizationId).in(key, chunk);
    if (error) throw new CultureCatalogRepositoryError(table, error);
    if (!isCurrent()) return [];
    rows.push(...(data ?? []));
  }
  return rows;
}

async function loadReferenceRows(supabase, table, codes, isCurrent = () => true) {
  if (!codes.length || !isCurrent()) return [];
  const { data, error } = await supabase.from(table).select("code, label").in("code", codes);
  if (error) throw new CultureCatalogRepositoryError(table, error);
  if (!isCurrent()) return [];
  return data ?? [];
}

function uniqueRows(rows) {
  return [...new Map(rows.filter(row => row?.id).map(row => [row.id, row])).values()];
}

async function loadCulturePages(supabase, organizationId, domain, isCurrent) {
  const rows = [];
  for (let offset = 0; ; offset += PAGE_SIZE) {
    let query = supabase
      .from("cultures")
      .select("id, code, culture_type, material_id, created_at, metadata")
      .eq("organization_id", organizationId);

    // Keep sector isolation at the database boundary. Mycology includes
    // historical rows whose metadata.domain is NULL; laboratory does not.
    query = domain === "mycology"
      ? query.or("metadata->>domain.eq.mycology,metadata->>domain.is.null")
      : query.eq("metadata->>domain", domain);

    const { data, error } = await query
      .order("created_at", { ascending: false })
      .order("id", { ascending: false })
      .range(offset, offset + PAGE_SIZE - 1);

    if (error) throw new CultureCatalogRepositoryError("cultures", error);
    if (!isCurrent()) return [];

    const page = data ?? [];
    rows.push(...page);
    if (page.length < PAGE_SIZE) break;
  }
  return rows;
}

async function loadByIds(supabase, table, key, ids, organizationId, isCurrent) {
  const rows = [];
  for (const chunk of chunkValues(ids, IN_FILTER_CHUNK_SIZE)) {
    let query = supabase.from(table).select(
      table === "materials"
        ? "id, material_code, state, generation"
        : "code, label"
    );
    if (organizationId) query = query.eq("organization_id", organizationId);
    const { data, error } = await query.in(key, chunk);
    if (error) throw new CultureCatalogRepositoryError(table, error);
    if (!isCurrent()) return [];
    rows.push(...(data ?? []));
  }
  return rows;
}

function unique(values) {
  return [...new Set(values.filter(Boolean))];
}

function chunkValues(values, size) {
  const chunks = [];
  for (let index = 0; index < values.length; index += size) {
    chunks.push(values.slice(index, index + size));
  }
  return chunks;
}
