package com.balabs.cultureops.shared

import android.content.Context
import android.util.Base64
import org.json.JSONObject

/**
 * Persists the last server-validated local partition separately from credentials.
 * The identity is encrypted with a dedicated Android Keystore key and is not a credential.
 */
internal class AndroidKeystoreLocalOperationIdentityVault(context: Context) :
    LocalOperationIdentityStore {
    private val cipher = KeystoreAesGcmRefreshTokenCipher(IDENTITY_KEY_ALIAS)
    private val records = SharedPreferencesLocalIdentityRecordStore(context.applicationContext)

    @Synchronized
    override fun save(identity: LocalOperationIdentity) {
        val payload = JSONObject()
            .put("user_id", identity.userId)
            .put("organization_id", identity.organizationId)
            .toString()
        records.write(cipher.encrypt(payload))
    }

    @Synchronized
    override fun restore(): LocalOperationIdentity? {
        val record = records.read() ?: return null
        return try {
            val payload = JSONObject(cipher.decrypt(record))
            LocalOperationIdentity(
                userId = payload.getString("user_id"),
                organizationId = payload.getString("organization_id"),
            )
        } catch (_: Exception) {
            // Corrupt, tampered, or obsolete scope must never be used for local partitioning.
            records.delete()
            null
        }
    }

    @Synchronized
    override fun clear() = records.delete()

    private companion object {
        const val IDENTITY_KEY_ALIAS = "cultureops.local-identity.aes-gcm"
    }
}

private class SharedPreferencesLocalIdentityRecordStore(context: Context) : RefreshTokenRecordStore {
    private val preferences = context.getSharedPreferences(PREFERENCES_NAME, Context.MODE_PRIVATE)

    override fun read(): EncryptedRefreshTokenRecord? {
        val iv = preferences.getString(KEY_IV, null)
        val ciphertext = preferences.getString(KEY_CIPHERTEXT, null)
        if (iv == null && ciphertext == null) return null
        if (iv == null || ciphertext == null) {
            delete()
            return null
        }
        return try {
            EncryptedRefreshTokenRecord(
                Base64.decode(iv, Base64.NO_WRAP),
                Base64.decode(ciphertext, Base64.NO_WRAP),
            )
        } catch (_: IllegalArgumentException) {
            delete()
            null
        }
    }

    override fun write(record: EncryptedRefreshTokenRecord) {
        val saved = preferences.edit()
            .putString(KEY_IV, Base64.encodeToString(record.initializationVector, Base64.NO_WRAP))
            .putString(KEY_CIPHERTEXT, Base64.encodeToString(record.ciphertext, Base64.NO_WRAP))
            .commit()
        check(saved) { "unable to persist encrypted local identity" }
    }

    override fun delete() {
        check(preferences.edit().remove(KEY_IV).remove(KEY_CIPHERTEXT).commit()) {
            "unable to clear encrypted local identity"
        }
    }

    private companion object {
        const val PREFERENCES_NAME = "cultureops_secure_session"
        const val KEY_IV = "local_identity_iv"
        const val KEY_CIPHERTEXT = "local_identity_ciphertext"
    }
}
