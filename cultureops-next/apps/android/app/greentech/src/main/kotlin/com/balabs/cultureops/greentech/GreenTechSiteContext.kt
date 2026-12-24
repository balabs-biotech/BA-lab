package com.balabs.cultureops.greentech

internal fun shouldSwitchGreenTechSiteContext(
    currentSiteId: String?,
    nextSiteId: String?,
): Boolean = !nextSiteId.isNullOrBlank() && currentSiteId != nextSiteId

internal fun resolveGreenTechActiveSiteId(
    currentSiteId: String?,
    availableSiteIds: List<String>,
): String? = currentSiteId
    ?.takeIf { current -> availableSiteIds.any { it == current } }
    ?: availableSiteIds.firstOrNull()
