package com.balabs.cultureops.greentech

internal fun shouldSwitchGreenTechSiteContext(
    currentSiteId: String?,
    nextSiteId: String?,
): Boolean = !nextSiteId.isNullOrBlank() && currentSiteId != nextSiteId
