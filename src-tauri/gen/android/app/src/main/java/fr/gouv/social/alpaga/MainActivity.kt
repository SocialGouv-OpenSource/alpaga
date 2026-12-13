package fr.gouv.social.alpaga

import android.graphics.Color
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private val bridge = InsetsBridge()

  // Retour géré ici : wry fermerait l'activité, et l'app avec, une fois
  // l'historique de la page épuisé.
  override val handleBackNavigation: Boolean = false

  override fun onCreate(savedInstanceState: Bundle?) {
    // Les en-têtes d’Alpaga suivent le thème (blanc et gris en clair, sombres
    // en sombre) : heure et icônes de la barre d'état en foncé ou en clair
    // selon l’apparence du téléphone.
    enableEdgeToEdge(statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT))
    super.onCreate(savedInstanceState)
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
    webView.addJavascriptInterface(bridge, "AlpagaAndroid")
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

  /** Lu par la page : `window.AlpagaAndroid.insets()`, en pixels CSS. */
  class InsetsBridge {
    @Volatile var json = "{\"top\":0,\"right\":0,\"bottom\":0,\"left\":0,\"ime\":false}"

    @JavascriptInterface
    fun insets(): String = json
  }
}
