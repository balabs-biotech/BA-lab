/**
 * Pure catalogue filtering. Culture identity/type and linked material state
 * remain separate because they belong to different Supabase records.
 */
export function filterCultures(cultures, filters = {}) {
  const query = String(filters.query ?? "").trim().toLocaleLowerCase();
  const materialState = String(filters.materialState ?? "").trim().toLocaleLowerCase();

  return cultures.filter(culture => {
    const searchableValues = [culture.code, culture.materialCode, culture.cultureTypeLabel];
    const matchesQuery = !query || searchableValues.some(value =>
      String(value ?? "").toLocaleLowerCase().includes(query)
    );
    const matchesMaterialState = !materialState ||
      String(culture.materialState ?? "").toLocaleLowerCase() === materialState;
    return matchesQuery && matchesMaterialState;
  });
}
