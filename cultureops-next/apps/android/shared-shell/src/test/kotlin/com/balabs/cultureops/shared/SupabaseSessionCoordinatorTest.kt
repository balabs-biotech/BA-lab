package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SupabaseSessionCoordinatorTest {
    @Test
    fun restoresByRotatingRefreshTokenThenValidatingAccessToken() {
        val vault = FakeVault("refresh-old")
        val auth = FakeAuth(RefreshResult.Success(SessionTokens("access-new", "refresh-new")))
        val validator = FakeValidator(SessionValidation.Valid("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(vault, auth, validator)

        assertEquals(SessionState.Authenticated("user-1", "org-1"), coordinator.restore())
        assertEquals("refresh-new", vault.token)
        assertEquals("access-new", coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun missingRefreshTokenStartsSignedOut() {
        val coordinator = SupabaseSessionCoordinator(FakeVault(null), FakeAuth(), FakeValidator())

        assertEquals(SessionState.SignedOut, coordinator.restore())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun networkFailurePreservesRefreshTokenButDoesNotExposeProtectedSession() {
        val vault = FakeVault("refresh-stored")
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(RefreshResult.NetworkFailure),
            FakeValidator(),
        )

        assertEquals(SessionState.Offline, coordinator.restore())
        assertEquals("refresh-stored", vault.token)
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun rejectedRefreshClearsVaultAndRequiresSignIn() {
        val vault = FakeVault("refresh-revoked")
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(RefreshResult.Rejected),
            FakeValidator(),
        )

        assertEquals(SessionState.ReauthenticationRequired, coordinator.restore())
        assertNull(vault.token)
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun failedIdentityValidationNeverActivatesOrPersistsSession() {
        val vault = FakeVault(null)
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(),
            FakeValidator(SessionValidation.Rejected),
        )

        assertEquals(
            SessionState.ReauthenticationRequired,
            coordinator.establish(SessionTokens("access", "refresh")),
        )
        assertNull(vault.token)
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun logoutClearsRefreshTokenAndInMemoryAccessToken() {
        val vault = FakeVault(null)
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(),
            FakeValidator(SessionValidation.Valid("user", "org")),
        )
        coordinator.establish(SessionTokens("access", "refresh"))

        assertEquals(SessionState.SignedOut, coordinator.logout())
        assertNull(vault.token)
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    private class FakeVault(var token: String?) : RefreshTokenStore {
        override fun save(refreshToken: String) { token = refreshToken }
        override fun restore(): String? = token
        override fun clear() { token = null }
    }

    private class FakeAuth(
        private val result: RefreshResult = RefreshResult.NetworkFailure,
    ) : SupabaseRefreshClient {
        override fun refresh(refreshToken: String): RefreshResult = result
    }

    private class FakeValidator(
        private val result: SessionValidation = SessionValidation.Rejected,
    ) : SupabaseSessionValidator {
        override fun validate(accessToken: String): SessionValidation = result
    }
}
