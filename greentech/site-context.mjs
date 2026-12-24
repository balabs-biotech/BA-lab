function comparableCoordinate(value) {
  if (value === null || value === undefined || value === "") return null;
  const numeric = Number(value);
  return Number.isFinite(numeric) ? numeric : null;
}

export function hasGreenTechSiteContextChanged(previousSite, nextSite) {
  if (!previousSite || !nextSite) return previousSite !== nextSite;
  return previousSite.id !== nextSite.id ||
    comparableCoordinate(previousSite.latitude) !== comparableCoordinate(nextSite.latitude) ||
    comparableCoordinate(previousSite.longitude) !== comparableCoordinate(nextSite.longitude);
}
