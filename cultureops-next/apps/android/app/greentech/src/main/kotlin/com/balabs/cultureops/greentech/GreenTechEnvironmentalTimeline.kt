package com.balabs.cultureops.greentech

import java.time.Instant

internal enum class GreenTechTimelineProvenance {
    USER_REPORT_MANUAL,
    USER_REPORT_EXTERNAL_ASSISTANT,
    GRIDDED_ESTIMATE,
}

internal data class GreenTechEnvironmentalTimelineEntry(
    val id: String,
    val type: String,
    val timestamp: String,
    val dateBasis: String,
    val title: String,
    val description: String,
    val category: String,
    val value: Double?,
    val unit: String?,
    val spatialResolutionMeters: Double?,
    val quality: String?,
    val provider: String?,
    val dataset: String?,
    val provenance: GreenTechTimelineProvenance,
)

internal fun buildGreenTechEnvironmentalTimeline(
    fieldNotes: List<GreenTechFieldNote> = emptyList(),
    weatherObservations: List<GreenTechWeatherObservation> = emptyList(),
): List<GreenTechEnvironmentalTimelineEntry> {
    val entries = mutableListOf<GreenTechEnvironmentalTimelineEntry>()

    fieldNotes.forEach { note ->
        val observed = parseTimelineInstant(note.observedAt)
        val recorded = parseTimelineInstant(note.createdAt)
        val selected = observed ?: recorded ?: return@forEach
        entries += GreenTechEnvironmentalTimelineEntry(
            id = note.id,
            type = "field_note",
            timestamp = selected.first,
            dateBasis = if (observed != null) "observed_at" else "recorded_at",
            title = note.title,
            description = note.description,
            category = note.category,
            value = null,
            unit = null,
            spatialResolutionMeters = null,
            quality = null,
            provider = null,
            dataset = null,
            provenance = if (note.inputMethod == "external_llm") {
                GreenTechTimelineProvenance.USER_REPORT_EXTERNAL_ASSISTANT
            } else {
                GreenTechTimelineProvenance.USER_REPORT_MANUAL
            },
        )
    }

    weatherObservations.forEach { observation ->
        val observed = parseTimelineInstant(observation.observedAt) ?: return@forEach
        entries += GreenTechEnvironmentalTimelineEntry(
            id = "weather-${observation.variableCode}-${observation.observedAt}",
            type = "weather",
            timestamp = observed.first,
            dateBasis = "observed_at",
            title = observation.variableCode,
            description = "",
            category = "weather",
            value = observation.value,
            unit = observation.unitCode,
            spatialResolutionMeters = observation.spatialResolutionMeters
                ?.takeIf { it.isFinite() && it >= 0.0 },
            quality = observation.qualityFlag,
            provider = "NASA_POWER",
            dataset = "POWER_DAILY_AGRO",
            provenance = GreenTechTimelineProvenance.GRIDDED_ESTIMATE,
        )
    }

    return entries.sortedWith(
        compareByDescending<GreenTechEnvironmentalTimelineEntry> { Instant.parse(it.timestamp) }
            .thenBy { it.type }
            .thenBy { it.id },
    )
}

private fun parseTimelineInstant(value: String?): Pair<String, Instant>? {
    if (value.isNullOrBlank()) return null
    return runCatching {
        val instant = Instant.parse(value)
        instant.toString() to instant
    }.getOrNull()
}
