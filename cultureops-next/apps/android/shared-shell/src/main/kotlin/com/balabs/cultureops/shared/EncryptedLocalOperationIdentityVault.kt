package com.balabs.cultureops.shared

/**
 * Platform-neutral encrypted store for the last server-validated local partition.
 * The serialized value contains identity only; it is never an authentication credential.
 */
internal class EncryptedLocalOperationIdentityVault(
    private val cipher: RefreshTokenCipher,
    private val records: RefreshTokenRecordStore,
) : LocalOperationIdentityStore {
    @Synchronized
    override fun save(identity: LocalOperationIdentity) {
        records.write(cipher.encrypt(encode(identity)))
    }

    @Synchronized
    override fun restore(): LocalOperationIdentity? {
        val record = records.read() ?: return null
        return try {
            decode(cipher.decrypt(record))
        } catch (_: Exception) {
            // Corrupt, tampered, or obsolete scope must never be used for local partitioning.
            records.delete()
            null
        }
    }

    @Synchronized
    override fun clear() = records.delete()

    private fun encode(identity: LocalOperationIdentity): String =
        "${identity.userId.length}:${identity.userId}${identity.organizationId}"

    private fun decode(payload: String): LocalOperationIdentity {
        val separator = payload.indexOf(':')
        require(separator in 1..3) { "invalid local identity encoding" }
        val userLength = payload.substring(0, separator).toInt()
        val userStart = separator + 1
        val userEnd = userStart + userLength
        require(userLength in 1..MAX_SCOPE_ID_LENGTH && userEnd < payload.length) {
            "invalid local identity scope length"
        }
        return LocalOperationIdentity(
            userId = payload.substring(userStart, userEnd),
            organizationId = payload.substring(userEnd),
        )
    }

    private companion object {
        const val MAX_SCOPE_ID_LENGTH = 256
    }
}
