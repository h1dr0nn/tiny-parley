package com.h1dr0n.tinyparley

import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private var web: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    Phone.attach(this)
    super.onCreate(savedInstanceState)
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { v, all ->
      val bars = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = all.getInsets(WindowInsetsCompat.Type.ime()).bottom
      // the page ends where the keyboard begins
      v.setPadding(0, 0, 0, keyboard)
      Phone.insets = Insets.of(bars.left, bars.top, bars.right, if (keyboard > 0) 0 else bars.bottom)
      web?.evaluateJavascript("window.setInsets?.('${Phone.insetsText()}')", null)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    webView.overScrollMode = View.OVER_SCROLL_NEVER
  }

  override fun onDestroy() {
    Phone.detach(this)
    super.onDestroy()
  }
}
