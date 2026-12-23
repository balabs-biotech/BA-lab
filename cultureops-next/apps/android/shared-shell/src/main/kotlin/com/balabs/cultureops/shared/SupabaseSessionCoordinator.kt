package com.balabs.cultureops.shared

/** Refresh-token storage boundary; implementations must persist only encrypted refresh tokens. */
internal interface RefreshTokenStore {
    fun save(refreshToken: String)
    fun restore(): String?
    fun clear()
}

internal data class SessionTokens(
    val accessToken: String,
    val refreshToken: String,
)

internal sealed interface RefreshResult {
    data class Success(val tokens: SessionTokens) : RefreshResult
    data object Rejected : RefreshResult
    data object NetworkFailure : RefreshResult
}

internal interface SupabaseRefreshClient {
    fun refresh(refreshToken: String): RefreshResult
}

internal sealed interface SessionValidation {
    data class Valid(val userId: String, val organizationId: String) : SessionValidation
    data object Rejected : SessionValidation
}

internal interface SupabaseSessionValidator {
    /** Must validate the access token and derive organization scope server-side. */
    fun validate(accessToken: String): SessionValidation
}

internal sealed interface SessionState {
    data object SignedOut : SessionState
    data object Offline : SessionState
    data object ReauthenticationRequired : SessionState
    data class Authenticated(val userId: String, val organizationId: String) : SessionState
}

/**
 * Coordinates refresh-token rotation and server-side identity validation.
 * The access token is deliberately held only in this object's memory and is never returned
 * as part of SessionState.
 */
internal class SupabaseSessionCoordinator(
    private val refreshTokens: RefreshTokenStore,
    private val refreshClient: SupabaseRefreshClient,
    private val validator: SupabaseSessionValidator,
) {
    private var accessToken: String? = null

    @Synchronized
    fun restore(): SessionState {
        accessToken = null
        val storedRefreshToken = refreshTokens.restore() ?: return SessionState.SignedOut
        return when (val result = refreshClient.refresh(storedRefreshToken)) {
            is RefreshResult.Success -> activate(result.tokens)
            RefreshResult.Rejected -> rejectAndClear()
            RefreshResult.NetworkFailure -> SessionState.Offline
        }
    }

    /** Completes a password/OAuth sign-in response after validating its access token. */
    @Synchronized
    fun establish(tokens: SessionTokens): SessionState {
        accessToken = null
        return activate(tokens)
    }

    @Synchronized
    fun logout(): SessionState {
        accessToken = null
        refreshTokens.clear()
        return SessionState.SignedOut
    }

    /** Internal bridge for protected requests; null means the request must remain locked. */
    @Synchronized
    fun accessTokenForProtectedRequest(): String? = accessToken

    private fun activate(tokens: SessionTokens): SessionState {
        if (tokens.accessToken.isBlank() || tokens.refreshToken.isBlank()) {
            return rejectAndClear()
        }
        return when (val validation = validator.validate(tokens.accessToken)) {
            is SessionValidation.Valid -> {
                // Persist the rotated refresh token only after server-side identity validation.
                refreshTokens.save(tokens.refreshToken)
                accessToken = tokens.accessToken
                SessionState.Authenticated(validation.userId, validation.organizationId)
            }
            SessionValidation.Rejected -> rejectAndClear()
        }
    }

    private fun rejectAndClear(): SessionState {
        accessToken = null
        refreshTokens.clear()
        return SessionState.ReauthenticationRequired
    }
}
