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
     * Nivel de la transición (0-1) en la posición `pos` de una canción de
     * `duration` ms: sube al empezar y baja al terminar, con curva de
     * potencia constante.
     */
    fun fade(pos: Long, duration: Long): Float {
        val f = crossfadeMs
        if (f <= 0 || duration <= 0 || duration < f * 3) return 1f
        val edge = minOf(pos, duration - pos).coerceAtLeast(0)
        if (edge >= f) return 1f
        val x = edge.toFloat() / f
        return kotlin.math.sin(x * Math.PI.toFloat() / 2)
    }
}
