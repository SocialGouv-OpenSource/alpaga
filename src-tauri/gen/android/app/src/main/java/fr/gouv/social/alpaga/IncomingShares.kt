package fr.gouv.social.alpaga

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.IntentCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.UUID
import kotlin.concurrent.thread

/**
 * Ce qu'une autre app partage vers Alpaga (#962) : photos, fichiers, lien ou texte.
 *
 * Rien de ce qui arrive n'est digne de confiance. Une adresse n'est lue que par le système de
 * contenus d'Android (`content://`), jamais comme un chemin, et jamais chez Alpaga lui-même.
 * Les noms ne servent qu'à l'affichage : sur le disque, chaque fichier s'appelle par son numéro.
 * La taille est contrôlée avant la copie, puis pendant, car l'app d'en face peut mentir.
 *
 * Le partage attend dans le cache de l'app (`cache/recu`), hors des sauvegardes : la page peut
 * n'être pas prête, ou l'agent pas connecté, et Android peut arrêter l'app entre-temps. La page
 * le lit par le pont de `MainActivity`, puis le fait effacer. Un seul partage attend à la fois.
 */
object IncomingShares {
  /** Fichiers retenus dans un partage. */
  private const val MAX_FILES = 20

  /** Place que peut prendre un partage entier, et donc un fichier, sur le téléphone. */
  private const val MAX_TOTAL = 200L * 1024 * 1024

  /** Limite d'un fichier tant que la page n'a pas donné celle du serveur (`FALLBACK_UPLOAD_LIMIT`). */
  private const val DEFAULT_LIMIT = 100L * 1024 * 1024

  private const val MAX_TEXT = 30_000
  private const val MAX_NAME = 1_000

  /** Morceau rendu à la page : un multiple de 3, pour que chaque base64 se lise seul. */
  private const val CHUNK = 768 * 1024

  private const val MANIFEST = "partage.json"
  private const val PREFS = "partages"
  private const val LIMIT = "limite"

  /**
   * Identifiant du partage que l'agent croit en attente, de sa réception à son effacement. S'il
   * n'est pas rangé, il s'est perdu : app arrêtée pendant la copie, ou cache vidé par Android.
   */
  private const val EXPECTED = "attendu"

  /**
   * Dernier partage reçu : une copie plus ancienne, encore en cours, s'arrête. Comme les deux
   * suivants, il ne change que sous le verrou ; la copie le lit sans le prendre.
   */
  @Volatile private var latest = ""

  private var receiving = false

  /** Le dernier partage n'a pas pu être gardé du tout (téléphone plein…) : la page le dit, une fois. */
  private var failed = false

  /** Refus d'un fichier, dit à l'agent. */
  private class Refused(val reason: String) : Exception(reason)

  private fun root(context: Context) = File(context.cacheDir, "recu")

  fun isShare(intent: Intent?): Boolean =
    intent?.action == Intent.ACTION_SEND || intent?.action == Intent.ACTION_SEND_MULTIPLE

  /**
   * Reçoit un partage. Les adresses sont lues tout de suite, et copiées hors du fil de
   * l'écran : le droit de les lire ne dure pas. `changed` prévient la page, au début puis à la fin.
   */
  fun receive(context: Context, intent: Intent, changed: () -> Unit) {
    val app = context.applicationContext
    val id = UUID.randomUUID().toString()
    val text = extra { textOf(intent) } ?: ""
    val uris = extra { urisOf(intent) } ?: emptyList()
    val declaredType = extra { intent.type }
    begin(app, id)
    changed()
    thread(name = "alpaga-partage-recu") {
      val dir = File(root(app), id)
      val kept = try {
        collect(app, dir, id, text, uris, declaredType)?.let { keep(app, id, it) }
        true
      } catch (e: Exception) {
        Log.w("alpaga", "partage reçu illisible", e)
        dir.deleteRecursively()
        false
      }
      if (end(id, kept)) changed()
    }
  }

  @Synchronized
  private fun begin(context: Context, id: String) {
    latest = id
    receiving = true
    failed = false
    // Écrit tout de suite : l'app peut être arrêtée pendant la copie qui suit.
    expect(context, id)
  }

  /** Fin d'une copie ; faux si un autre partage est arrivé depuis : c'est lui qui compte. */
  @Synchronized
  private fun end(id: String, kept: Boolean): Boolean {
    if (latest != id) return false
    receiving = false
    failed = !kept
    return true
  }

  private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

  private fun expect(context: Context, id: String?) {
    prefs(context).edit().putString(EXPECTED, id).commit()
  }

  /** Une intention piégée (objet inconnu dans ses extras) lève à la lecture : elle vaut vide. */
  private fun <T> extra(read: () -> T?): T? =
    try {
      read()
    } catch (e: RuntimeException) {
      Log.w("alpaga", "partage reçu : contenu refusé", e)
      null
    }

  private fun textOf(intent: Intent): String? {
    val texts = if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
      intent.getCharSequenceArrayListExtra(Intent.EXTRA_TEXT)?.filterNotNull()?.joinToString("\n")
    } else {
      null
    }
    return texts ?: intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
      ?: intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.toString()
  }

  private fun urisOf(intent: Intent): List<Uri> {
    val streams = if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
      IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.filterNotNull()
    } else {
      IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.let { listOf(it) }
    }
    if (!streams.isNullOrEmpty()) return streams
    val clip = intent.clipData ?: return emptyList()
    return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
  }

  /** Copie les fichiers et décrit le partage, ou `null` si un autre est arrivé entre-temps. */
  private fun collect(
    context: Context,
    dir: File,
    id: String,
    text: String,
    uris: List<Uri>,
    declaredType: String?,
  ): JSONObject? {
    dir.mkdirs()
    val limit = limit(context)
    var left = MAX_TOTAL
    val files = JSONArray()
    uris.take(MAX_FILES).forEachIndexed { index, uri ->
      if (latest != id) {
        dir.deleteRecursively()
        return null
      }
      val file = JSONObject().put("name", "").put("type", "").put("size", 0)
      val copy = File(dir, index.toString())
      try {
        if (!readable(context, uri)) throw Refused("illisible")
        val (name, size) = describe(context, uri)
        file.put("name", name).put("type", typeOf(context, uri, name, declaredType)).put("size", size)
        if (size > limit) throw Refused("taille")
        if (size > left) throw Refused("total")
        val copied = copy(context, uri, copy, limit, left, id)
        left -= copied
        file.put("size", copied)
      } catch (e: Exception) {
        // Fichier refusé, disparu, sans droit de lecture, ou app d'en face en défaut.
        Log.w("alpaga", "fichier partagé refusé : ${e.javaClass.simpleName}")
        copy.delete()
        file.put("refused", (e as? Refused)?.reason ?: "illisible")
      }
      files.put(file)
    }
    return JSONObject()
      .put("id", id)
      .put("at", System.currentTimeMillis())
      .put("text", text.take(MAX_TEXT))
      .put("cut", text.length > MAX_TEXT)
      .put("files", files)
      .put("skipped", (uris.size - MAX_FILES).coerceAtLeast(0))
      .put("limit", limit)
  }

  /**
   * Seules comptent les adresses de contenu d'une autre app. `file://` donnerait un chemin, et
   * une adresse d'Alpaga ferait lire à Alpaga ses propres fichiers pour le compte d'une autre app.
   */
  private fun readable(context: Context, uri: Uri): Boolean {
    if (uri.scheme != ContentResolver.SCHEME_CONTENT) return false
    // « 10@autorité » désigne le même contenu, dans un autre profil du téléphone.
    val authority = uri.authority?.substringAfterLast('@') ?: return false
    if (authority == context.packageName || authority.startsWith("${context.packageName}.")) return false
    return context.packageManager.resolveContentProvider(authority, 0)?.packageName != context.packageName
  }

  /** Nom et taille annoncés par l'app d'en face ; -1 : taille inconnue. */
  private fun describe(context: Context, uri: Uri): Pair<String, Long> {
    val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
    context.contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
      if (cursor.moveToFirst()) {
        val name = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
        val size = cursor.getColumnIndex(OpenableColumns.SIZE)
        return Pair(
          (if (name >= 0) cursor.getString(name) else null).orEmpty().take(MAX_NAME),
          if (size >= 0 && !cursor.isNull(size)) cursor.getLong(size) else -1,
        )
      }
    }
    return Pair("", -1)
  }

  /** Type annoncé ; trop vague (« image/… », octets), celui de l'extension s'il est connu. */
  private fun typeOf(context: Context, uri: Uri, name: String, declared: String?): String {
    val type = (context.contentResolver.getType(uri) ?: declared).orEmpty().take(MAX_NAME)
    if (type.isNotEmpty() && !type.contains('*') && type != "application/octet-stream") return type
    return MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: ""
  }

  /** Copie au plus `limit` et `left` octets, quoi qu'ait annoncé l'app d'en face. */
  private fun copy(context: Context, uri: Uri, to: File, limit: Long, left: Long, id: String): Long {
    val input = context.contentResolver.openInputStream(uri) ?: throw Refused("illisible")
    var copied = 0L
    input.use {
      to.outputStream().use { output ->
        val buffer = ByteArray(64 * 1024)
        while (true) {
          val read = input.read(buffer)
          if (read < 0) break
          copied += read
          if (copied > limit) throw Refused("taille")
          if (copied > left) throw Refused("total")
          if (latest != id) throw Refused("illisible")
          output.write(buffer, 0, read)
        }
      }
    }
    return copied
  }

  /** Le partage complet remplace celui qui attendait, et tout reste d'une copie interrompue. */
  @Synchronized
  private fun keep(context: Context, id: String, share: JSONObject) {
    val root = root(context)
    if (latest != id) {
      File(root, id).deleteRecursively()
      return
    }
    share.put("replaced", waiting(context) != null)
    val draft = File(root, "$id.json")
    draft.writeText(share.toString())
    if (!draft.renameTo(File(root, MANIFEST))) throw IOException("partage non rangé")
    clean(context, id)
  }

  /** Ne garde que le partage rangé : les restes d'une copie interrompue s'en vont. */
  private fun clean(context: Context, id: String) {
    root(context).listFiles()?.filter { it.name != id && it.name != MANIFEST }?.forEach { it.deleteRecursively() }
  }

  /** Le partage qui attend, ou `null`. */
  private fun waiting(context: Context): JSONObject? =
    try {
      File(root(context), MANIFEST).takeIf { it.isFile }?.let { JSONObject(it.readText()) }
    } catch (e: Exception) {
      Log.w("alpaga", "partage en attente illisible", e)
      null
    }

  /**
   * Pour la page : le partage qui attend, « en cours » pendant sa copie, raté, interrompu, ou
   * rien. Raté et interrompu ne se disent qu'une fois ; un partage plus ancien peut suivre.
   */
  @Synchronized
  fun pending(context: Context): String {
    if (receiving) return "{\"receiving\":true}"
    val share = waiting(context)
    val kept = share?.optString("id")
    val expected = prefs(context).getString(EXPECTED, null)
    if (failed || (expected != null && expected != kept)) {
      val news = if (failed) "failed" else "interrupted"
      failed = false
      expect(context, kept)
      if (kept != null) clean(context, kept) else root(context).deleteRecursively()
      return "{\"$news\":true}"
    }
    if (share != null) return share.toString()
    // Restes d'une copie que la fin de l'app a interrompue.
    root(context).deleteRecursively()
    return ""
  }

  /** Un morceau d'un fichier du partage qui attend, en base64 ; vide à la fin, `null` s'il manque. */
  @Synchronized
  fun read(context: Context, id: String, index: Int, offset: Int): String? {
    // Le nom du dossier vient du partage rangé ici, jamais de la page.
    val share = waiting(context)?.optString("id")?.takeIf { it == id } ?: return null
    if (index !in 0 until MAX_FILES || offset < 0) return null
    return try {
      RandomAccessFile(File(File(root(context), share), index.toString()), "r").use { file ->
        file.seek(offset.toLong())
        val bytes = ByteArray(minOf(CHUNK.toLong(), (file.length() - offset).coerceAtLeast(0)).toInt())
        file.readFully(bytes)
        Base64.encodeToString(bytes, Base64.NO_WRAP)
      }
    } catch (e: IOException) {
      Log.w("alpaga", "fichier partagé illisible", e)
      null
    }
  }

  /** Placé dans une zone de saisie, ou abandonné : il n'en reste rien sur le téléphone. */
  @Synchronized
  fun drop(context: Context, id: String) {
    if (prefs(context).getString(EXPECTED, null) == id) expect(context, null)
    // Un partage arrivé depuis garde ses fichiers.
    if (waiting(context)?.optString("id") != id) return
    File(root(context), MANIFEST).delete()
    File(root(context), id).deleteRecursively()
  }

  private fun limit(context: Context): Long =
    prefs(context).getLong(LIMIT, DEFAULT_LIMIT).coerceIn(1, MAX_TOTAL)

  /** Limite du serveur, donnée par la page et gardée : un partage peut arriver avant elle. */
  fun setLimit(context: Context, bytes: Long) {
    if (bytes <= 0) return
    prefs(context).edit().putLong(LIMIT, bytes).apply()
  }
}
