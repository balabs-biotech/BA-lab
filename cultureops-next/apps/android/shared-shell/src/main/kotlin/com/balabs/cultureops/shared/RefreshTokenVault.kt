package com.balabs.cultureops.shared

/**
 * Stores only the long-lived Supabase refresh token. Access tokens must remain in memory.
 *
 * The platform implementation supplies Android Keystore AES-GCM encryption and app-private
 * persistence. This class owns validation, replacement, corruption handling and logout.
 */
internal class RefreshTokenVault(
    private val cipher: RefreshTokenCipher,
    private val records: RefreshTokenRecordStore,
) : RefreshTokenStore {
    @Synchronized
    override fun save(refreshToken: String) {
        require(refreshToken.isNotBlank()) { "refresh token must not be blank" }
        records.write(cipher.encrypt(refreshToken))
    }

    @Synchronized
    override fun restore(): String? {
        val record = records.read() ?: return null
        return try {
            cipher.decrypt(record).takeIf(String::isNotBlank) ?: run {
                records.delete()
                null
            }
        } catch (_: Exception) {
            // A corrupt record or invalidated Keystore key must never create a usable session.
            records.delete()
            null
        }
    }

    @Synchronized
    override fun clear() {
        records.delete()
    }
}

internal data class EncryptedRefreshTokenRecord(
    val initializationVector: ByteArray,
    val ciphertext: ByteArray,
)

internal interface RefreshTokenCipher {
    fun encrypt(plaintext: String): EncryptedRefreshTokenRecord
    fun decrypt(record: EncryptedRefreshTokenRecord): String
}

internal interface RefreshTokenRecordStore {
    fun read(): EncryptedRefreshTokenRecord?
    fun write(record: EncryptedRefreshTokenRecord)
    fun delete()
}
