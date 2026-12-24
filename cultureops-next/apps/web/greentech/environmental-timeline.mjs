function validTimestamp(value) {
  if (typeof value !== "string" || !value.trim()) return null;
  const milliseconds = Date.parse(value);
  return Number.isFinite(milliseconds) ? { value, milliseconds } : null;
}

export function buildGreenTechEnvironmentalTimeline({
  fieldNotes = [],
  weatherObservations = [],
} = {}) {
  const entries = [];

  for (const note of Array.isArray(fieldNotes) ? fieldNotes : []) {
    const observed = validTimestamp(note?.observed_at);
    const recorded = validTimestamp(note?.created_at);
    const selected = observed || recorded;
    if (!selected) continue;
    entries.push({
      id: String(note.id ?? `field-note-${entries.length}`),
      type: "field_note",
      timestamp: selected.value,
      sortTimestamp: selected.milliseconds,
      dateBasis: observed ? "observed_at" : "recorded_at",
      title: String(note.title ?? ""),
      description: String(note.description ?? ""),
      category: String(note.category ?? "general"),
      value: null,
      unit: null,
      spatialResolutionM: null,
      quality: null,
      provenance: {
        kind: "user_report",
        inputMethod: note.input_method === "external_llm" ? "external_llm" : "manual",
        provider: null,
        dataset: null,
      },
    });
  }

  for (const observation of Array.isArray(weatherObservations) ? weatherObservations : []) {
    const observed = validTimestamp(observation?.observed_at);
    if (!observed) continue;
    const resolution = Number(observation.spatial_resolution_m);
    entries.push({
      id: String(observation.id ?? `weather-${entries.length}`),
      type: "weather",
      timestamp: observed.value,
      sortTimestamp: observed.milliseconds,
      dateBasis: "observed_at",
      title: String(observation.variable_code ?? ""),
      description: "",
      category: "weather",
      value: observation.value === null || observation.value === undefined ? null : observation.value,
      unit: observation.unit_code ?? null,
      spatialResolutionM: Number.isFinite(resolution) && resolution >= 0 ? resolution : null,
      quality: observation.quality_flag ?? null,
      provenance: {
        kind: "gridded_estimate",
        inputMethod: null,
        provider: String(observation.provider_code ?? ""),
        dataset: String(observation.dataset_code ?? ""),
      },
    });
  }

  return entries.sort((a, b) =>
    b.sortTimestamp - a.sortTimestamp ||
    a.type.localeCompare(b.type) ||
    a.id.localeCompare(b.id)
  ).map(({ sortTimestamp, ...entry }) => entry);
}
