import { mapScientificActivity } from "../activity/scientific-activity.js";

const numeric = value => value == null ? null : Number(value);

export function mapBatchDetail(source) {
  const batch = source.batch;
  if (!batch) return null;
  const linkedCultures = new Map((source.linkedCultures ?? []).map(item => [item.id, item]));
  const linkedMaterials = new Map((source.linkedMaterials ?? []).map(item => [item.id, item]));
  const linkedBatches = new Map((source.linkedBatches ?? []).map(item => [item.id, item]));
  const culture = linkedCultures.get(batch.culture_id) ?? null;
  const material = linkedMaterials.get(batch.material_id) ?? null;
  const performanceObservations = (source.performanceObservations ?? []).map(item=>({
    id:item.id,metricCode:item.metric_code,numericValue:numeric(item.numeric_value),textValue:item.text_value,
    unitCode:item.unit_code,observedAt:item.observed_at,measurementMethod:item.measurement_method,
    instrument:item.instrument,qualityState:item.quality_state,exclusionReason:item.exclusion_reason
  }));
  return {
    batch: {
      id: batch.id, code: batch.batch_code, name: batch.name, type: batch.batch_type,
      status: batch.status, currentStage: batch.current_stage, plannedAt: batch.planned_at,
      startedAt: batch.started_at, completedAt: batch.completed_at,
      quantityPlanned: numeric(batch.quantity_planned), quantityActual: numeric(batch.quantity_actual),
      quantityUnitCode: batch.quantity_unit_code, cultureId: batch.culture_id,
      culture: culture ? { id:culture.id, code:culture.code, cultureType:culture.culture_type } : null,
      materialId: batch.material_id,
      material: material ? { id:material.id, code:material.material_code, type:material.material_type, state:material.state, generation:material.generation } : null,
      protocolVersionId: batch.protocol_version_id,
      locationId: batch.location_id, environmentId: batch.environment_id, metadata: batch.metadata ?? {}
    },
    stages: [...(source.stages ?? [])].sort((a,b)=>a.sequence_no-b.sequence_no).map(stage=>({
      id:stage.id, code:stage.stage_code, sequence:stage.sequence_no, status:stage.status,
      plannedStartAt:stage.planned_start_at, startedAt:stage.started_at, completedAt:stage.completed_at,
      notes:stage.notes, metadata:stage.metadata ?? {}
    })),
    inputs: (source.inputs ?? []).map(input=>({
      id:input.id, role:input.role, quantity:numeric(input.quantity), unitCode:input.unit_code,
      inputBatchId:input.input_batch_id, inputMaterialId:input.input_material_id,
      linkedBatch: linkedBatches.has(input.input_batch_id) ? { id:input.input_batch_id, code:linkedBatches.get(input.input_batch_id).batch_code, name:linkedBatches.get(input.input_batch_id).name } : null,
      linkedMaterial: linkedMaterials.has(input.input_material_id) ? { id:input.input_material_id, code:linkedMaterials.get(input.input_material_id).material_code, type:linkedMaterials.get(input.input_material_id).material_type } : null,
      metadata:input.metadata ?? {}
    })),
    qcChecks: (source.qcChecks ?? []).map(check=>({
      id:check.id, code:check.check_code, label:check.label, status:check.status,
      valueText:check.value_text, measuredValue:numeric(check.measured_value), unitCode:check.unit_code,
      notes:check.notes, checkedAt:check.checked_at
    })),
    substrate: source.substrateProfile ? {
      id:source.substrateProfile.id, family:source.substrateProfile.substrate_family,
      label:source.substrateProfile.substrate_label, targetMoisturePct:numeric(source.substrateProfile.target_moisture_pct),
      measuredMoisturePct:numeric(source.substrateProfile.measured_moisture_pct),
      initialDryMassKg:numeric(source.substrateProfile.initial_dry_mass_kg),
      initialWetMassKg:numeric(source.substrateProfile.initial_wet_mass_kg),
      finalWetMassKg:numeric(source.substrateProfile.final_wet_mass_kg), ph:numeric(source.substrateProfile.ph_value),
      ecMsCm:numeric(source.substrateProfile.ec_ms_cm), supplementation:source.substrateProfile.supplementation ?? {},
      preparationNotes:source.substrateProfile.preparation_notes, recordStatus:source.substrateProfile.record_status,
      compositionBasis:source.substrateProfile.composition_basis,
      components:(source.substrateComponents ?? []).slice().sort((a,b)=>a.sequence_no-b.sequence_no).map(component=>({
        id:component.id,name:component.component_name,role:component.component_role,
        quantity:numeric(component.quantity),unitCode:component.unit_code,percentage:numeric(component.percentage),
        percentageBasis:component.percentage_basis,moisturePct:numeric(component.moisture_pct),
        supplierLot:component.supplier_lot,notes:component.notes
      }))
    } : null,
    performanceObservations,
    activity: mapScientificActivity({ events: source.events ?? [], observations: source.observations ?? [], measurements: source.measurements ?? [], performanceObservations: source.performanceObservations ?? [], variables: source.variables ?? [], units: source.units ?? [], samples: source.samples ?? [] })
  };
}
