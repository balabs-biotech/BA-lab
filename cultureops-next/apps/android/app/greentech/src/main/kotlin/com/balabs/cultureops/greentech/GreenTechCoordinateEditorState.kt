package com.balabs.cultureops.greentech

/** Tracks which site's coordinate editor is explicitly open in the current screen. */
internal class GreenTechCoordinateEditorState {
    private val expandedSiteIds = mutableSetOf<String>()

    fun isExpanded(siteId: String): Boolean = siteId in expandedSiteIds

    fun toggle(siteId: String): Boolean {
        if (!expandedSiteIds.add(siteId)) expandedSiteIds.remove(siteId)
        return isExpanded(siteId)
    }

    fun close(siteId: String) {
        expandedSiteIds.remove(siteId)
    }
}
