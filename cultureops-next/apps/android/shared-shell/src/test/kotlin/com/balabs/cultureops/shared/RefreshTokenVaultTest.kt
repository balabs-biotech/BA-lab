package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class RefreshTokenVaultTest {
    @Test
    fun savesAndRestoresOnlyTheEncryptedRecord() {
        val store = InMemoryRecordStore()
        val vault = RefreshTokenVault(RecordingCipher(), store)

        vault.save("refresh-secret")

        assertEquals("refresh-secret", vault.restore())
        assertEquals(1, store.writeCount)
        assertEquals("encrypted:refresh-secret", store.record?.ciphertext?.decodeToString())
    }

    @Test
    fun replacementPersistsTheRotatedRefreshToken() {
        val store = InMemoryRecordStore()
        val vault = RefreshTokenVault(RecordingCipher(), store)

        vault.save("old-refresh")
        vault.save("rotated-refresh")

        assertEquals("rotated-refresh", vault.restore())
        assertEquals(2, store.writeCount)
    }

    @Test
    fun clearIsIdempotentAndRemovesTheRecord() {
        val store = InMemoryRecordStore()
        val vault = RefreshTokenVault(RecordingCipher(), store)
        vault.save("refresh-secret")

        vault.clear()
        vault.clear()

        assertNull(vault.restore())
        assertEquals(2, store.deleteCount)
    }

    @Test
    fun blankRefreshTokensAreRejectedWithoutPersistence() {
        val store = InMemoryRecordStore()
        val vault = RefreshTokenVault(RecordingCipher(), store)

        assertThrows(IllegalArgumentException::class.java) { vault.save("  ") }
        assertEquals(0, store.writeCount)
    }

    @Test
    fun corruptedCiphertextDeletesTheRecordAndFailsClosed() {
        val store = InMemoryRecordStore().apply {
            record = EncryptedRefreshTokenRecord(byteArrayOf(1), "corrupt".toByteArray())
        }
        val vault = RefreshTokenVault(RecordingCipher(), store)

        assertNull(vault.restore())
        assertNull(store.record)
        assertEquals(1, store.deleteCount)
    }

    private class RecordingCipher : RefreshTokenCipher {
        override fun encrypt(plaintext: String) = EncryptedRefreshTokenRecord(
            initializationVector = byteArrayOf(1, 2, 3),
            ciphertext = "encrypted:$plaintext".toByteArray(),
        )

        override fun decrypt(record: EncryptedRefreshTokenRecord): String {
            val value = record.ciphertext.decodeToString()
            check(value.startsWith("encrypted:")) { "invalid ciphertext" }
            return value.removePrefix("encrypted:")
        }
    }

    private class InMemoryRecordStore : RefreshTokenRecordStore {
        var record: EncryptedRefreshTokenRecord? = null
        var writeCount = 0
        var deleteCount = 0

        override fun read() = record

        override fun write(record: EncryptedRefreshTokenRecord) {
            this.record = record
            writeCount += 1
        }

        override fun delete() {
            record = null
            deleteCount += 1
        }
    }
}
