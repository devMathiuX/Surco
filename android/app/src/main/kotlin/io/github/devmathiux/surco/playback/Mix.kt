package io.github.devmathiux.surco.playback

import io.github.devmathiux.surco.core.Core

/**
 * Volumen parejo y transición entre canciones (los mismos ajustes que la
 * PC: "normalize" y "crossfade"). La interfaz los cambia y el servicio los
 * lee en cada vuelta de [PlaybackService].
 */
object Mix {
    /** Bajar las canciones que suenan más fuerte que la referencia de YouTube. */
    @Volatile
    var normalize = false

    /** Largo de la transición, en ms (0 = sin transición). */
    @Volatile
    var crossfadeMs = 0L

    /** Segundos que se ofrecen (0 = apagada), los mismos que en la PC. */
    val CROSSFADES = listOf(0, 3, 6, 10)

    fun load(core: Core) {
        normalize = runCatching { core.setting("normalize") }.getOrNull() == "1"
        crossfadeMs = (runCatching { core.setting("crossfade") }.getOrNull()?.toLongOrNull() ?: 0L)
            .coerceIn(0L, 12L) * 1000
    }

    /**
     * Curva de potencia constante (0-1): a mitad de la transición las dos
     * canciones suenan a ~0,7 cada una y el volumen total no baja.
     */
    fun curve(level: Float): Float = kotlin.math.sin(level.coerceIn(0f, 1f) * Math.PI.toFloat() / 2)
}
