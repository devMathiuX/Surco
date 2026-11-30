package io.github.devmathiux.surco

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

/**
 * Idioma de la app: el del teléfono, o español o inglés a mano (Ajustes).
 * Se guarda en el teléfono (no viaja con la cuenta) y se aplica envolviendo
 * el `Context` de la actividad y de la app.
 */
object Lang {
    const val SYSTEM = ""
    const val ES = "es"
    const val EN = "en"
    val choices = listOf(SYSTEM, ES, EN)

    private const val PREFS = "surco"
    private const val KEY = "language"

    fun get(ctx: Context): String =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, SYSTEM).orEmpty()

    fun set(ctx: Context, code: String) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, code).apply()
        cached = null
    }

    @Volatile
    private var cached: Pair<String, Context>? = null

    /** `ctx` con el idioma elegido (sin cambios si es el del teléfono). */
    fun wrap(ctx: Context): Context {
        val code = get(ctx)
        if (code == SYSTEM) return ctx
        val config = Configuration(ctx.resources.configuration)
        config.setLocale(Locale.forLanguageTag(code))
        return ctx.createConfigurationContext(config)
    }

    /** Para textos fuera de la interfaz (avisos del modelo): cacheado. */
    fun resources(app: Context): Context {
        val code = get(app)
        cached?.let { (c, ctx) -> if (c == code) return ctx }
        return wrap(app).also { cached = code to it }
    }
}
