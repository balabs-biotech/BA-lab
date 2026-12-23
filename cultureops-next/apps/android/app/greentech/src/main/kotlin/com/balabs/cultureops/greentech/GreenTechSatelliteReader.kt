package com.balabs.cultureops.greentech

import java.io.IOException
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.temporal.ChronoUnit
import org.json.JSONObject

internal data class GreenTechSatelliteScene(
    val id: String,
    val acquiredAt: String,
    val cloudCoverPercent: Double?,
    val platform: String,
    val browserUrl: String,
)

internal data class GreenTechNdviPreview(
    val png: ByteArray,
    val meanNdvi: Double?,
    val validPixelPercent: Double?,
    val cloudCoverScenePercent: Double?,
    val cloudMaskApplied: Boolean,
    val acquiredAt: String,
    val source: String,
)

internal class GreenTechSatelliteReader(
    projectUrl: String,
    private val publishableKey: String,
    private val transport: GreenTechRestTransport = UrlConnectionGreenTechRestTransport(),
) {
    private val baseUrl = projectUrl.trimEnd('/')

    fun search(
        accessToken: String,
        locationId: String,
        startDate: String,
        endDate: String,
        maxCloudCover: Double = 80.0,
        limit: Int = 10,
    ): List<GreenTechSatelliteScene> {
        require(accessToken.isNotBlank()) { "An authenticated access token is required." }
        require(locationId.isNotBlank()) { "A GreenTech site is required." }
        require(baseUrl.startsWith("https://") && publishableKey.isNotBlank()) {
            "Supabase project configuration is invalid."
        }
        val start = parseDate(startDate)
        val end = parseDate(endDate)
        require(!start.isAfter(end) && end.isBefore(LocalDate.now(ZoneOffset.UTC))) {
            "Sentinel-2 search requires a valid historical date window."
        }
        require(ChronoUnit.DAYS.between(start, end) + 1 <= MAX_DAYS) {
            "Sentinel-2 search is limited to 180 days."
        }
        require(maxCloudCover.isFinite() && maxCloudCover in 0.0..100.0) {
            "Maximum cloud cover must be between 0 and 100 percent."
        }
        require(limit in 1..20) { "Sentinel-2 result limit must be between 1 and 20." }

        val body = JSONObject()
            .put("location_id", locationId)
            .put("start_date", startDate)
            .put("end_date", endDate)
            .put("max_cloud_cover", maxCloudCover)
            .put("limit", limit)
            .toString()
        val response = transport.post(
            "$baseUrl/functions/v1/copernicus-sentinel-catalogue",
            publishableKey,
            accessToken,
            body,
        )
        if (response.statusCode !in 200..299) {
            throw IOException("The Copernicus Sentinel-2 catalogue is unavailable or access was denied.")
        }
        return runCatching {
            val payload = JSONObject(response.body)
            if (!payload.optBoolean("ok")) throw IOException("The Copernicus catalogue rejected the request.")
            val scenes = payload.optJSONArray("scenes") ?: return@runCatching emptyList()
            (0 until scenes.length()).mapNotNull { index ->
                val scene = scenes.optJSONObject(index) ?: return@mapNotNull null
                val id = scene.optString("id").takeIf { it.isNotBlank() } ?: return@mapNotNull null
                val cloud = if (scene.isNull("cloud_cover_percent")) null
                    else scene.optDouble("cloud_cover_percent", Double.NaN).takeIf { it.isFinite() }
                val browserUrl = scene.optString("browser_url")
                GreenTechSatelliteScene(
                    id = id,
                    acquiredAt = scene.optString("acquired_at"),
                    cloudCoverPercent = cloud,
                    platform = scene.optString("platform").ifBlank { "Sentinel-2" },
                    browserUrl = browserUrl,
                )
            }
        }.getOrElse {
            throw IOException("The Copernicus catalogue returned an invalid response.", it)
        }
    }


    fun previewNdvi(
        accessToken: String,
        locationId: String,
        date: String,
    ): GreenTechNdviPreview {
        require(accessToken.isNotBlank()) { "An authenticated access token is required." }
        require(locationId.isNotBlank()) { "A GreenTech site is required." }
        require(baseUrl.startsWith("https://") && publishableKey.isNotBlank()) {
            "Supabase project configuration is invalid."
        }
        val acquisitionDate = parseDate(date)
        require(acquisitionDate.isBefore(LocalDate.now(ZoneOffset.UTC))) {
            "NDVI preview requires a completed acquisition date."
        }
        val body = JSONObject()
            .put("location_id", locationId)
            .put("date", date)
            .put("mode", "ndvi")
            .toString()
        val response = transport.postBinary(
            "$baseUrl/functions/v1/earth-search-sentinel2-ndvi-preview",
            publishableKey,
            accessToken,
            body,
        )
        val pngSignature = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
        val hasPngSignature = response.png.size >= pngSignature.size &&
            pngSignature.indices.all { response.png[it] == pngSignature[it] }
        if (response.statusCode !in 200..299 || response.contentType != "image/png" || !hasPngSignature) {
            throw IOException("The Sentinel-2 NDVI raster preview is unavailable.")
        }
        val stats = runCatching {
            JSONObject(response.headers["X-NDVI-Stats"].orEmpty())
        }.getOrElse { JSONObject() }
        fun optionalStat(name: String): Double? =
            stats.optDouble(name, Double.NaN).takeIf { it.isFinite() }
        return GreenTechNdviPreview(
            png = response.png,
            meanNdvi = optionalStat("mean_ndvi"),
            validPixelPercent = optionalStat("valid_pixel_percent"),
            cloudCoverScenePercent = optionalStat("cloud_cover_scene_percent"),
            cloudMaskApplied = stats.optBoolean("cloud_mask_applied"),
            acquiredAt = response.headers["X-Image-Date"].orEmpty(),
            source = response.headers["X-Image-Source"].orEmpty(),
        )
    }

    private fun parseDate(value: String): LocalDate = try {
        LocalDate.parse(value)
    } catch (error: Exception) {
        throw IllegalArgumentException("A valid ISO date is required.", error)
    }

    private companion object {
        const val MAX_DAYS = 180L
    }
}
