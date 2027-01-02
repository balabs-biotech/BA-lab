package com.balabs.cultureops.shared

/** Refresh-token storage boundary; implementations must persist only encrypted refresh tokens. */
internal interface RefreshTokenStore {
    fun save(refreshToken: String)
    fun restore(): String?
    fun clear()
}

/**
 * Last server-validated identity used only to partition local data while offline.
 * It is never a credential and must never authorize a remote operation.
 */
data class LocalOperationIdentity(
    val userId: String,
    val organizationId: String,
) {
    init {
        require(userId.isNotBlank() && userId.length <= MAX_SCOPE_ID_LENGTH) {
            "local identity user ID is invalid"
        }
        require(organizationId.isNotBlank() && organizationId.length <= MAX_SCOPE_ID_LENGTH) {
            "local identity organization ID is invalid"
        }
    }

    private companion object {
        const val MAX_SCOPE_ID_LENGTH = 256
    }
}

internal interface LocalOperationIdentityStore {
    fun save(identity: LocalOperationIdentity)
    fun restore(): LocalOperationIdentity?
    fun clear()
}

data class SessionTokens(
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
    data object Unavailable : SessionValidation
}

internal interface SupabaseSessionValidator {
    /** Must validate the access token and derive organization scope server-side. */
    fun validate(accessToken: String): SessionValidation
}

sealed interface SessionState {
    data object SignedOut : SessionState
    data object Offline : SessionState
    data object ReauthenticationRequired : SessionState
    data class Authenticated(val userId: String, val organizationId: String) : SessionState
}

/**
 * Coordinates refresh-token rotation and server-side identity validation.
 * The access token is deliberately held only in this object's memory and is never returned
 * as part of SessionState. Cached local identity is a local partition key only.
 */
internal class SupabaseSessionCoordinator(
    private val refreshTokens: RefreshTokenStore,
    private val refreshClient: SupabaseRefreshClient,
    private val validator: SupabaseSessionValidator,
    private val localIdentities: LocalOperationIdentityStore,
) {
    private var accessToken: String? = null
    private var localIdentityAvailable = false

    @Synchronized
    fun restore(): SessionState {
        accessToken = null
        localIdentityAvailable = false
        val storedRefreshToken = refreshTokens.restore() ?: run {
            localIdentities.clear()
            return SessionState.SignedOut
        }
        return when (val result = refreshClient.refresh(storedRefreshToken)) {
            is RefreshResult.Success -> activate(result.tokens, preserveLocalIdentityOnUnavailable = true)
            RefreshResult.Rejected -> rejectAndClear()
            // Keep the last validated local partition, but never retain an access token.
            RefreshResult.NetworkFailure -> {
                localIdentityAvailable = localIdentities.restore() != null
                SessionState.Offline
            }
        }
    }

    /** Completes a password/OAuth sign-in response after validating its access token. */
    @Synchronized
    fun establish(tokens: SessionTokens): SessionState {
        accessToken = null
        localIdentityAvailable = false
        return activate(tokens, preserveLocalIdentityOnUnavailable = false)
    }

    @Synchronized
    fun logout(): SessionState {
        accessToken = null
        localIdentityAvailable = false
        clearPersistedSession()
        return SessionState.SignedOut
    }

    /** Internal bridge for protected requests; null means the request must remain locked. */
    @Synchronized
    fun accessTokenForProtectedRequest(): String? = accessToken

    /**
     * Returns the cached scope for local partitioning. Callers must not use it to authorize
     * remote requests; those still require a current access token and server-side validation.
     */
    @Synchronized
    fun localOperationIdentity(): LocalOperationIdentity? =
        if (localIdentityAvailable) localIdentities.restore() else null

    private fun activate(
        tokens: SessionTokens,
        preserveLocalIdentityOnUnavailable: Boolean,
    ): SessionState {
        if (tokens.accessToken.isBlank() || tokens.refreshToken.isBlank()) {
            return rejectAndClear()
        }
        return when (val validation = validator.validate(tokens.accessToken)) {
            is SessionValidation.Valid -> {
                val identity = LocalOperationIdentity(validation.userId, validation.organizationId)
                // Persist the rotated refresh token first: losing it after server-side rotation
                // would strand the session if the local identity cache is temporarily unwritable.
                try {
                    refreshTokens.save(tokens.refreshToken)
                } catch (error: Exception) {
                    localIdentities.clear()
                    throw error
                }

                // The local partition cache is a convenience, not an authentication prerequisite.
                // If its write fails, remove any previous account's scope and keep online auth
                // available; offline local operations remain disabled until a later validated save.
                localIdentityAvailable = try {
                    localIdentities.save(identity)
                    true
                } catch (_: Exception) {
                    localIdentities.clear()
                    false
                }
                accessToken = tokens.accessToken
                SessionState.Authenticated(validation.userId, validation.organizationId)
            }
            SessionValidation.Rejected -> rejectAndClear()
            SessionValidation.Unavailable -> {
                // Refresh-token rotation may already have happened. Persist the new token,
                // but do not activate network access without validated organization scope.
                refreshTokens.save(tokens.refreshToken)
                accessToken = null
                if (preserveLocalIdentityOnUnavailable) {
                    localIdentityAvailable = localIdentities.restore() != null
                } else {
                    localIdentities.clear()
                    localIdentityAvailable = false
                }
                SessionState.Offline
            }
        }
    }

    private fun rejectAndClear(): SessionState {
        accessToken = null
        localIdentityAvailable = false
        clearPersistedSession()
        return SessionState.ReauthenticationRequired
    }
    /** Attempts to clear both records even if one backing-store write fails. */
    private fun clearPersistedSession() {
        var failure: Exception? = null
        try {
            refreshTokens.clear()
        } catch (error: Exception) {
            failure = error
        }
        try {
            localIdentities.clear()
        } catch (error: Exception) {
            if (failure == null) failure = error
        }
        failure?.let { throw it }
    }
}
