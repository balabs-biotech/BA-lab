package com.balabs.cultureops.greentech

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.time.LocalDate
import java.time.ZoneOffset
import org.json.JSONArray
import org.json.JSONObject
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType

internal data class GreenTechSite(
    val id: String,
    val name: String,
    val code: String,
    val locationType: String,
    val latitude: Double?,
    val longitude: Double?,
)

internal data class GreenTechFieldNote(
    val id: String,
    val title: String,
    val description: String,
    val category: String,
    val observedAt: String?,
    val inputMethod: String,
    val createdAt: String? = null,
)

internal data class GreenTechRestResponse(val statusCode: Int, val body: String)

internal data class GreenTechBinaryRestResponse(
    val statusCode: Int,
    val png: ByteArray,
    val contentType: String,
    val headers: Map<String, String>,
)

internal interface GreenTechRestTransport {
    fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse
    fun post(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechRestResponse = throw UnsupportedOperationException("POST is not supported by this transport.")
    fun patch(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechRestResponse = throw UnsupportedOperationException("PATCH is not supported by this transport.")
    fun postBinary(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechBinaryRestResponse = throw UnsupportedOperationException("Binary POST is not supported by this transport.")
}

/** User-scoped PostgREST reader. RLS remains authoritative; organization_id is an additional scope filter. */
internal class GreenTechSiteReader(
    projectUrl: String,
    private val publishableKey: String,
    private val transport: GreenTechRestTransport = UrlConnectionGreenTechRestTransport(),
) {
    private val baseUrl = projectUrl.trimEnd('/')
    fun create(
        accessToken: String,
        organizationId: String,
        code: String,
        name: String,
        locationType: String = "farm",
        latitude: Double? = null,
        longitude: Double? = null,
        metadata: JSONObject = JSONObject(),
    ): GreenTechSite {
        requireSessionAndOrganization(accessToken, organizationId)
        val cleanCode = code.trim()
        val cleanName = name.trim()
        val cleanType = locationType.trim()
        require(cleanCode.isNotBlank() && cleanName.isNotBlank() && cleanType.isNotBlank()) {
            "The site code, name, and type are required."
        }
        require(listOf(cleanCode, cleanName, cleanType).none { value -> value.any { it.isISOControl() } }) {
            "The site details contain invalid control characters."
        }
        require((latitude == null) == (longitude == null)) {
            "Latitude and longitude must be provided together."
        }
        if (latitude != null && longitude != null) {
            require(latitude.isFinite() && latitude in -90.0..90.0 &&
                longitude.isFinite() && longitude in -180.0..180.0) {
                "The geographic coordinates are invalid."
            }
        }
        val body = JSONObject()
            .put("organization_id", organizationId)
            .put("code", cleanCode)
            .put("name", cleanName)
            .put("location_type", cleanType)
            .put("latitude", latitude ?: JSONObject.NULL)
            .put("longitude", longitude ?: JSONObject.NULL)
            .put("coordinate_source", if (latitude != null) "user_confirmed" else JSONObject.NULL)
            .put("metadata", metadata)
        val response = transport.post(
            "$baseUrl/rest/v1/locations?select=id,name,code,location_type,latitude,longitude",
            publishableKey,
            accessToken,
            body.toString(),
        )
        if (response.statusCode !in 200..299) throw IOException("The GreenTech site could not be created.")
        return parseSingleSite(response.body)
    }

    fun listFieldNotes(
        accessToken: String,
        organizationId: String,
        locationId: String,
    ): List<GreenTechFieldNote> {
        requireSessionAndOrganization(accessToken, organizationId)
        require(locationId.isNotBlank()) { "An active site is required." }
        val encodedOrganization = URLEncoder.encode(organizationId, Charsets.UTF_8.name())
        val encodedLocation = URLEncoder.encode(locationId, Charsets.UTF_8.name())
        val query = "select=id,title,description,category,observed_at,input_method,created_at" +
            "&organization_id=eq.$encodedOrganization&location_id=eq.$encodedLocation" +
            "&order=observed_at.desc.nullslast,created_at.desc&limit=100"
        val response = transport.get("$baseUrl/rest/v1/greentech_field_notes?$query", publishableKey, accessToken)
        if (response.statusCode !in 200..299) throw IOException("The GreenTech field journal is unavailable.")
        return runCatching {
            val rows = JSONArray(response.body)
            (0 until rows.length()).mapNotNull { index ->
                val row = rows.optJSONObject(index) ?: return@mapNotNull null
                val id = row.optString("id").takeIf(String::isNotBlank) ?: return@mapNotNull null
                GreenTechFieldNote(
                    id = id,
                    title = row.optString("title"),
                    description = row.optString("description"),
                    category = row.optString("category", "general"),
                    observedAt = row.optString("observed_at").takeIf { it.isNotBlank() && it != "null" },
                    inputMethod = row.optString("input_method", "manual"),
                    createdAt = row.optString("created_at").takeIf { it.isNotBlank() && it != "null" },
                )
            }
        }.getOrElse { throw IOException("The GreenTech field journal returned invalid data.", it) }
    }

    fun createFieldNote(
        accessToken: String,
        organizationId: String,
        locationId: String,
        title: String,
        description: String,
        category: String = "general",
        observedAt: String? = null,
        inputMethod: String = "external_llm",
    ): String {
        requireSessionAndOrganization(accessToken, organizationId)
        require(locationId.isNotBlank()) { "An active site is required for a field note." }
        val cleanTitle = title.trim()
        val cleanDescription = description.trim()
        require(cleanTitle.isNotBlank() && cleanTitle.length <= 120 &&
            cleanDescription.isNotBlank() && cleanDescription.length <= 4000) {
            "The field note title or description is invalid."
        }
        require(listOf(cleanTitle, cleanDescription).none { value -> value.any { it.isISOControl() } }) {
            "The field note contains invalid control characters."
        }
        require(category in setOf("general", "crop", "soil", "water", "weather", "equipment", "other")) {
            "The field note category is not recognized."
        }
        require(inputMethod in setOf("manual", "external_llm")) { "The field note input method is invalid." }
        val observedAtTimestamp = observedAt?.let { date ->
            val parsed = runCatching { LocalDate.parse(date) }.getOrElse {
                throw IllegalArgumentException("The field note date must use YYYY-MM-DD.")
            }
            parsed.atStartOfDay().toInstant(ZoneOffset.UTC).toString()
        }
        val body = JSONObject()
            .put("organization_id", organizationId)
            .put("location_id", locationId)
            .put("title", cleanTitle)
            .put("description", cleanDescription)
            .put("category", category)
            .put("observed_at", observedAtTimestamp ?: JSONObject.NULL)
            .put("input_method", inputMethod)
            .put("metadata", JSONObject().put(
                "origin",
                if (inputMethod == "external_llm") "external_llm_user_confirmed" else "manual_user_entered",
            ))
        val response = transport.post(
            "$baseUrl/rest/v1/greentech_field_notes?select=id",
            publishableKey,
            accessToken,
            body.toString(),
        )
        if (response.statusCode !in 200..299) throw IOException("The GreenTech field note could not be saved.")
        return runCatching {
            val rows = JSONArray(response.body)
            require(rows.length() == 1)
            rows.getJSONObject(0).getString("id")
        }.getOrElse { throw IOException("The field note response is invalid.", it) }
    }

    fun updateCoordinates(
        accessToken: String,
        organizationId: String,
        siteId: String,
        latitude: Double?,
        longitude: Double?,
    ): GreenTechSite {
        requireSessionAndOrganization(accessToken, organizationId)
        require(siteId.isNotBlank()) { "An active site is required." }
        require(latitude != null && longitude != null) {
            "Latitude and longitude must be confirmed together."
        }
        require(latitude.isFinite() && latitude in -90.0..90.0 &&
            longitude.isFinite() && longitude in -180.0..180.0) {
            "The geographic coordinates are invalid."
        }
        val encodedOrganization = URLEncoder.encode(organizationId, Charsets.UTF_8.name())
        val encodedSite = URLEncoder.encode(siteId, Charsets.UTF_8.name())
        val body = JSONObject()
            .put("latitude", latitude)
            .put("longitude", longitude)
            .put("coordinate_source", "user_confirmed")
        val response = transport.patch(
            "$baseUrl/rest/v1/locations?organization_id=eq.$encodedOrganization&id=eq.$encodedSite&select=id,name,code,location_type,latitude,longitude",
            publishableKey,
            accessToken,
            body.toString(),
        )
        if (response.statusCode !in 200..299) throw IOException("The GreenTech site coordinates could not be saved.")
        return parseSingleSite(response.body)
    }

    private fun requireSessionAndOrganization(accessToken: String, organizationId: String) {
        require(accessToken.isNotBlank()) { "An authenticated access token is required." }
        require(organizationId.isNotBlank()) { "An active organization is required." }
        require(baseUrl.startsWith("https://") && publishableKey.isNotBlank()) {
            "Supabase project configuration is invalid."
        }
    }

    private fun parseSingleSite(body: String): GreenTechSite = runCatching {
        val rows = JSONArray(body)
        require(rows.length() == 1) { "The site response is empty or ambiguous." }
        val row = rows.getJSONObject(0)
        GreenTechSite(
            id = row.getString("id"),
            name = row.getString("name"),
            code = row.optString("code"),
            locationType = row.optString("location_type"),
            latitude = row.optionalDouble("latitude"),
            longitude = row.optionalDouble("longitude"),
        )
    }.getOrElse {
        throw IOException("The GreenTech site write returned an invalid response.", it)
    }

    fun list(accessToken: String, organizationId: String): List<GreenTechSite> {
        requireSessionAndOrganization(accessToken, organizationId)
        val encodedOrganization = URLEncoder.encode(organizationId, Charsets.UTF_8.name())
        val query = "select=id,name,code,location_type,latitude,longitude" +
            "&organization_id=eq.$encodedOrganization&order=name.asc"
        val response = transport.get("$baseUrl/rest/v1/locations?$query", publishableKey, accessToken)
        if (response.statusCode !in 200..299) {
            throw IOException(
                when (response.statusCode) {
                    401, 403 -> "The current session cannot read this organization's sites."
                    else -> "The GreenTech site register is unavailable."
                },
            )
        }
        return runCatching {
            val rows = JSONArray(response.body)
            (0 until rows.length()).mapNotNull { index ->
                val row = rows.optJSONObject(index) ?: return@mapNotNull null
                val id = row.optString("id").takeIf(String::isNotBlank) ?: return@mapNotNull null
                val name = row.optString("name").takeIf(String::isNotBlank) ?: return@mapNotNull null
                GreenTechSite(
                    id = id,
                    name = name,
                    code = row.optString("code"),
                    locationType = row.optString("location_type"),
                    latitude = row.optionalDouble("latitude"),
                    longitude = row.optionalDouble("longitude"),
                )
            }
        }.getOrElse {
            throw IOException("The GreenTech site register returned an invalid response.", it)
        }
    }

    private fun JSONObject.optionalDouble(key: String): Double? {
        if (isNull(key)) return null
        return optDouble(key, Double.NaN).takeIf { it.isFinite() }
    }
}

internal class UrlConnectionGreenTechRestTransport : GreenTechRestTransport {
    private val httpClient = OkHttpClient()
    override fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse =
        execute("GET", url, publishableKey, accessToken, null)

    override fun post(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechRestResponse = execute("POST", url, publishableKey, accessToken, jsonBody)

    override fun patch(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechRestResponse = execute("PATCH", url, publishableKey, accessToken, jsonBody)

    override fun postBinary(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechBinaryRestResponse {
        val connection = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = 15_000
            readTimeout = 60_000
            doOutput = true
            setRequestProperty("apikey", publishableKey)
            setRequestProperty("Authorization", "Bearer $accessToken")
            setRequestProperty("Content-Type", "application/json")
            setRequestProperty("Accept", "image/png")
        }
        try {
            connection.outputStream.use { it.write(jsonBody.toByteArray(Charsets.UTF_8)) }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val bytes = stream?.use { it.readBytes() } ?: byteArrayOf()
            val headers = listOf("X-NDVI-Stats", "X-Image-Date", "X-Image-Source", "X-Geo-Bounds")
                .mapNotNull { name -> connection.getHeaderField(name)?.let { name to it } }
                .toMap()
            return GreenTechBinaryRestResponse(
                status,
                bytes,
                connection.contentType.orEmpty().substringBefore(';').trim(),
                headers,
            )
        } finally {
            connection.disconnect()
        }
    }

    private fun execute(
        method: String,
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String?,
    ): GreenTechRestResponse {
        if (method == "PATCH") {
            val requestBody = jsonBody.orEmpty().toRequestBody("application/json; charset=utf-8".toMediaType())
            val request = Request.Builder()
                .url(url)
                .header("apikey", publishableKey)
                .header("Authorization", "Bearer $accessToken")
                .header("Accept", "application/json")
                .header("Prefer", "return=representation")
                .patch(requestBody)
                .build()
            return httpClient.newCall(request).execute().use { response ->
                GreenTechRestResponse(response.code, response.body?.string().orEmpty())
            }
        }
        val connection = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 10_000
            readTimeout = 15_000
            setRequestProperty("apikey", publishableKey)
            setRequestProperty("Authorization", "Bearer $accessToken")
            setRequestProperty("Accept", "application/json")
            if (jsonBody != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json")
                if (method == "POST" || method == "PATCH") setRequestProperty("Prefer", "return=representation")
            }
        }
        try {
            if (jsonBody != null) {
                connection.outputStream.use { it.write(jsonBody.toByteArray(Charsets.UTF_8)) }
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val body = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            return GreenTechRestResponse(status, body)
        } finally {
            connection.disconnect()
        }
    }
}
