package io.github.devmathiux.surco.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * Ecualizador de 10 bandas, el mismo de la PC (crates/player/src/eq.rs):
 * mismas frecuencias, filtros, ajustes de fábrica y el mismo ajuste
 * guardado (`equalizer` = "1;g1,…,g10"), que viaja con la cuenta.
 */
data class EqSettings(val enabled: Boolean = false, val gains: List<Float> = List(BANDS.size) { 0f }) {
    /** Si cambia algo el sonido. */
    val active: Boolean get() = enabled && gains.any { abs(it) >= FLAT }

    fun format(): String = (if (enabled) "1" else "0") + ";" + gains.joinToString(",") { "%.1f".format(java.util.Locale.ROOT, it) }

    companion object {
        fun parse(s: String?): EqSettings? {
            val (on, rest) = s?.split(';', limit = 2)?.takeIf { it.size == 2 } ?: return null
            val values = rest.split(',').map { it.trim().toFloatOrNull() ?: return null }
            if (values.size != BANDS.size) return null
            return EqSettings(on == "1", values.map { it.coerceIn(-MAX_GAIN, MAX_GAIN) })
        }
    }
}

/** Frecuencias centrales de las bandas, en Hz. */
val BANDS = floatArrayOf(31f, 62f, 125f, 250f, 500f, 1000f, 2000f, 4000f, 8000f, 16000f)

/** Ganancia máxima de cada banda, en dB (para arriba y para abajo). */
const val MAX_GAIN = 12f

private const val Q = 1.41f
private const val FLAT = 0.05f

/** Ajustes de fábrica (los de la PC). */
enum class EqPreset(val gains: List<Float>) {
    Flat(List(10) { 0f }),
    Bass(listOf(6f, 5f, 4f, 2f, 0f, 0f, 0f, 0f, 0f, 0f)),
    Treble(listOf(0f, 0f, 0f, 0f, 0f, 1f, 2f, 4f, 5f, 6f)),
    Vocal(listOf(-2f, -2f, -1f, 1f, 3f, 4f, 3f, 1f, 0f, -1f)),
    Rock(listOf(5f, 4f, 2f, -1f, -2f, -1f, 2f, 3f, 4f, 4f)),
    Pop(listOf(-1f, 1f, 3f, 4f, 3f, 0f, -1f, -1f, 1f, 2f)),
    Electronic(listOf(5f, 4f, 1f, 0f, -2f, 1f, 0f, 2f, 4f, 5f)),
    Acoustic(listOf(3f, 2f, 1f, 1f, 2f, 2f, 3f, 3f, 2f, 1f)),
    ;

    companion object {
        fun matching(gains: List<Float>): EqPreset? =
            entries.firstOrNull { p -> p.gains.zip(gains).all { (a, b) -> abs(a - b) < FLAT } }
    }
}

/** El ajuste actual, compartido entre la interfaz y el reproductor (mismo proceso). */
object Eq {
    @Volatile
    var settings = EqSettings()
        private set

    @Volatile
    var version = 0
        private set

    fun set(s: EqSettings) {
        settings = s
        version++
    }
}

/** Coeficientes de un biquad normalizado (Audio EQ Cookbook). */
private class Coefs(val b0: Float, val b1: Float, val b2: Float, val a1: Float, val a2: Float)

private fun coefs(shape: Int, freq: Float, gainDb: Float, rate: Float): Coefs {
    val a = 10f.pow(gainDb / 40f)
    val w0 = 2f * PI.toFloat() * freq / rate
    val s = sin(w0)
    val c = cos(w0)
    val b0: Float
    val b1: Float
    val b2: Float
    val a0: Float
    val a1: Float
    val a2: Float
    if (shape == PEAK) {
        val alpha = s / (2f * Q)
        b0 = 1f + alpha * a; b1 = -2f * c; b2 = 1f - alpha * a
        a0 = 1f + alpha / a; a1 = -2f * c; a2 = 1f - alpha / a
    } else {
        val alpha = s / 2f * sqrt(2f)
        val k = 2f * sqrt(a) * alpha
        if (shape == LOW) {
            b0 = a * ((a + 1) - (a - 1) * c + k); b1 = 2 * a * ((a - 1) - (a + 1) * c); b2 = a * ((a + 1) - (a - 1) * c - k)
            a0 = (a + 1) + (a - 1) * c + k; a1 = -2 * ((a - 1) + (a + 1) * c); a2 = (a + 1) + (a - 1) * c - k
        } else {
            b0 = a * ((a + 1) + (a - 1) * c + k); b1 = -2 * a * ((a - 1) + (a + 1) * c); b2 = a * ((a + 1) + (a - 1) * c - k)
            a0 = (a + 1) - (a - 1) * c + k; a1 = 2 * ((a - 1) - (a + 1) * c); a2 = (a + 1) - (a - 1) * c - k
        }
    }
    return Coefs(b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0)
}

private const val LOW = 0
private const val PEAK = 1
private const val HIGH = 2

/**
 * Procesador de audio de ExoPlayer que aplica [Eq]. Acepta PCM de 16 bits
 * y float; apagado (o todo en 0 dB) copia las muestras sin tocarlas.
 */
@OptIn(UnstableApi::class)
class EqProcessor : BaseAudioProcessor() {
    private var version = -1
    private var active = false
    private var preamp = 1f
    private var filters: Array<Coefs> = emptyArray()
    /** Estado (z1, z2) por banda y canal. */
    private var z = FloatArray(0)
    private var channels = 0
    private var rate = 0
    private var float = false

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT && inputAudioFormat.encoding != C.ENCODING_PCM_FLOAT) {
            throw AudioProcessor.UnhandledAudioFormatException(inputAudioFormat)
        }
        channels = inputAudioFormat.channelCount
        rate = inputAudioFormat.sampleRate
        float = inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT
        version = -1
        return inputAudioFormat
    }

    private fun configure() {
        val eq = Eq.settings
        version = Eq.version
        active = eq.active && rate > 0
        preamp = 10f.pow(-(eq.gains.maxOrNull() ?: 0f).coerceAtLeast(0f) * 0.7f / 20f)
        val nyquist = rate / 2f
        val list = mutableListOf<Coefs>()
        if (active) {
            for (i in BANDS.indices) {
                val g = eq.gains[i]
                if (abs(g) < FLAT || BANDS[i] >= nyquist * 0.95f) continue
                val shape = when (i) {
                    0 -> LOW
                    BANDS.size - 1 -> HIGH
                    else -> PEAK
                }
                list += coefs(shape, BANDS[i], g.coerceIn(-MAX_GAIN, MAX_GAIN), rate.toFloat())
            }
        }
        if (list.size != filters.size) z = FloatArray(list.size * channels * 2)
        filters = list.toTypedArray()
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        if (version != Eq.version) configure()
        val out = replaceOutputBuffer(size)
        if (!active || filters.isEmpty() || channels == 0) {
            out.put(inputBuffer)
            out.flip()
            return
        }
        val bands = filters.size
        val input = inputBuffer.order(ByteOrder.nativeOrder())
        var ch = 0
        while (input.hasRemaining()) {
            var x = (if (float) input.float else input.short / 32768f) * preamp
            for (b in 0 until bands) {
                val f = filters[b]
                val zi = (ch * bands + b) * 2
                val y = f.b0 * x + z[zi]
                z[zi] = f.b1 * x - f.a1 * y + z[zi + 1]
                z[zi + 1] = f.b2 * x - f.a2 * y
                x = y
            }
            x = x.coerceIn(-1f, 1f)
            if (float) out.putFloat(x) else out.putShort((x * 32767f).toInt().toShort())
            ch = (ch + 1) % channels
        }
        out.flip()
    }

    override fun onFlush() {
        z.fill(0f)
    }

    override fun onReset() {
        z = FloatArray(0)
        filters = emptyArray()
        version = -1
    }
}
