package com.balabs.cultureops.shared

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android-backed refresh-token vault. The AES key never leaves Android Keystore;
 * only the encrypted refresh token and its GCM IV are stored in app-private preferences.
 */
internal class AndroidKeystoreRefreshTokenVault(context: Context) : RefreshTokenStore {
    private val delegate = RefreshTokenVault(
        cipher = KeystoreAesGcmRefreshTokenCipher(),
        records = SharedPreferencesRefreshTokenRecordStore(context.applicationContext),
    )

    override fun save(refreshToken: String) = delegate.save(refreshToken)
    override fun restore(): String? = delegate.restore()
    override fun clear() = delegate.clear()
}

private class SharedPreferencesRefreshTokenRecordStore(context: Context) : RefreshTokenRecordStore {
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
        check(saved) { "unable to persist encrypted refresh token" }
    }

    override fun delete() {
        check(preferences.edit().remove(KEY_IV).remove(KEY_CIPHERTEXT).commit()) {
            "unable to clear encrypted refresh token"
        }
    }

    private companion object {
        const val PREFERENCES_NAME = "cultureops_secure_session"
        const val KEY_IV = "refresh_token_iv"
        const val KEY_CIPHERTEXT = "refresh_token_ciphertext"
    }
}

internal class KeystoreAesGcmRefreshTokenCipher(private val keyAlias: String = DEFAULT_keyAlias) : RefreshTokenCipher {
    override fun encrypt(plaintext: String): EncryptedRefreshTokenRecord {
        return try {
            encryptWithKey(plaintext)
        } catch (error: Exception) {
            deleteKey()
            encryptWithKey(plaintext)
        }
    }

    private fun encryptWithKey(plaintext: String): EncryptedRefreshTokenRecord {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        return EncryptedRefreshTokenRecord(
            initializationVector = cipher.iv,
            ciphertext = cipher.doFinal(plaintext.toByteArray(Charsets.UTF_8)),
        )
    }

    override fun decrypt(record: EncryptedRefreshTokenRecord): String {
        require(record.initializationVector.size == GCM_IV_LENGTH_BYTES) { "invalid GCM IV" }
        return try {
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(
                Cipher.DECRYPT_MODE,
                getOrCreateKey(),
                GCMParameterSpec(GCM_TAG_LENGTH_BITS, record.initializationVector),
            )
            cipher.doFinal(record.ciphertext).toString(Charsets.UTF_8)
        } catch (error: Exception) {
            // A damaged record or invalidated key cannot be recovered; force a fresh sign-in.
            deleteKey()
            throw error
        }
    }

    private fun getOrCreateKey(): SecretKey {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        runCatching { keyStore.getKey(KEY_ALIAS, null) as? SecretKey }
            .getOrNull()?.let { return it }
        if (keyStore.containsAlias(KEY_ALIAS)) keyStore.deleteEntry(KEY_ALIAS)

        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setKeySize(256)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setRandomizedEncryptionRequired(true)
                .build(),
        )
        return generator.generateKey()
    }

    private fun deleteKey() {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        if (keyStore.containsAlias(KEY_ALIAS)) keyStore.deleteEntry(KEY_ALIAS)
    }

    private companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "cultureops.refresh-token.aes-gcm"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val GCM_IV_LENGTH_BYTES = 12
        const val GCM_TAG_LENGTH_BITS = 128
    }
}
