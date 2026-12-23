package com.balabs.cultureops.shared

import org.json.JSONObject
import java.io.IOException
import java.net.URI

/** Password grant outcome; tokens are passed directly to the Rust-backed session coordinator. */
sealed interface PasswordSignInResult {
    data class Success(val tokens: SessionTokens) : PasswordSignInResult
    data object Rejected : PasswordSignInResult
    data object NetworkFailure : PasswordSignInResult
}

/**
 * Exchanges user credentials for a Supabase session using only the public publishable key.
 * The caller must pass returned tokens to SupabaseSessionOperationRunner.establish(), which
 * validates identity and organization scope in Rust before storing the refresh token.
 */
class SupabasePasswordAuthClient private constructor(
    projectUrl: String,
    private val publishableKey: String,
    private val transport: SupabaseHttpTransport,
) {
    constructor(projectUrl: String, publishableKey: String) : this(
        projectUrl,
        publishableKey,
        UrlConnectionSupabaseHttpTransportForPassword(),
    )

    internal constructor(
        projectUrl: String,
        publishableKey: String,
        transport: SupabaseHttpTransport,
    ) : this(projectUrl, publishableKey, transport, true)

    private constructor(
        projectUrl: String,
        publishableKey: String,
        transport: SupabaseHttpTransport,
        @Suppress("UNUSED_PARAMETER") testable: Boolean,
    ) : this(projectUrl, publishableKey, transport)

    private val baseUrl = projectUrl.trimEnd('/')
    private val configurationValid = isValidProjectUrl(baseUrl) && publishableKey.isNotBlank()

    fun signIn(email: String, password: String): PasswordSignInResult {
        val normalizedEmail = email.trim()
        if (!configurationValid || normalizedEmail.isBlank() || password.isBlank()) {
            return PasswordSignInResult.Rejected
        }

        val body = JSONObject()
            .put("email", normalizedEmail)
            .put("password", password)
            .toString()
        val response = try {
            transport.post(
                "$baseUrl/auth/v1/token?grant_type=password",
                publishableKey,
                body,
            )
        } catch (_: IOException) {
            return PasswordSignInResult.NetworkFailure
        } catch (_: RuntimeException) {
            return PasswordSignInResult.NetworkFailure
        }

        return when (response.statusCode) {
            200 -> parseTokens(response.body)
            400, 401, 403 -> PasswordSignInResult.Rejected
            408, 425, 429 -> PasswordSignInResult.NetworkFailure
            in 500..599 -> PasswordSignInResult.NetworkFailure
            else -> PasswordSignInResult.Rejected
        }
    }

    private fun parseTokens(body: String): PasswordSignInResult {
        return try {
            val payload = JSONObject(body)
            val accessToken = payload.optString("access_token")
            val refreshToken = payload.optString("refresh_token")
            if (accessToken.isBlank() || refreshToken.isBlank()) {
                PasswordSignInResult.Rejected
            } else {
                PasswordSignInResult.Success(SessionTokens(accessToken, refreshToken))
            }
        } catch (_: Exception) {
            PasswordSignInResult.Rejected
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

/** Same bounded URLConnection transport as refresh; kept private to this module. */
private class UrlConnectionSupabaseHttpTransportForPassword : SupabaseHttpTransport {
    override fun post(url: String, publishableKey: String, jsonBody: String): HttpResult {
        val connection = (java.net.URL(url).openConnection() as java.net.HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = 10_000
            readTimeout = 15_000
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
}
