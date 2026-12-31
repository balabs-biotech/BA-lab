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
        val coordinator = SupabaseSessionCoordinator(vault, auth, validator, FakeLocalIdentityStore(null))

        assertEquals(SessionState.Authenticated("user-1", "org-1"), coordinator.restore())
        assertEquals("refresh-new", vault.token)
        assertEquals("access-new", coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun missingRefreshTokenStartsSignedOut() {
        val coordinator = SupabaseSessionCoordinator(FakeVault(null), FakeAuth(), FakeValidator(), FakeLocalIdentityStore(null))

        assertEquals(SessionState.SignedOut, coordinator.restore())
        assertNull(coordinator.localOperationIdentity())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun networkFailurePreservesRefreshTokenButDoesNotExposeProtectedSession() {
        val vault = FakeVault("refresh-stored")
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(RefreshResult.NetworkFailure),
            FakeValidator(),
            FakeLocalIdentityStore(null),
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
            FakeLocalIdentityStore(null),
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
            FakeLocalIdentityStore(null),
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
            FakeLocalIdentityStore(null),
        )
        coordinator.establish(SessionTokens("access", "refresh"))

        assertEquals(SessionState.SignedOut, coordinator.logout())
        assertNull(vault.token)
        assertNull(coordinator.accessTokenForProtectedRequest())
    }


    @Test
    fun offlineRestoreRetainsLastServerValidatedIdentityForLocalPartitioningOnly() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh-stored"),
            FakeAuth(RefreshResult.NetworkFailure),
            FakeValidator(),
            identities,
        )

        assertNull(coordinator.localOperationIdentity())
        assertEquals(SessionState.Offline, coordinator.restore())
        assertEquals(LocalOperationIdentity("user-1", "org-1"), coordinator.localOperationIdentity())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun offlineRestoreWithoutCachedIdentityDoesNotInventLocalScope() {
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh-stored"),
            FakeAuth(RefreshResult.NetworkFailure),
            FakeValidator(),
            FakeLocalIdentityStore(null),
        )

        assertEquals(SessionState.Offline, coordinator.restore())
        assertNull(coordinator.localOperationIdentity())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun logoutClearsCachedLocalIdentity() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh-stored"),
            FakeAuth(),
            FakeValidator(),
            identities,
        )

        assertEquals(SessionState.SignedOut, coordinator.logout())
        assertNull(coordinator.localOperationIdentity())
    }

    @Test
    fun rejectedRefreshClearsCachedLocalIdentity() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh-revoked"),
            FakeAuth(RefreshResult.Rejected),
            FakeValidator(),
            identities,
        )

        assertEquals(SessionState.ReauthenticationRequired, coordinator.restore())
        assertNull(coordinator.localOperationIdentity())
    }

    @Test
    fun newlyValidatedIdentityReplacesPreviousLocalPartition() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("old-user", "old-org"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault(null),
            FakeAuth(),
            FakeValidator(SessionValidation.Valid("new-user", "new-org")),
            identities,
        )

        assertEquals(
            SessionState.Authenticated("new-user", "new-org"),
            coordinator.establish(SessionTokens("access", "refresh")),
        )
        assertEquals(LocalOperationIdentity("new-user", "new-org"), coordinator.localOperationIdentity())
    }

    @Test
    fun failedIdentityValidationClearsCachedLocalIdentity() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("old-user", "old-org"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault(null),
            FakeAuth(),
            FakeValidator(SessionValidation.Rejected),
            identities,
        )

        assertEquals(
            SessionState.ReauthenticationRequired,
            coordinator.establish(SessionTokens("access", "refresh")),
        )
        assertNull(coordinator.localOperationIdentity())
    }

    @Test
    fun localIdentityIsValidatedAndRejectsBlankOrOversizedScope() {
        org.junit.Assert.assertThrows(IllegalArgumentException::class.java) {
            LocalOperationIdentity("", "org-1")
        }
        org.junit.Assert.assertThrows(IllegalArgumentException::class.java) {
            LocalOperationIdentity("user-1", " ".repeat(257))
        }
    }



    @Test
    fun logoutClearsLocalIdentityEvenIfRefreshTokenRemovalFails() {
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh-stored", failClear = true),
            FakeAuth(),
            FakeValidator(),
            identities,
        )

        org.junit.Assert.assertThrows(IllegalStateException::class.java) {
            coordinator.logout()
        }
        assertNull(identities.identity)
        assertNull(coordinator.localOperationIdentity())
    }

    @Test
    fun validatedRefreshIsPersistedEvenWhenLocalIdentityCacheWriteFails() {
        val vault = FakeVault("refresh-old")
        val identities = FakeLocalIdentityStore(
            LocalOperationIdentity("old-user", "old-org"),
            failSave = true,
        )
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(RefreshResult.Success(SessionTokens("access-new", "refresh-rotated"))),
            FakeValidator(SessionValidation.Valid("new-user", "new-org")),
            identities,
        )

        assertEquals(
            SessionState.Authenticated("new-user", "new-org"),
            coordinator.restore(),
        )
        assertEquals("refresh-rotated", vault.token)
        assertNull(identities.identity)
        assertNull(coordinator.localOperationIdentity())
        assertEquals("access-new", coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun transientIdentityValidationFailureAfterRefreshKeepsRotatedRefreshTokenAndPriorLocalScope() {
        val vault = FakeVault("refresh-old")
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("user-1", "org-1"))
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(RefreshResult.Success(SessionTokens("access-new", "refresh-rotated"))),
            FakeValidator(SessionValidation.Unavailable),
            identities,
        )

        assertEquals(SessionState.Offline, coordinator.restore())
        assertEquals("refresh-rotated", vault.token)
        assertEquals(LocalOperationIdentity("user-1", "org-1"), coordinator.localOperationIdentity())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    @Test
    fun transientIdentityValidationFailureDuringNewSignInDoesNotReusePreviousLocalScope() {
        val vault = FakeVault(null)
        val identities = FakeLocalIdentityStore(LocalOperationIdentity("previous-user", "previous-org"))
        val coordinator = SupabaseSessionCoordinator(
            vault,
            FakeAuth(),
            FakeValidator(SessionValidation.Unavailable),
            identities,
        )

        assertEquals(
            SessionState.Offline,
            coordinator.establish(SessionTokens("new-access", "new-refresh")),
        )
        assertEquals("new-refresh", vault.token)
        assertNull(coordinator.localOperationIdentity())
        assertNull(coordinator.accessTokenForProtectedRequest())
    }

    private class FakeLocalIdentityStore(
        var identity: LocalOperationIdentity?,
        private val failSave: Boolean = false,
    ) : LocalOperationIdentityStore {
        override fun save(identity: LocalOperationIdentity) {
            if (failSave) error("local identity cache write failed")
            this.identity = identity
        }
        override fun restore(): LocalOperationIdentity? = identity
        override fun clear() { identity = null }
    }

    private class FakeVault(
        var token: String?,
        private val failClear: Boolean = false,
    ) : RefreshTokenStore {
        override fun save(refreshToken: String) { token = refreshToken }
        override fun restore(): String? = token
        override fun clear() {
            if (failClear) error("refresh token removal failed")
            token = null
        }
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
