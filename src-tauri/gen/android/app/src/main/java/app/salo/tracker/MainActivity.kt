package app.salo.tracker

import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  // Night canvas: the app's default look until the page reports its own colour.
  private val initialBg = Color.rgb(22, 18, 16)

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT)
    )
    super.onCreate(savedInstanceState)

    val rootView = findViewById<View>(android.R.id.content)
    applyBarColor(initialBg)
    ViewCompat.setOnApplyWindowInsetsListener(rootView) { view, windowInsets ->
      val insets = windowInsets.getInsets(
        WindowInsetsCompat.Type.systemBars()
          or WindowInsetsCompat.Type.displayCutout()
          or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(insets.left, insets.top, insets.right, insets.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    webView.setBackgroundColor(initialBg)
    webView.addJavascriptInterface(SystemBars(), "SaloSystemBars")
  }

  // The status and gesture bar areas show the root view's background: paint it the
  // page's canvas colour, with dark icons on a light canvas and light icons on a dark one.
  private fun applyBarColor(color: Int) {
    findViewById<View>(android.R.id.content).setBackgroundColor(color)
    window.decorView.setBackgroundColor(color)
    val light = ColorUtils.calculateLuminance(color) > 0.5
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = light
      isAppearanceLightNavigationBars = light
    }
  }

  inner class SystemBars {
    @JavascriptInterface
    fun setColor(css: String) {
      val color = parseCssColor(css) ?: return
      runOnUiThread { applyBarColor(color) }
    }
  }

  private fun parseCssColor(css: String): Int? {
    val s = css.trim()
    Regex("""^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})""").find(s)?.let { m ->
      val (r, g, b) = m.destructured
      return Color.rgb(r.toInt().coerceIn(0, 255), g.toInt().coerceIn(0, 255), b.toInt().coerceIn(0, 255))
    }
    return try { Color.parseColor(s) } catch (_: IllegalArgumentException) { null }
  }
}
