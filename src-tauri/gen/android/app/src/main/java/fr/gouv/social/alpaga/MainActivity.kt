package fr.gouv.social.alpaga

import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.MediaStore
import android.util.Log
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.annotation.RequiresApi
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import java.io.File
import java.io.IOException
import kotlin.concurrent.thread

class MainActivity : TauriActivity() {
  private val bridge = PageBridge()

  /** La page, pour lui signaler la fin d'un enregistrement (`PageBridge.saveToDownloads`). */
  @Volatile private var page: WebView? = null

  /** Copie déchiffrée confiée à la feuille de partage (#336), effacée au retour dans Alpaga. */
  @Volatile private var shared: File? = null

  // Retour géré ici : wry fermerait l'activité, et l'app avec, une fois
  // l'historique de la page épuisé.
  override val handleBackNavigation: Boolean = false

  override fun onCreate(savedInstanceState: Bundle?) {
    // Les en-têtes d’Alpaga suivent le thème (blanc et gris en clair, sombres
    // en sombre) : heure et icônes de la barre d'état en foncé ou en clair
    // selon l’apparence du téléphone, puis selon le thème choisi dans Alpaga
    // (`PageBridge.systemBars`).
    enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT))
    super.onCreate(savedInstanceState)
    // Photos prises avant ce lancement : la page n'en a plus rien à faire (#383).
    deletePhotos { true }
    // Activité recréée (page plantée) : son intention est déjà passée.
    if (savedInstanceState == null) receiveShare(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    receiveShare(intent)
  }

  /**
   * Partage venu d'une autre app (#962) : `IncomingShares` en garde une copie, et la page,
   * prévenue par `alpaga-partage`, demande où le mettre. Rien ne part d'ici. Rouvrir Alpaga
   * depuis les apps récentes redonne la même intention : elle ne compte pas deux fois.
   */
  private fun receiveShare(intent: Intent?) {
    if (intent == null || !IncomingShares.isShare(intent)) return
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
    IncomingShares.receive(this, intent) {
      runOnUiThread { page?.evaluateJavascript("dispatchEvent(new Event('alpaga-partage'))", null) }
    }
  }

  /**
   * Retour dans Alpaga :
   * - prise de vue annulée : l'appareil photo laisse le fichier vide que wry avait
   *   préparé (#383). Une photo prise, elle, attend que la page l'ait lue ;
   * - après la feuille de partage : l'app choisie a pris la copie (elle la lit
   *   pendant que son écran est ouvert, ou garde le fichier ouvert), ou le partage
   *   est annulé. La copie déchiffrée ne reste pas derrière (#336).
   */
  override fun onResume() {
    super.onResume()
    deletePhotos { it.length() == 0L }
    shared?.let {
      it.delete()
      shared = null
    }
  }

  /**
   * Photos de l'appareil photo (#383). Quand un champ de fichier le propose
   * (attribut `capture`), wry les fait écrire dans le dossier externe de l'app,
   * `getExternalFilesDir(Pictures)` (`createImageFile`), et ne les efface jamais.
   */
  private fun deletePhotos(which: (File) -> Boolean) {
    val photos = getExternalFilesDir(Environment.DIRECTORY_PICTURES) ?: return
    photos.listFiles()?.filter { it.isFile && which(it) }?.forEach { it.delete() }
  }

  /**
   * En quittant l'écran, tant qu'une session est ouverte, Alpaga reste actif
   * en arrière-plan pour signaler les nouveaux messages (`SyncService`).
   * Android n'accepte ce démarrage que tant que l'app est encore visible.
   */
  override fun onPause() {
    super.onPause()
    val signedIn = File(dataDir, "session.enc").exists() || File(dataDir, "session.json").exists()
    SyncService.update(this, signedIn)
  }

  /**
   * Taille de police changée pendant qu'Alpaga tourne (#1003, `fontScale` dans le
   * manifeste) : la page la relit, sans que l'activité soit recréée ni la page rechargée.
   */
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    bridge.scale = newConfig.fontScale
    page?.evaluateJavascript("dispatchEvent(new Event('alpaga-police'))", null)
  }

  /**
   * La page s'affiche sous les barres du système (bord à bord). La WebView ne
   * donne pas leurs hauteurs à `env(safe-area-inset-*)` et ne rétrécit pas
   * quand le clavier s'ouvre : l'activité s'en charge.
   */
  override fun onWebViewCreate(webView: WebView) {
    // Retour : ferme la page du dessus (fil, canal, fenêtre…), puis met
    // Alpaga en arrière-plan, sans le quitter, comme les autres messageries.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        if (webView.canGoBack()) webView.goBack() else moveTaskToBack(true)
      }
    })
    page = webView
    bridge.scale = resources.configuration.fontScale
    webView.addJavascriptInterface(bridge, "AlpagaAndroid")
    // Taille de police du téléphone (#1003) : la WebView la suit d'elle-même par `textZoom`,
    // mais grossit alors tout, y compris les initiales et les onglets dessinés dans une case
    // fixe. La page s'en charge (`textsize.ts`), comme sur iPhone : elle lit l'échelle par
    // `PageBridge.fontScale` et la pose par `text-size-adjust`, que la WebView n'applique
    // que dans ce mode de disposition.
    webView.settings.textZoom = 100
    webView.settings.layoutAlgorithm = WebSettings.LayoutAlgorithm.TEXT_AUTOSIZING
    val density = resources.displayMetrics.density
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, windowInsets ->
      val bars = windowInsets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      )
      val ime = windowInsets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      // Clavier ouvert : la page s'arrête au-dessus de lui, sans marge en bas.
      val bottom = if (ime > 0) 0 else bars.bottom
      bridge.json = "{\"top\":${bars.top / density},\"right\":${bars.right / density}," +
        "\"bottom\":${bottom / density},\"left\":${bars.left / density},\"ime\":${ime > 0}}"
      val params = view.layoutParams as ViewGroup.MarginLayoutParams
      if (params.bottomMargin != ime) {
        params.bottomMargin = ime
        view.layoutParams = params
      }
      webView.evaluateJavascript("dispatchEvent(new Event('alpaga-insets'))", null)
      windowInsets
    }
  }

  companion object {
    /** Dernière reprise après la mort du processus de rendu (`SystemClock.elapsedRealtime`). */
    private var lastRendererRestart = 0L

    /** Le moteur relève le plantage de la page, si l'agent envoie les rapports d'erreur (`lib.rs`). */
    @JvmStatic
    external fun pageCrashed()

    /**
     * Le processus de rendu de la WebView est mort : plantage de Chromium, ou
     * arrêt par le système quand la mémoire manque. Sans réponse, Android
     * arrête toute l'app, moteur compris. Appelé par le client de la WebView
     * que génère wry (`.cargo/config.toml`, #297).
     *
     * L'activité est recréée comme après une rotation : wry y crée une nouvelle
     * WebView, à la même adresse et avec les mêmes gestionnaires, IPC compris.
     * Le moteur Rust n'a pas bougé : la page retrouve la session ouverte.
     */
    fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
      val activity = view.context as? MainActivity ?: return false
      Log.w("alpaga", "processus de rendu de la WebView perdu (plantage : ${detail.didCrash()})")
      // Un plantage est un défaut à signaler (#1696) ; un arrêt faute de mémoire, non.
      // Un rapport manqué ne doit pas empêcher de rouvrir la page.
      if (detail.didCrash()) runCatching { pageCrashed() }
      // Sans son processus de rendu, la WebView ne sert plus : Android demande
      // de la retirer de l'écran et de la détruire.
      (view.parent as? ViewGroup)?.removeView(view)
      view.destroy()
      // Une page qui replante aussitôt ne doit pas tourner en boucle : la
      // seconde fois, l'activité se ferme, comme après un retrait des apps
      // récentes.
      val now = SystemClock.elapsedRealtime()
      val again = lastRendererRestart != 0L && now - lastRendererRestart < 30_000
      lastRendererRestart = now
      Handler(Looper.getMainLooper()).post {
        if (activity.isFinishing || activity.isDestroyed) return@post
        if (again) activity.finish() else activity.recreate()
      }
      return true
    }
  }

  /** Appelé par la page : `window.AlpagaAndroid`. */
  inner class PageBridge {
    @Volatile var json = "{\"top\":0,\"right\":0,\"bottom\":0,\"left\":0,\"ime\":false}"

    @Volatile var scale = 1f

    /** Échelle de police choisie dans les réglages du téléphone : 1 par défaut, 2 au plus grand. */
    @JavascriptInterface
    fun fontScale(): Float = scale

    /** Marges des barres du système et clavier, en pixels CSS. */
    @JavascriptInterface
    fun insets(): String = json

    /**
     * Thème choisi dans Alpaga, qui peut différer de celui du téléphone :
     * icônes des barres du système (heure, batterie, navigation) foncées sur
     * le thème clair, claires sur le sombre.
     */
    /**
     * La page a gardé en mémoire les photos prises qu'elle vient de recevoir
     * (`takeCameraPhotos`, #383) : le téléphone n'en garde rien, envoyées,
     * retirées ou abandonnées.
     */
    @JavascriptInterface
    fun clearPhotos() = deletePhotos { true }

    @JavascriptInterface
    fun systemBars(dark: Boolean) {
      runOnUiThread {
        WindowCompat.getInsetsController(window, window.decorView).apply {
          isAppearanceLightStatusBars = !dark
          isAppearanceLightNavigationBars = !dark
        }
      }
    }

    /**
     * Feuille de partage d'Android pour une copie déchiffrée d'une pièce jointe
     * (#336), écrite par le moteur (`media_export`). L'app choisie la lit par le
     * FileProvider, en lecture seule ; la copie est effacée au retour dans Alpaga
     * (`onResume`). `false` : rien à partager.
     */
    @JavascriptInterface
    fun share(path: String): Boolean {
      val file = exported(path) ?: return false
      val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", file)
      val send = Intent(Intent.ACTION_SEND).apply {
        type = mimeOf(file)
        putExtra(Intent.EXTRA_STREAM, uri)
        // Aperçu du fichier dans la feuille, et droit de lecture transmis avec lui.
        clipData = ClipData.newRawUri(file.name, uri)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      shared = file
      runOnUiThread { startActivity(Intent.createChooser(send, null)) }
      return true
    }

    /** Partage reçu d'une autre app (#962), décrit en JSON ; vide : aucun n'attend. */
    @JavascriptInterface
    fun pendingShare(): String = IncomingShares.pending(this@MainActivity)

    /** Un morceau d'un de ses fichiers, en base64 ; vide à la fin, `null` s'il manque. */
    @JavascriptInterface
    fun readShare(id: String, index: Int, offset: Int): String? =
      IncomingShares.read(this@MainActivity, id, index, offset)

    /** Le partage est dans une zone de saisie, ou abandonné : sa copie est effacée. */
    @JavascriptInterface
    fun dropShare(id: String) = IncomingShares.drop(this@MainActivity, id)

    /** Plus gros fichier que le serveur accepte : au-delà, un partage n'est pas copié. */
    @JavascriptInterface
    fun setShareLimit(bytes: Double) = IncomingShares.setLimit(this@MainActivity, bytes.toLong())

    /** Android 10 et plus : Téléchargements s'écrit sans autorisation. */
    @JavascriptInterface
    fun canSaveToDownloads(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

    /**
     * Enregistre dans Téléchargements une copie écrite par le moteur (#336), hors
     * du fil de la page, puis l'efface. La page reçoit ensuite `alpaga-download`,
     * avec `id` et le nom donné par Android (« nom (1).pdf » si le sien est
     * pris), ou `null` en cas d'échec.
     */
    @JavascriptInterface
    fun saveToDownloads(path: String, id: String) {
      val file = exported(path)
      thread(name = "alpaga-telechargements") {
        val name = if (file != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) download(file) else null
        file?.delete()
        val detail = JSONObject().put("id", id).put("name", name ?: JSONObject.NULL)
        runOnUiThread {
          page?.evaluateJavascript("dispatchEvent(new CustomEvent('alpaga-download', { detail: $detail }))", null)
        }
      }
    }

    /** Copie dans Téléchargements, par MediaStore ; rend le nom gardé par Android. */
    @RequiresApi(Build.VERSION_CODES.Q)
    private fun download(file: File): String? {
      val values = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
        put(MediaStore.MediaColumns.MIME_TYPE, mimeOf(file))
        put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        // Invisible des autres apps tant que la copie n'est pas finie.
        put(MediaStore.MediaColumns.IS_PENDING, 1)
      }
      val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return null
      return try {
        contentResolver.openOutputStream(uri)?.use { out -> file.inputStream().use { it.copyTo(out) } }
          ?: throw IOException("Téléchargements inaccessible")
        contentResolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        contentResolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
          if (cursor.moveToFirst()) cursor.getString(0) else null
        } ?: file.name
      } catch (e: Exception) {
        Log.w("alpaga", "copie dans Téléchargements impossible", e)
        contentResolver.delete(uri, null, null)
        null
      }
    }

    /**
     * Une copie du dossier des partages (`cache/partage`), et rien d'autre : la
     * page ne peut désigner aucun autre fichier de l'app.
     */
    private fun exported(path: String): File? {
      val exports = File(cacheDir, "partage").canonicalFile
      val file = File(path).canonicalFile
      return file.takeIf { it.isFile && it.parentFile == exports }
    }

    /** Type du fichier, d'après son extension. */
    private fun mimeOf(file: File): String =
      MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
  }
}
