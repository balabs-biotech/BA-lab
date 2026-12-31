package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LocalOperationIdentityVaultTest {
    @Test
    fun encryptedVaultRoundTripsValidatedIdentity() {
        val records = FakeRecordStore()
        val vault = EncryptedLocalOperationIdentityVault(PlaintextTestCipher(), records)
        val identity = LocalOperationIdentity("user-1", "organization-1")

        vault.save(identity)

        assertEquals(identity, vault.restore())
        assertEquals(1, records.writeCount)
    }

    @Test
    fun corruptCiphertextIsDeletedAndNeverBecomesLocalScope() {
        val records = FakeRecordStore(EncryptedRefreshTokenRecord(byteArrayOf(1), byteArrayOf(2)))
        val vault = EncryptedLocalOperationIdentityVault(FailingTestCipher(), records)

        assertNull(vault.restore())
        assertNull(records.record)
        assertEquals(1, records.deleteCount)
    }

    @Test
    fun malformedLengthPrefixedPayloadIsDeleted() {
        val records = FakeRecordStore()
        val vault = EncryptedLocalOperationIdentityVault(PlaintextTestCipher(), records)
        records.write(PlaintextTestCipher().encrypt("999:user-1org-1"))

        assertNull(vault.restore())
        assertNull(records.record)
    }

    @Test
    fun malformedScopeIsDeletedInsteadOfBeingReturned() {
        val records = FakeRecordStore()
        val vault = EncryptedLocalOperationIdentityVault(PlaintextTestCipher(), records)
        records.write(PlaintextTestCipher().encrypt("0:user-1"))

        assertNull(vault.restore())
        assertNull(records.record)
    }

    private class FakeRecordStore(
        var record: EncryptedRefreshTokenRecord? = null,
    ) : RefreshTokenRecordStore {
        var writeCount = 0
        var deleteCount = 0

        override fun read(): EncryptedRefreshTokenRecord? = record
        override fun write(record: EncryptedRefreshTokenRecord) {
            this.record = record
            writeCount += 1
        }
        override fun delete() {
            record = null
            deleteCount += 1
        }
    }

    private class PlaintextTestCipher : RefreshTokenCipher {
        override fun encrypt(plaintext: String) =
            EncryptedRefreshTokenRecord(byteArrayOf(1), plaintext.toByteArray(Charsets.UTF_8))

        override fun decrypt(record: EncryptedRefreshTokenRecord) =
            record.ciphertext.toString(Charsets.UTF_8)
    }

    private class FailingTestCipher : RefreshTokenCipher {
        override fun encrypt(plaintext: String): EncryptedRefreshTokenRecord =
            throw UnsupportedOperationException()

        override fun decrypt(record: EncryptedRefreshTokenRecord): String =
            throw IllegalArgumentException("tampered record")
    }
}
