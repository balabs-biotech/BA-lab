export function mapBatchCatalogRows(batchRows = [], stageRows = []) {
  const stagesByBatch = new Map();
  for (const stage of stageRows) {
    const list = stagesByBatch.get(stage.batch_id) ?? [];
    list.push(stage);
    stagesByBatch.set(stage.batch_id, list);
  }

  return batchRows.map(batch => {
    const stages = stagesByBatch.get(batch.id) ?? [];
    return {
      id: batch.id,
      code: batch.batch_code,
      name: batch.name,
      type: batch.batch_type,
      status: batch.status,
      currentStage: batch.current_stage,
      plannedAt: batch.planned_at,
      startedAt: batch.started_at,
      completedAt: batch.completed_at,
      quantityPlanned: batch.quantity_planned == null ? null : Number(batch.quantity_planned),
      quantityActual: batch.quantity_actual == null ? null : Number(batch.quantity_actual),
      quantityUnitCode: batch.quantity_unit_code,
      createdAt: batch.created_at,
      stageCount: stages.length,
      completedStageCount: stages.filter(stage => stage.status === "completed").length
    };
  });
}

export function filterBatches(batches = [], { query = "", status = "all" } = {}) {
  const needle = String(query).trim().toLocaleLowerCase();
  return batches.filter(batch => {
    const matchesQuery = !needle || [batch.code, batch.name, batch.type, batch.currentStage]
      .some(value => String(value ?? "").toLocaleLowerCase().includes(needle));
    const matchesStatus = status === "all" || batch.status === status;
    return matchesQuery && matchesStatus;
  });
}
