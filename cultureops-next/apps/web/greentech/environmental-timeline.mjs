function validTimestamp(value) {
  if (typeof value !== "string" || !value.trim()) return null;
  const milliseconds = Date.parse(value);
  return Number.isFinite(milliseconds) ? { value, milliseconds } : null;
}

export function buildGreenTechEnvironmentalTimeline({
  fieldNotes = [],
  weatherObservations = [],
  satelliteScenes = [],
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

  for (const scene of Array.isArray(satelliteScenes) ? satelliteScenes : []) {
    const acquired = validTimestamp(scene?.acquired_at);
    if (!acquired) continue;
    const dateOnly = typeof scene.acquired_at === "string" && /^\d{4}-\d{2}-\d{2}$/.test(scene.acquired_at);
    if (dateOnly) {
      const [year, month, day] = scene.acquired_at.split("-").map(Number);
      const calendarDate = new Date(Date.UTC(year, month - 1, day));
      if (
        calendarDate.getUTCFullYear() !== year ||
        calendarDate.getUTCMonth() !== month - 1 ||
        calendarDate.getUTCDate() !== day
      ) continue;
    }
    let browserUrl = null;
    if (typeof scene.browser_url === "string") {
      try {
        const parsedUrl = new URL(scene.browser_url);
        if (parsedUrl.protocol === "https:" && parsedUrl.hostname === "browser.dataspace.copernicus.eu") {
          browserUrl = parsedUrl.href;
        }
      } catch {
        browserUrl = null;
      }
    }
    const cloud = scene.cloud_cover_percent === null || scene.cloud_cover_percent === undefined
      ? null : Number(scene.cloud_cover_percent);
    entries.push({
      id: `satellite-${String(scene.id ?? entries.length)}`,
      type: "satellite_scene",
      timestamp: dateOnly ? new Date(acquired.milliseconds).toISOString() : acquired.value,
      sortTimestamp: acquired.milliseconds,
      dateBasis: dateOnly ? "acquisition_date" : "acquired_at",
      title: String(scene.platform || scene.constellation || "Sentinel-2"),
      description: String(scene.id ?? ""),
      category: "satellite",
      value: Number.isFinite(cloud) && cloud >= 0 && cloud <= 100 ? cloud : null,
      unit: "% cloud",
      spatialResolutionM: null,
      quality: "catalogue_result_not_persisted",
      sourceUrl: browserUrl,
      provenance: {
        kind: "satellite_catalogue_result",
        inputMethod: null,
        provider: "Copernicus Data Space",
        dataset: "Sentinel-2",
      },
    });
  }

  return entries.sort((a, b) =>
    b.sortTimestamp - a.sortTimestamp ||
    a.type.localeCompare(b.type) ||
    a.id.localeCompare(b.id)
  ).map(({ sortTimestamp, ...entry }) => entry);
}
