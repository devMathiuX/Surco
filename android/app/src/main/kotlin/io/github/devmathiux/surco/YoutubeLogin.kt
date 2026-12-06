package io.github.devmathiux.surco

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import androidx.javascriptengine.IsolateStartupParameters
import androidx.javascriptengine.JavaScriptSandbox
import io.github.devmathiux.surco.core.YoutubeBridge
import java.security.KeyStore
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject

/**
 * Sesión de YouTube (cuenta de Google) para los videos con restricción de
 * edad. Las cookies se guardan cifradas con una clave del Android Keystore
 * (no se puede sacar del teléfono).
 */
object YoutubeSession {
    private const val PREFS = "youtube"
    private const val KEY = "session"
    private const val ALIAS = "surco_youtube_session"

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    fun save(ctx: Context, cookies: String) {
        try {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key())
            val data = cipher.iv + cipher.doFinal(cookies.toByteArray(Charsets.UTF_8))
            ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                .putString(KEY, Base64.encodeToString(data, Base64.NO_WRAP))
                .apply()
        } catch (e: Exception) {
            Log.w("Surco", "no se pudo guardar la sesión de YouTube", e)
        }
    }

    fun load(ctx: Context): String? {
        val stored = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null) ?: return null
        return try {
            val data = Base64.decode(stored, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, data, 0, 12))
            String(cipher.doFinal(data, 12, data.size - 12), Charsets.UTF_8)
        } catch (e: Exception) {
            Log.w("Surco", "no se pudo leer la sesión de YouTube", e)
            null
        }
    }

    fun clear(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove(KEY).apply()
        try {
            KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(ALIAS)
        } catch (_: Exception) {
        }
        // Las cookies de la vista web del login también.
        android.webkit.CookieManager.getInstance().removeAllCookies(null)
    }
}

/**
 * Lo que el núcleo pide para los videos +18: correr el solver de JavaScript
 * de yt-dlp (en V8, con JavaScriptSandbox de Android System WebView) y
 * guardar las cookies renovadas.
 */
class AndroidYoutubeBridge(private val ctx: Context) : YoutubeBridge {
    @Volatile private var sandbox: JavaScriptSandbox? = null

    @Synchronized
    private fun sandbox(): JavaScriptSandbox {
        sandbox?.let { return it }
        return JavaScriptSandbox.createConnectedInstanceAsync(ctx).get(30, TimeUnit.SECONDS).also { sandbox = it }
    }

    override fun evaluateJs(script: String): String = try {
        if (!JavaScriptSandbox.isSupported()) {
            error("este Android no tiene el motor de JavaScript necesario (actualizá Android System WebView)")
        }
        val box = sandbox()
        // El script trae el reproductor de YouTube entero (varios MB).
        if (!box.isFeatureSupported(JavaScriptSandbox.JS_FEATURE_EVALUATE_WITHOUT_TRANSACTION_LIMIT)) {
            error("actualizá Android System WebView para escuchar videos +18")
        }
        val params = IsolateStartupParameters()
        if (box.isFeatureSupported(JavaScriptSandbox.JS_FEATURE_ISOLATE_MAX_HEAP_SIZE)) {
            params.maxHeapSizeBytes = 512L * 1024 * 1024
        }
        box.createIsolate(params).use { isolate ->
            isolate.evaluateJavaScriptAsync(script).get(120, TimeUnit.SECONDS)
        }
    } catch (e: Exception) {
        // Si se cayó el proceso del motor, se arma de nuevo la próxima vez.
        synchronized(this) {
            try { sandbox?.close() } catch (_: Exception) {}
            sandbox = null
        }
        Log.w("Surco", "falló el JavaScript de YouTube", e)
        JSONObject().put("type", "error").put("error", e.message ?: e.toString()).toString()
    }

    override fun saveSession(cookies: String) = YoutubeSession.save(ctx, cookies)
}
