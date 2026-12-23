package com.balabs.cultureops.greentech

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import org.json.JSONArray
import org.json.JSONObject

internal data class GreenTechSite(
    val id: String,
    val name: String,
    val code: String,
    val locationType: String,
    val latitude: Double?,
    val longitude: Double?,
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

    fun list(accessToken: String, organizationId: String): List<GreenTechSite> {
        require(accessToken.isNotBlank()) { "An authenticated access token is required." }
        require(organizationId.isNotBlank()) { "An active organization is required." }
        require(baseUrl.startsWith("https://") && publishableKey.isNotBlank()) {
            "Supabase project configuration is invalid."
        }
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
    override fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse =
        execute("GET", url, publishableKey, accessToken, null)

    override fun post(
        url: String,
        publishableKey: String,
        accessToken: String,
        jsonBody: String,
    ): GreenTechRestResponse = execute("POST", url, publishableKey, accessToken, jsonBody)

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
