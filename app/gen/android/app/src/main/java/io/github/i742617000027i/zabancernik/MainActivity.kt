package io.github.i742617000027i.zabancernik

import android.graphics.Color
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

/** Powłoka: cały interfejs jest w app/ui, tu tylko to, czego strona nie zrobi sama. */
class MainActivity : TauriActivity() {
  private var web: WebView? = null
  @Volatile private var insets = "[0,0,0,0]"

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    web = webView
    webView.setBackgroundColor(Color.TRANSPARENT)
    webView.addJavascriptInterface(Bridge(), "ZabancernikAndroid")

    // Strona rysuje się pod paskami systemu i sama zostawia na nie miejsce; klawiatura ją skraca.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { root, all ->
      val bars = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = all.getInsets(WindowInsetsCompat.Type.ime()).bottom
      root.setPadding(0, 0, 0, keyboard)
      val density = resources.displayMetrics.density
      val bottom = if (keyboard > 0) 0 else bars.bottom
      insets = listOf(bars.top, bars.right, bottom, bars.left).joinToString(",", "[", "]") { (it / density).toString() }
      webView.evaluateJavascript("window.zabancernikInsets?.(...$insets)", null)
      WindowInsetsCompat.CONSUMED
    }

    // „Wstecz” zamyka to, co jest na wierzchu, a na samym czacie chowa aplikację bez rozłączania.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("window.zabancernikBack?.()") { if (it != "true") moveTaskToBack(true) }
      }
    })
  }

  /** Widzą to też ramki z filmami, więc są tu tylko nieszkodliwe rzeczy. */
  inner class Bridge {
    @JavascriptInterface fun insets(): String = insets

    @JavascriptInterface fun setDark(dark: Boolean) = runOnUiThread {
      window.decorView.setBackgroundColor(Color.parseColor(if (dark) "#121317" else "#FFFFFF"))
      WindowCompat.getInsetsController(window, window.decorView).apply {
        isAppearanceLightStatusBars = !dark
        isAppearanceLightNavigationBars = !dark
      }
    }
  }
}
