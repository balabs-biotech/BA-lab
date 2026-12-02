export class CultureDetailMappingError extends Error {
  constructor(message, code) {
    super(message);
    this.name = "CultureDetailMappingError";
    this.code = code;
  }
}

/**
 * Builds a presentation-independent culture detail with a chronological
 * activity stream. Raw database records remain in the infrastructure layer.
 */
export function mapCultureDetail({
  culture, material, cultureType, parent = null, children = [],
  events = [], observations = [], measurements = []
}) {
  if (!culture) {
    throw new CultureDetailMappingError("Culture introuvable ou inaccessible.", "CULTURE_DETAIL_NOT_FOUND");
  }
  if (!material) {
    throw new CultureDetailMappingError(
      `Le matériel associé à ${culture.code} est introuvable ou inaccessible.`,
      "CULTURE_DETAIL_MATERIAL_MISSING"
    );
  }
  if (!cultureType) {
    throw new CultureDetailMappingError(
      `Le type de culture ${culture.culture_type} est introuvable.`,
      "CULTURE_DETAIL_TYPE_MISSING"
    );
  }

  const activity = [
    ...events.map(event => ({
      id: event.id, kind: "event", code: event.event_type,
      occurredAt: event.occurred_at, details: event.payload ?? {}
    })),
    ...observations.map(observation => ({
      id: observation.id, kind: "observation", code: observation.variable_code,
      occurredAt: observation.observed_at, value: observation.value_text,
      quality: observation.quality_state, details: observation.metadata ?? {}
    })),
    ...measurements.map(measurement => ({
      id: measurement.id, kind: "measurement", code: measurement.variable_code,
      occurredAt: measurement.measured_at,
      value: formatMeasurement(measurement),
      quality: measurement.quality_state,
      details: {
        method: measurement.method ?? null,
        instrument: measurement.instrument ?? null,
        exclusionReason: measurement.exclusion_reason ?? null
      }
    }))
  ].sort((left, right) => {
    const a = Date.parse(left.occurredAt) || 0;
    const b = Date.parse(right.occurredAt) || 0;
    return b - a;
  });

  return {
    culture: {
      id: culture.id, code: culture.code,
      cultureTypeCode: culture.culture_type,
      cultureTypeLabel: cultureType.label,
      parentCultureId: culture.parent_culture_id ?? null,
      startedAt: culture.started_at ?? null,
      createdAt: culture.created_at,
      metadata: culture.metadata ?? {}
    },
    material: {
      id: material.id, code: material.material_code,
      type: material.material_type ?? null,
      state: material.state, generation: material.generation ?? null
    },
    lineage: {
      parent: parent ? lineageNode(parent) : null,
      children: children.map(lineageNode)
    },
    activity
  };
}

function lineageNode(culture) {
  return {
    id: culture.id,
    code: culture.code,
    cultureTypeCode: culture.culture_type,
    startedAt: culture.started_at ?? null
  };
}

function formatMeasurement(measurement) {
  const value = measurement.normalized_value ?? measurement.raw_value;
  const unit = measurement.normalized_unit_code ?? measurement.raw_unit_code;
  return [value, unit].filter(part => part !== null && part !== undefined && part !== "").join(" ");
}
