const asDetails = value => value && typeof value === "object" && !Array.isArray(value) ? value : {};

const formatValue = (value, unit) => [value, unit]
  .filter(part => part !== null && part !== undefined && part !== "")
  .join(" ");

const timestamp = value => {
  if (!value) return Number.NEGATIVE_INFINITY;
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) ? parsed : Number.NEGATIVE_INFINITY;
};

/**
 * Projects the existing scientific record tables into a common read model.
 * It deliberately does not merge or deduplicate source records: provenance
 * remains explicit through sourceType and the original record id.
 */
export function mapScientificActivity({
  events = [],
  observations = [],
  measurements = [],
  performanceObservations = [],
  variables = [],
  units = [],
  samples = []
} = {}) {
  const variableLabels = new Map(variables.map(variable => [variable.code, variable.label]));
  const unitLabels = new Map(units.map(unit => [unit.code, unit.label]));
  const sampleCodes = new Map(samples.map(sample => [sample.id, sample.code]));
  const variableLabel = code => variableLabels.get(code) ?? code ?? null;
  const unitLabel = code => unitLabels.get(code) ?? code ?? null;
  const sampleDetails = sampleId => sampleId && sampleCodes.has(sampleId)
    ? { sampleCode: sampleCodes.get(sampleId) }
    : {};
  const records = [
    ...events.map(event => ({
      id: event.id,
      sourceType: "event",
      kind: "event",
      code: event.event_type ?? null,
      label: event.event_type ?? null,
      occurredAt: event.occurred_at ?? null,
      value: null,
      quality: null,
      details: { ...asDetails(event.payload), ...sampleDetails(event.sample_id) }
    })),
    ...observations.map(observation => ({
      id: observation.id,
      sourceType: "observation",
      kind: "observation",
      code: observation.variable_code ?? null,
      label: variableLabel(observation.variable_code),
      occurredAt: observation.observed_at ?? null,
      value: observation.value_text ?? null,
      quality: observation.quality_state ?? null,
      details: { ...asDetails(observation.metadata), ...sampleDetails(observation.sample_id) }
    })),
    ...measurements.map(measurement => ({
      id: measurement.id,
      sourceType: "measurement",
      kind: "measurement",
      code: measurement.variable_code ?? null,
      label: variableLabel(measurement.variable_code),
      unitCode: measurement.normalized_unit_code ?? measurement.raw_unit_code ?? null,
      occurredAt: measurement.measured_at ?? null,
      value: formatValue(
        measurement.normalized_value ?? measurement.raw_value,
        unitLabel(measurement.normalized_unit_code ?? measurement.raw_unit_code)
      ),
      quality: measurement.quality_state ?? null,
      details: {
        ...asDetails(measurement.metadata),
        ...sampleDetails(measurement.sample_id),
        method: measurement.method ?? null,
        instrument: measurement.instrument ?? null,
        exclusionReason: measurement.exclusion_reason ?? null
      }
    })),
    ...performanceObservations.map(observation => ({
      id: observation.id,
      sourceType: "batch_performance_observation",
      kind: "performance",
      code: observation.metric_code ?? null,
      label: observation.metric_code ?? null,
      unitCode: observation.unit_code ?? null,
      occurredAt: observation.observed_at ?? null,
      value: observation.text_value ?? formatValue(observation.numeric_value, observation.unit_code),
      quality: observation.quality_state ?? null,
      details: {
        ...asDetails(observation.metadata),
        method: observation.measurement_method ?? null,
        instrument: observation.instrument ?? null,
        exclusionReason: observation.exclusion_reason ?? null
      }
    }))
  ];

  return records
    .map((record, index) => ({ record, index, time: timestamp(record.occurredAt) }))
    .sort((left, right) => right.time - left.time || left.index - right.index)
    .map(({ record }) => record);
}
