package ca.carlos.mycarlos.trust

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The home of the notice wrap key on Android (the Android half of `notice_key.rs`'s `WrapKeyStore`):
 * the random 32 bytes that seal `notice-keys.v1`, the file of the small keys that let a locked
 * myCarlos ask a Portal "is anything waiting?" and nothing else.
 *
 * Two layers, so the 32 bytes are never kept in the clear and never leave the phone:
 *
 * - a **non-exportable AES-256-GCM key in the Android Keystore** (hardware-backed where the phone
 *   has it) that nothing but this app's process can use. It asks for NO fingerprint, PIN or
 *   unlocked screen, on purpose: the periodic check runs while the vault is locked and the screen
 *   is off. (It is not the vault's key and cannot open the vault: the vault's own passphrase is
 *   never involved.)
 * - the 32 bytes **sealed by that key** (AES-GCM, a fresh IV, an authenticated label) in a file in
 *   the app's no-backup folder, so neither Android's cloud backup nor a device transfer carries it.
 *   A restore onto another phone therefore finds no key and no file, and fails closed: nothing is
 *   polled until the notices are turned on again.
 *
 * Failure is closed everywhere: a key that is gone, a file that is cut or changed, or a Keystore that
 * is not available (the phone before its first unlock after a boot) is never replaced by a plain file
 * and never read as "no key" when something is there. Nothing here logs a value.
 *
 * The same object is used by the Tauri plugin commands (the app running) and, in a later piece, by the
 * periodic worker (the app closed, no Tauri), which reads the 32 bytes and hands them to Rust.
 */
internal object NoticeWrapKey {
    private const val ALIAS = "mycarlos-notice-wrap-v1"
    private const val FILE = "notice-wrap-key.v1"
    private const val KEY_BYTES = 32
    private const val IV_BYTES = 12
    private const val TAG_BITS = 128
    private val LABEL = "mycarlos-notice-wrap-key-v1".toByteArray(Charsets.UTF_8)

    /** What reading found. */
    sealed class Read {
        /** Nothing was ever kept (no file): the first start, or a wipe. */
        object None : Read()

        /** The 32 bytes. The caller wipes them (`fill(0)`) when done. */
        class Key(val bytes: ByteArray) : Read()

        /** Something is kept but does not open (the Keystore key is gone, the file is cut or changed). */
        object Damaged : Read()

        /** The Keystore cannot be used right now. */
        object Unavailable : Read()
    }

    private fun file(context: Context) = File(context.noBackupFilesDir, FILE)

    private fun keystore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun existingKey(): SecretKey? = keystore().getKey(ALIAS, null) as? SecretKey

    private fun newKey(): SecretKey =
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .setRandomizedEncryptionRequired(true)
                    // The check must run with the vault locked and the screen off.
                    .setUserAuthenticationRequired(false)
                    .build(),
            )
        }.generateKey()

    @Synchronized
    fun get(context: Context): Read {
        // Before the first unlock the folder may not be readable: a file that "does not exist" then
        // is not "nothing was ever kept".
        if (!storageReady(context)) return Read.Unavailable
        val sealed = try {
            val f = file(context)
            if (!f.exists()) return Read.None
            f.readBytes()
        } catch (_: Exception) {
            return Read.Unavailable
        }
        // The IV, then the 32 bytes and the 16-byte tag: nothing else is a valid file.
        if (sealed.size != IV_BYTES + KEY_BYTES + TAG_BITS / 8) return Read.Damaged
        // A Keystore that cannot be opened is "not now"; a key it no longer holds or will not give is damage.
        val store = try {
            keystore()
        } catch (_: Exception) {
            return Read.Unavailable
        }
        val key = try {
            store.getKey(ALIAS, null) as? SecretKey
        } catch (_: java.security.UnrecoverableKeyException) {
            return Read.Damaged
        } catch (_: Exception) {
            return Read.Unavailable
        } ?: return Read.Damaged
        var tries = 0
        while (true) {
            try {
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
                cipher.updateAAD(LABEL)
                val plain = cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
                return if (plain.size == KEY_BYTES) Read.Key(plain) else {
                    plain.fill(0)
                    Read.Damaged
                }
            } catch (_: android.security.keystore.KeyPermanentlyInvalidatedException) {
                // The Keystore says the key can never be used again: damage.
                return Read.Damaged
            } catch (_: java.security.InvalidKeyException) {
                // Any other invalid-key failure can be transient (the Keystore service busy or
                // restarting): once more, then "not now". It is never read as damage, which would
                // wipe nothing but make the caller treat the notices as gone.
                tries += 1
                if (tries >= 2) return Read.Unavailable
            } catch (_: java.security.GeneralSecurityException) {
                // A tag that does not verify: kept but changed or cut.
                return Read.Damaged
            } catch (_: Exception) {
                return Read.Unavailable
            }
        }
    }

    /**
     * False before the phone's first unlock after a boot: credential-encrypted storage is not there
     * yet, so a missing file would mean nothing (not "no key"). Every command answers "not now" until
     * then, and a worker that wakes early simply tries again later.
     */
    private fun storageReady(context: Context): Boolean {
        val users = context.getSystemService(android.os.UserManager::class.java)
        return users == null || users.isUserUnlocked
    }

    /** Keeps `key` (32 bytes), replacing what was kept. False when it could not be kept. */
    @Synchronized
    fun put(context: Context, key: ByteArray): Boolean {
        if (key.size != KEY_BYTES || !storageReady(context)) return false
        return try {
            val secret = existingKey() ?: newKey()
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, secret)
            cipher.updateAAD(LABEL)
            val iv = cipher.iv
            if (iv == null || iv.size != IV_BYTES) return false
            val sealed = iv + cipher.doFinal(key)
            // Written beside and moved over, so a cut write never leaves a half file in its place.
            val target = file(context)
            val partial = File(target.parentFile, "$FILE.partial")
            partial.writeBytes(sealed)
            if (!partial.renameTo(target)) {
                partial.delete()
                return false
            }
            true
        } catch (_: Exception) {
            false
        }
    }

    /** Removes the file and the Keystore key: nothing kept is fine. False when it could not be removed. */
    @Synchronized
    fun delete(context: Context): Boolean {
        if (!storageReady(context)) return false
        return try {
            val f = file(context)
            val gone = !f.exists() || f.delete()
            val store = keystore()
            if (store.containsAlias(ALIAS)) store.deleteEntry(ALIAS)
            gone
        } catch (_: Exception) {
            false
        }
    }
}
