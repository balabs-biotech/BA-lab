package com.balabs.cultureops.shared

import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL

internal data class HttpResult(val statusCode: Int, val body: String)

internal interface SupabaseHttpTransport {
    @Throws(IOException::class)
    fun post(url: String, publishableKey: String, jsonBody: String): HttpResult
}

/**
 * Supabase Auth refresh-token grant. Only the public publishable key and the user's
 * refresh token are sent; service-role credentials are never accepted or embedded here.
 */
internal class SupabaseHttpRefreshClient(
    projectUrl: String,
    private val publishableKey: String,
    private val transport: SupabaseHttpTransport = UrlConnectionSupabaseHttpTransport(),
) : SupabaseRefreshClient {
    private val baseUrl = projectUrl.trimEnd('/')
    private val configurationValid = isValidProjectUrl(baseUrl) && publishableKey.isNotBlank()

    override fun refresh(refreshToken: String): RefreshResult {
        if (!configurationValid || refreshToken.isBlank()) return RefreshResult.Rejected

        val requestBody = JSONObject().put("refresh_token", refreshToken).toString()
        val response = try {
            transport.post(
                "$baseUrl/auth/v1/token?grant_type=refresh_token",
                publishableKey,
                requestBody,
            )
        } catch (_: IOException) {
            return RefreshResult.NetworkFailure
        } catch (_: RuntimeException) {
            return RefreshResult.NetworkFailure
        }

        return when (response.statusCode) {
            200 -> parseTokens(response.body)
            400, 401, 403 -> RefreshResult.Rejected
            408, 425, 429 -> RefreshResult.NetworkFailure
            in 500..599 -> RefreshResult.NetworkFailure
            else -> RefreshResult.Rejected
        }
    }

    private fun parseTokens(body: String): RefreshResult {
        return try {
            val payload = JSONObject(body)
            val accessToken = payload.optString("access_token")
            val refreshToken = payload.optString("refresh_token")
            if (accessToken.isBlank() || refreshToken.isBlank()) {
                RefreshResult.Rejected
            } else {
                RefreshResult.Success(SessionTokens(accessToken, refreshToken))
            }
        } catch (_: Exception) {
            RefreshResult.Rejected
        }
    }

    private fun isValidProjectUrl(value: String): Boolean {
        return runCatching {
            val uri = URI(value)
            uri.scheme.equals("https", ignoreCase = true) &&
                !uri.host.isNullOrBlank() &&
                uri.userInfo == null &&
                (uri.path.isNullOrEmpty() || uri.path == "/") &&
                uri.query == null &&
                uri.fragment == null
        }.getOrDefault(false)
    }
}

private class UrlConnectionSupabaseHttpTransport : SupabaseHttpTransport {
    override fun post(url: String, publishableKey: String, jsonBody: String): HttpResult {
        val connection = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = CONNECT_TIMEOUT_MS
            readTimeout = READ_TIMEOUT_MS
            doOutput = true
            setRequestProperty("apikey", publishableKey)
            setRequestProperty("Content-Type", "application/json")
            setRequestProperty("Accept", "application/json")
        }
        try {
            connection.outputStream.use { output ->
                output.write(jsonBody.toByteArray(Charsets.UTF_8))
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val body = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            return HttpResult(status, body)
        } finally {
            connection.disconnect()
        }
    }

    private companion object {
        const val CONNECT_TIMEOUT_MS = 10_000
        const val READ_TIMEOUT_MS = 15_000
    }
}
