package com.balabs.cultureops.greentech

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.net.URI

internal fun isTrustedCopernicusBrowserUrl(value: String): Boolean =
    runCatching {
        URI(value).let {
            it.scheme == "https" &&
                it.host == "browser.dataspace.copernicus.eu" &&
                it.userInfo == null &&
                (it.port == -1 || it.port == 443)
        }
    }.getOrDefault(false)

internal enum class GreenTechTimelineProvenance {
    USER_REPORT_MANUAL,
    USER_REPORT_EXTERNAL_ASSISTANT,
    GRIDDED_ESTIMATE,
    SATELLITE_CATALOGUE_RESULT,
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
    val sourceUrl: String? = null,
)

internal fun buildGreenTechEnvironmentalTimeline(
    fieldNotes: List<GreenTechFieldNote> = emptyList(),
    weatherObservations: List<GreenTechWeatherObservation> = emptyList(),
    satelliteScenes: List<GreenTechSatelliteScene> = emptyList(),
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

    satelliteScenes.forEach { scene ->
        val acquisition = parseSatelliteAcquisition(scene.acquiredAt) ?: return@forEach
        entries += GreenTechEnvironmentalTimelineEntry(
            id = "satellite-" + scene.id,
            type = "satellite_scene",
            timestamp = acquisition.first,
            dateBasis = acquisition.third,
            title = scene.platform,
            description = scene.id,
            category = "satellite",
            value = scene.cloudCoverPercent?.takeIf { it.isFinite() && it in 0.0..100.0 },
            unit = "% cloud",
            spatialResolutionMeters = null,
            quality = "catalogue_result_not_persisted",
            provider = "Copernicus Data Space",
            dataset = "Sentinel-2",
            provenance = GreenTechTimelineProvenance.SATELLITE_CATALOGUE_RESULT,
            sourceUrl = scene.browserUrl.takeIf(::isTrustedCopernicusBrowserUrl),
        )
    }

    return entries.sortedWith(
        compareByDescending<GreenTechEnvironmentalTimelineEntry> { Instant.parse(it.timestamp) }
            .thenBy { it.type }
            .thenBy { it.id },
    )
}

private fun parseSatelliteAcquisition(value: String): Triple<String, Instant, String>? {
    parseTimelineInstant(value)?.let { return Triple(it.first, it.second, "acquired_at") }
    if (!value.matches(Regex("\\d{4}-\\d{2}-\\d{2}"))) return null
    return runCatching {
        val date = LocalDate.parse(value)
        val instant = date.atStartOfDay(ZoneOffset.UTC).toInstant()
        Triple(instant.toString(), instant, "acquisition_date")
    }.getOrNull()
}

private fun parseTimelineInstant(value: String?): Pair<String, Instant>? {
    if (value.isNullOrBlank()) return null
    return runCatching {
        val instant = Instant.parse(value)
        instant.toString() to instant
    }.getOrNull()
}
