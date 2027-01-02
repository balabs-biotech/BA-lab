package com.balabs.cultureops.mycology

internal class MycologyCycleSelection {
    var selectedCycleId: String? = null
        private set

    fun select(cycleId: String): Boolean {
        val normalized = cycleId.trim()
        if (normalized.isBlank()) return false
        selectedCycleId = normalized
        return true
    }

    fun clear() {
        selectedCycleId = null
    }
}
