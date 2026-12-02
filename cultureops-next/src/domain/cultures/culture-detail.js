import { mapScientificActivity } from "../activity/scientific-activity.js";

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
  events = [], observations = [], measurements = [], samples = [], variables = [], units = [],
  experiment = null, protocolVersion = null, protocol = null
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
    experiment: experiment ? {
      id: experiment.id, code: experiment.code, name: experiment.name
    } : null,
    protocol: protocolVersion && protocol ? {
      id: protocol.id, code: protocol.code, name: protocol.name,
      version: protocolVersion.version, versionId: protocolVersion.id
    } : null,
    lineage: {
      parent: parent ? lineageNode(parent) : null,
      children: children.map(lineageNode)
    },
    activity: mapScientificActivity({ events, observations, measurements, samples, variables, units })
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
