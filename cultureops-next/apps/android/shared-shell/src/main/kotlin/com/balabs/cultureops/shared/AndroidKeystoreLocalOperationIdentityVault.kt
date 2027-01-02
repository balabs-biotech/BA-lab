package com.balabs.cultureops.shared

import android.content.Context
import android.util.Base64

/**
 * Android implementation of the encrypted local identity store. The AES key never leaves
 * Android Keystore; only the encrypted identity record and GCM IV are persisted.
 */
internal class AndroidKeystoreLocalOperationIdentityVault(context: Context) :
    LocalOperationIdentityStore {
    private val delegate = EncryptedLocalOperationIdentityVault(
        cipher = KeystoreAesGcmRefreshTokenCipher(IDENTITY_KEY_ALIAS),
        records = SharedPreferencesLocalIdentityRecordStore(context.applicationContext),
    )

    override fun save(identity: LocalOperationIdentity) = delegate.save(identity)
    override fun restore(): LocalOperationIdentity? = delegate.restore()
    override fun clear() = delegate.clear()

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
