package com.balabs.cultureops.greentech

import java.io.IOException
import java.net.URLEncoder
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import org.json.JSONArray
import org.json.JSONObject

internal data class GreenTechWeatherObservation(
    val variableCode: String,
    val value: Double?,
    val unitCode: String,
    val observedAt: String,
    val qualityFlag: String,
    val spatialResolutionMeters: Double?,
    val sourceParameter: String,
)

internal class GreenTechWeatherReader(
    projectUrl: String,
    private val publishableKey: String,
    private val transport: GreenTechRestTransport = UrlConnectionGreenTechRestTransport(),
) {
    private val baseUrl = projectUrl.trimEnd('/')

    fun load(
        accessToken: String,
        locationId: String,
        startDate: String,
        endDate: String,
    ): List<GreenTechWeatherObservation> {
        require(accessToken.isNotBlank()) { "An authenticated access token is required." }
        require(locationId.isNotBlank()) { "A GreenTech site is required." }
        require(baseUrl.startsWith("https://") && publishableKey.isNotBlank()) {
            "Supabase project configuration is invalid."
        }
        val start = parseDate(startDate)
        val end = parseDate(endDate)
        require(!start.isAfter(end)) { "The NASA POWER date window is invalid." }
        require(ChronoUnit.DAYS.between(start, end) + 1 <= MAX_DAYS) {
            "The NASA POWER date window cannot exceed 366 days."
        }
        require(end.isBefore(LocalDate.now(ZoneOffset.UTC))) {
            "NASA POWER historical windows must end before today."
        }

        val refreshBody = JSONObject()
            .put("location_id", locationId)
            .put("start_date", startDate)
            .put("end_date", endDate)
            .put("refresh", false)
            .toString()
        val refresh = transport.post(
            "$baseUrl/functions/v1/nasa-power-agroclimate",
            publishableKey,
            accessToken,
            refreshBody,
        )
        if (refresh.statusCode !in 200..299 || !runCatching {
                JSONObject(refresh.body).optBoolean("ok")
            }.getOrDefault(false)
        ) {
            throw IOException("NASA POWER refresh is unavailable or not permitted.")
        }

        val encodedLocation = encode(locationId)
        val rowLimit = (ChronoUnit.DAYS.between(start, end) + 1) * 8
        val query = "select=id,variable_code,value,unit_code,observed_at,quality_flag,spatial_resolution_m,metadata" +
            "&location_id=eq.$encodedLocation" +
            "&provider_code=eq.NASA_POWER" +
            "&dataset_code=eq.POWER_DAILY_AGRO" +
            "&observed_at=gte.${startDate}T00%3A00%3A00.000Z" +
            "&observed_at=lte.${endDate}T23%3A59%3A59.999Z" +
            "&order=observed_at.asc&limit=$rowLimit"
        val response = transport.get(
            "$baseUrl/rest/v1/environmental_observations?$query",
            publishableKey,
            accessToken,
        )
        if (response.statusCode !in 200..299) {
            throw IOException("NASA POWER observations cannot be read under the current RLS scope.")
        }
        return parseObservations(response.body)
    }

    private fun parseObservations(body: String): List<GreenTechWeatherObservation> {
        return runCatching {
            val rows = JSONArray(body)
            (0 until rows.length()).mapNotNull { index ->
                val row = rows.optJSONObject(index) ?: return@mapNotNull null
                val variable = row.optString("variable_code").takeIf(String::isNotBlank)
                    ?: return@mapNotNull null
                val metadata = row.optJSONObject("metadata") ?: JSONObject()
                val value = if (row.isNull("value")) null
                    else row.optDouble("value", Double.NaN).takeIf { it.isFinite() }
                val resolution = if (row.isNull("spatial_resolution_m")) null
                    else row.optDouble("spatial_resolution_m", Double.NaN).takeIf { it.isFinite() }
                GreenTechWeatherObservation(
                    variableCode = variable,
                    value = value,
                    unitCode = row.optString("unit_code"),
                    observedAt = row.optString("observed_at"),
                    qualityFlag = row.optString("quality_flag"),
                    spatialResolutionMeters = resolution,
                    sourceParameter = metadata.optString("source_parameter"),
                )
            }
        }.getOrElse {
            throw IOException("NASA POWER returned an invalid observation response.", it)
        }
    }

    private fun parseDate(value: String): LocalDate = try {
        LocalDate.parse(value)
    } catch (error: Exception) {
        throw IllegalArgumentException("A valid ISO date is required.", error)
    }

    private fun encode(value: String): String = URLEncoder.encode(value, Charsets.UTF_8.name())

    private companion object {
        const val MAX_DAYS = 366L
    }
}
