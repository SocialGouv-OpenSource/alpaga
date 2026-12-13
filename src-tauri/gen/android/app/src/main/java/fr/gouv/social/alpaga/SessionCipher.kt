package fr.gouv.social.alpaga

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Chiffre la session Tchap (jetons de connexion, phrase secrète de la base
 * locale) avec une clé AES-256 du Keystore Android. La clé est créée dans le
 * téléphone, dans sa puce de sécurité quand il en a une, et n'en sort jamais,
 * même pour l'app. Elle reste utilisable sans déverrouiller l'écran : l'app
 * doit pouvoir reprendre la session quand le système la lance en arrière-plan.
 *
 * Appelé depuis Rust par JNI (`src/storage.rs`). Format du chiffré : longueur
 * du vecteur d'initialisation (1 octet), vecteur, puis le chiffré AES-GCM
 * suivi de son étiquette d'authentification.
 */
object SessionCipher {
  private const val KEYSTORE = "AndroidKeyStore"
  private const val ALIAS = "alpaga-session"
  private const val TRANSFORMATION = "AES/GCM/NoPadding"
  private const val TAG_BITS = 128

  @JvmStatic
  @Synchronized
  fun encrypt(plain: ByteArray): ByteArray {
    val cipher = Cipher.getInstance(TRANSFORMATION)
    // Le Keystore tire lui-même un vecteur d'initialisation neuf.
    cipher.init(Cipher.ENCRYPT_MODE, key() ?: createKey())
    val iv = cipher.iv
    return byteArrayOf(iv.size.toByte()) + iv + cipher.doFinal(plain)
  }

  @JvmStatic
  @Synchronized
  fun decrypt(sealed: ByteArray): ByteArray {
    val ivSize = sealed.firstOrNull()?.toInt() ?: 0
    require(ivSize > 0 && sealed.size >= 1 + ivSize + TAG_BITS / 8) { "session chiffrée abîmée" }
    val key = key() ?: throw IllegalStateException("clé de session absente du Keystore")
    val cipher = Cipher.getInstance(TRANSFORMATION)
    cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 1, ivSize))
    return cipher.doFinal(sealed, 1 + ivSize, sealed.size - 1 - ivSize)
  }

  private fun key(): SecretKey? {
    val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    return store.getKey(ALIAS, null) as SecretKey?
  }

  private fun createKey(): SecretKey {
    val spec = KeyGenParameterSpec.Builder(
      ALIAS,
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .build()
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
    generator.init(spec)
    return generator.generateKey()
  }
}
