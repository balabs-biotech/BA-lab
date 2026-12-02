/**
 * Pure catalogue filtering. This module has no browser, framework or network dependency.
 * @param {Array<{id:string,code:string,name:string,status:string}>} cultures
 * @param {{query?:string,status?:string}} filters
 */
export function filterCultures(cultures, filters = {}) {
  const query = String(filters.query ?? "").trim().toLocaleLowerCase();
  const status = String(filters.status ?? "").trim().toLocaleLowerCase();

  return cultures.filter(culture => {
    const matchesQuery = !query || [culture.code, culture.name]
      .some(value => String(value ?? "").toLocaleLowerCase().includes(query));
    const matchesStatus = !status || String(culture.status ?? "").toLocaleLowerCase() === status;
    return matchesQuery && matchesStatus;
  });
}
