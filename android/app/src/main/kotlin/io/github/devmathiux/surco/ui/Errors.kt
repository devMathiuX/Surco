package io.github.devmathiux.surco.ui

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.util.Log
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.HourglassEmpty
import androidx.compose.material.icons.filled.WifiOff
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import io.github.devmathiux.surco.Lang
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.ErrorKind
import io.github.devmathiux.surco.core.SurcoException
import io.github.devmathiux.surco.core.errorKind
import io.github.devmathiux.surco.core.readableError

/**
 * Avisos de error cortos y claros: "Sin conexión a internet" en vez de toda
 * la cadena de "error sending request for url…". El detalle va al log.
 * El núcleo de Rust decide el tipo (igual que en la PC y el iPhone).
 */
object Errors {
    private const val TAG = "Surco"

    /** ¿El teléfono no tiene internet ahora? */
    fun offline(context: Context): Boolean {
        val cm = context.getSystemService(ConnectivityManager::class.java) ?: return false
        val caps = runCatching { cm.getNetworkCapabilities(cm.activeNetwork) }.getOrNull()
        return caps == null || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    /** El texto técnico entero: el mensaje y sus causas, con el tipo de cada una. */
    fun raw(e: Throwable): String =
        generateSequence(e) { it.cause }
            .take(6)
            .joinToString(": ") { "${it.javaClass.simpleName} ${it.message.orEmpty()}" }

    /**
     * El aviso para el usuario. Con [context] ("No se pudo importar") los
     * errores raros dicen al menos qué falló.
     */
    fun message(app: Context, e: Throwable?, context: String? = null): String {
        if (e == null) return context ?: str(app, R.string.error_generic)
        Log.w(TAG, "error: ${raw(e)}")
        // Los de la cuenta y los de "eso no sirve" ya vienen escritos para
        // el usuario.
        if (e is SurcoException.Invalid || e is SurcoException.SignedOut || e is SurcoException.Paused) {
            val m = e.message.orEmpty()
            if (readableError(m)) return m
        }
        return friendly(app, raw(e), e.message.orEmpty(), context)
    }

    /**
     * Lo mismo, a partir del texto: [raw] decide el tipo y [shown] es lo que
     * se muestra si es otra cosa y se entiende.
     */
    fun friendly(app: Context, raw: String, shown: String = raw, context: String? = null): String {
        if (offline(app)) return str(app, R.string.error_offline)
        return when (errorKind(raw)) {
            ErrorKind.OFFLINE -> str(app, R.string.error_offline)
            ErrorKind.TIMEOUT -> str(app, R.string.error_timeout)
            ErrorKind.BLOCKED -> str(app, R.string.error_blocked)
            ErrorKind.SERVER -> str(app, R.string.error_server)
            ErrorKind.NOT_FOUND -> str(app, R.string.error_not_found)
            ErrorKind.OTHER -> {
                val m = shown.trim()
                when {
                    readableError(m) && context != null -> "$context: $m"
                    readableError(m) -> m
                    else -> context ?: str(app, R.string.error_generic)
                }
            }
        }
    }

    /** ¿Es un aviso de "no hay internet"? (para no repetirlo de fondo). */
    fun isOfflineNotice(app: Context, text: String?): Boolean =
        text == str(app, R.string.error_offline) || text == str(app, R.string.error_timeout)

    private fun str(app: Context, id: Int) = Lang.resources(app).getString(id)
}

/** Ícono que acompaña a un aviso de error, o null si el aviso no es de error. */
@Composable
fun errorIcon(text: String): ImageVector? {
    val offline = stringResource(R.string.error_offline)
    val timeout = stringResource(R.string.error_timeout)
    val others = listOf(
        stringResource(R.string.error_blocked),
        stringResource(R.string.error_server),
        stringResource(R.string.error_generic),
    )
    val play = stringResource(R.string.error_play)
    return when {
        text == offline -> Icons.Filled.WifiOff
        text == timeout -> Icons.Filled.HourglassEmpty
        text in others || text.startsWith(play) -> Icons.Filled.ErrorOutline
        else -> null
    }
}
