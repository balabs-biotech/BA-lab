package com.balabs.cultureops.greentech

internal fun shouldApplyGreenTechFieldNotesResult(
    requestVersion: Int,
    currentRequestVersion: Int,
    requestedOrganizationId: String,
    activeOrganizationId: String?,
    requestedSiteId: String,
    availableSiteIds: List<String>,
): Boolean = requestVersion == currentRequestVersion &&
    !requestedOrganizationId.isBlank() && requestedOrganizationId == activeOrganizationId &&
    !requestedSiteId.isBlank() && requestedSiteId in availableSiteIds
