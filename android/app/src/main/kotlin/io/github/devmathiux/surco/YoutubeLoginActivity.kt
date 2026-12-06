package io.github.devmathiux.surco

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import io.github.devmathiux.surco.core.youtubeSessionValid
import io.github.devmathiux.surco.core.youtubeSignInUrl
import io.github.devmathiux.surco.ui.P
import io.github.devmathiux.surco.ui.SurcoTheme
import io.github.devmathiux.surco.ui.palette

/**
 * Login con Google en una vista web: la página real de Google. Al volver a
 * youtube.com con la sesión abierta, se guardan las cookies de youtube.com
 * (cifradas) y se pasan al núcleo.
 */
class YoutubeLoginActivity : ComponentActivity() {
    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val theme = palette(
            runCatching { core.setting("theme") }.getOrNull(),
            runCatching { core.setting("theme_background") }.getOrNull(),
            runCatching { core.setting("theme_accent") }.getOrNull(),
        )
        setContent {
            SurcoTheme(theme) {
                var loading by remember { mutableStateOf(true) }
                Column(Modifier.fillMaxSize().background(P.background).systemBarsPadding()) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = { finish() }) { Icon(Icons.Filled.Close, stringResource(R.string.cancel), tint = P.text) }
                        Text(stringResource(R.string.youtube_sign_in), color = P.text)
                    }
                    if (loading) LinearProgressIndicator(Modifier.fillMaxWidth(), color = P.accent)
                    AndroidView(
                        modifier = Modifier.fillMaxSize(),
                        factory = { ctx ->
                            WebView(ctx).apply {
                                settings.javaScriptEnabled = true
                                settings.domStorageEnabled = true
                                // Google no deja entrar desde vistas web marcadas como tales
                                // ("; wv"): se presenta como el navegador del teléfono.
                                settings.userAgentString = settings.userAgentString
                                    .replace("; wv", "")
                                    .replace(Regex("Version/\\d+\\.\\d+ "), "")
                                CookieManager.getInstance().setAcceptCookie(true)
                                CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
                                webViewClient = object : WebViewClient() {
                                    override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                                        loading = true
                                    }

                                    override fun onPageFinished(view: WebView, url: String) {
                                        loading = false
                                        checkSession(url)
                                    }
                                }
                                loadUrl(youtubeSignInUrl())
                            }
                        },
                    )
                }
            }
        }
    }

    private var done = false

    private fun checkSession(url: String) {
        if (done) return
        val host = Uri.parse(url).host ?: return
        if (host != "youtube.com" && !host.endsWith(".youtube.com")) return
        val cookies = CookieManager.getInstance().getCookie("https://www.youtube.com") ?: return
        if (!youtubeSessionValid(cookies)) return
        done = true
        CookieManager.getInstance().flush()
        YoutubeSession.save(this, cookies)
        core.setYoutubeSession(cookies)
        setResult(Activity.RESULT_OK)
        finish()
    }
}
