/**
 * Pure projection for the read-only experiment/protocol registry.
 * Raw Supabase rows never escape this domain boundary.
 */
export function mapExperimentCatalog({
  experiments = [], projects = [], units = [], batches = [], cultures = [],
  protocols = [], protocolVersions = [], events = [], observations = [], measurements = []
} = {}) {
  const projectById = new Map(projects.map(row => [row.id, row]));
  const batchById = new Map(batches.map(row => [row.id, row]));
  const cultureByUnitId = new Map(cultures.filter(row => row.experimental_unit_id).map(row => [row.experimental_unit_id, row]));
  const protocolById = new Map(protocols.map(row => [row.id, row]));
  const protocolVersionById = new Map(protocolVersions.map(row => [row.id, row]));
  const unitsByExperiment = groupBy(units, row => row.experiment_id);
  const versionsByProtocol = groupBy(protocolVersions, row => row.protocol_id);

  const experimentRows = experiments.map(row => {
    const relatedUnits = (unitsByExperiment.get(row.id) ?? []).map(unit => {
      const batch = batchById.get(unit.batch_id);
      const culture = cultureByUnitId.get(unit.id);
      const appliedProtocols = [
        batch?.protocol_version_id ? { source:"lot", id:batch.protocol_version_id } : null,
        culture?.protocol_version_id ? { source:"culture", id:culture.protocol_version_id } : null
      ].filter(Boolean).map(link => {
        const version = protocolVersionById.get(link.id);
        const protocol = version ? protocolById.get(version.protocol_id) : null;
        return version && protocol ? {
          source:link.source, id:version.id, version:version.version,
          code:protocol.code, name:protocol.name
        } : null;
      }).filter(Boolean);
      return ({
      id: unit.id,
      code: unit.unit_code,
      replicate: unit.replicate_no ?? null,
      treatment: unit.treatment_code ?? null,
      metadata: unit.metadata ?? {},
      batch: batch ? {
        id: unit.batch_id, code: batch.batch_code
      } : null,
      culture: culture ? {
        id: culture.id, code: culture.code
      } : null,
      appliedProtocols,
      journal: buildUnitJournal(unit.id, { events, observations, measurements })
    }); });
    return {
      kind: "experiment",
      id: row.id,
      code: row.code,
      name: row.name,
      createdAt: row.created_at ?? null,
      design: row.design ?? {},
      project: projectById.has(row.project_id) ? {
        id: row.project_id, code: projectById.get(row.project_id).code,
        name: projectById.get(row.project_id).name
      } : null,
      unitCount: relatedUnits.length,
      units: relatedUnits,
      searchText: [row.code, row.name, projectById.get(row.project_id)?.name].filter(Boolean).join(" ").toLocaleLowerCase()
    };
  });

  const protocolRows = protocols.map(row => {
    const protocolVersionsForRow = versionsByProtocol.get(row.id) ?? [];
    const versionById = new Map(protocolVersionsForRow.map(version => [version.id, version]));
    const usages = experimentRows.flatMap(experiment => experiment.units.flatMap(unit =>
      unit.appliedProtocols
        .filter(applied => versionById.has(applied.id))
        .map(applied => ({
          versionId: applied.id,
          version: applied.version,
          experimentCode: experiment.code,
          unitCode: unit.code,
          source: applied.source,
          referenceId: applied.source === "lot" ? unit.batch?.id ?? null : unit.culture?.id ?? null,
          referenceCode: applied.source === "lot" ? unit.batch?.code ?? null : unit.culture?.code ?? null
        }))
    ));
    const versions = (versionsByProtocol.get(row.id) ?? [])
      .slice()
      .sort((a,b) => String(b.created_at ?? "").localeCompare(String(a.created_at ?? "")))
      .map(version => ({
        id: version.id,
        version: version.version,
        content: version.content ?? null,
        parameters: version.parameters ?? {},
        createdAt: version.created_at ?? null
      }));
    return {
      kind: "protocol",
      id: row.id,
      code: row.code,
      name: row.name,
      type: row.protocol_type ?? null,
      description: row.description ?? null,
      versions,
      usages,
      versionCount: versions.length,
      searchText: [row.code, row.name, row.protocol_type, row.description]
        .filter(Boolean).join(" ").toLocaleLowerCase()
    };
  });

  return [...experimentRows, ...protocolRows];
}

export function filterExperimentCatalog(rows = [], { kind = "all", query = "" } = {}) {
  const needle = String(query).trim().toLocaleLowerCase();
  return rows.filter(row =>
    (kind === "all" || row.kind === kind) &&
    (!needle || row.searchText.includes(needle))
  );
}

function groupBy(rows, keyOf) {
  const result = new Map();
  for (const row of rows) {
    const key = keyOf(row);
    const values = result.get(key) ?? [];
    values.push(row);
    result.set(key, values);
  }
  return result;
}

/**
 * Compare two protocol parameter objects without mutating either version.
 * Missing keys are retained so removed and newly introduced parameters stay visible.
 */
export function compareProtocolParameters(previous = {}, current = {}) {
  const before = previous && typeof previous === "object" && !Array.isArray(previous) ? previous : {};
  const after = current && typeof current === "object" && !Array.isArray(current) ? current : {};
  const keys = [...new Set([...Object.keys(before), ...Object.keys(after)])].sort();
  return keys
    .filter(key => JSON.stringify(before[key]) !== JSON.stringify(after[key]))
    .map(key => ({ key, previous: before[key], current: after[key] }));
}

/** Return one already-projected experiment dossier, or null when inaccessible. */
export function getExperimentDetail(rows = [], experimentId) {
  if (!experimentId) return null;
  return rows.find(row => row.kind === "experiment" && row.id === experimentId) ?? null;
}


function buildUnitJournal(unitId, { events = [], observations = [], measurements = [] } = {}) {
  const unitEvents = events.filter(row => row.experimental_unit_id === unitId);
  const eventIds = new Set(unitEvents.map(row => row.id));
  const entries = [
    ...unitEvents.map(row => ({
      kind: "event", id: row.id, occurredAt: row.occurred_at ?? row.created_at ?? null,
      label: row.event_type ?? "Événement", value: null, unitCode: null,
      detail: row.payload ?? {}, qualityState: null
    })),
    ...observations.filter(row => row.experimental_unit_id === unitId || (row.event_id && eventIds.has(row.event_id)))
      .map(row => ({
        kind: "observation", id: row.id, occurredAt: row.observed_at ?? null,
        label: row.variable_code ?? "Observation", value: row.value_text ?? null,
        unitCode: null, detail: row.metadata ?? {}, qualityState: row.quality_state ?? null
      })),
    ...measurements.filter(row => row.experimental_unit_id === unitId || (row.event_id && eventIds.has(row.event_id)))
      .map(row => ({
        kind: "measurement", id: row.id, occurredAt: row.measured_at ?? null,
        label: row.variable_code ?? "Mesure", value: row.raw_value ?? null,
        unitCode: row.raw_unit_code ?? null,
        normalizedValue: row.normalized_value ?? null,
        normalizedUnitCode: row.normalized_unit_code ?? null,
        detail: { method: row.method ?? null, instrument: row.instrument ?? null, ...(row.metadata ?? {}) },
        qualityState: row.quality_state ?? null
      }))
  ];
  const uniqueEntries = [...new Map(entries.map(entry => [entry.kind + ":" + entry.id, entry])).values()];
  return uniqueEntries.sort((a, b) => String(a.occurredAt ?? "").localeCompare(String(b.occurredAt ?? "")));
}
