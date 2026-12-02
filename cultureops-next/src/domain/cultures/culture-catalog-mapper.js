export class CultureCatalogMappingError extends Error {
  constructor(message, code) {
    super(message);
    this.name = "CultureCatalogMappingError";
    this.code = code;
  }
}

/**
 * Converts normalized Supabase records into the stable view model consumed
 * by the catalogue. Relations are joined explicitly, never guessed.
 */
export function mapCultureCatalogRows(cultures, materials, cultureTypes) {
  const materialById = indexUnique(materials, "id", "material");
  const typeByCode = indexUnique(cultureTypes, "code", "culture type");

  return cultures.map(culture => {
    const material = materialById.get(culture.material_id);
    if (!material) {
      throw new CultureCatalogMappingError(
        `Le matériel lié à la culture ${culture.code} est introuvable ou inaccessible.`,
        "CATALOG_RELATION_MISSING"
      );
    }

    const cultureType = typeByCode.get(culture.culture_type);
    if (!cultureType) {
      throw new CultureCatalogMappingError(
        `Le type de culture « ${culture.culture_type} » est inconnu pour ${culture.code}.`,
        "CATALOG_TYPE_UNKNOWN"
      );
    }

    return {
      id: culture.id,
      code: culture.code,
      cultureTypeCode: culture.culture_type,
      cultureTypeLabel: cultureType.label,
      materialId: material.id,
      materialCode: material.material_code,
      materialState: material.state,
      generation: material.generation ?? null,
      createdAt: culture.created_at,
      domain: culture.metadata?.domain ?? null
    };
  });
}

function indexUnique(rows, key, label) {
  const index = new Map();
  for (const row of rows) {
    const value = row[key];
    if (index.has(value)) {
      throw new CultureCatalogMappingError(
        `Relation ${label} ambiguë : identifiant ${value} en double.`,
        "CATALOG_RELATION_AMBIGUOUS"
      );
    }
    index.set(value, row);
  }
  return index;
}
