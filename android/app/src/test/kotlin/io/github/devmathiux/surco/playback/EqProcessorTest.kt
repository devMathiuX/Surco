package io.github.devmathiux.surco.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.sin

class EqProcessorTest {
    @After
    fun reset() = Eq.set(EqSettings())

    /** Amplitud de salida de un seno de `freq` Hz (16 bits, mono, 48 kHz). */
    private fun peak(freq: Float): Float {
        val p = EqProcessor()
        p.configure(AudioProcessor.AudioFormat(48_000, 1, C.ENCODING_PCM_16BIT))
        p.flush()
        val n = 48_000
        val input = ByteBuffer.allocateDirect(n * 2).order(ByteOrder.nativeOrder())
        for (i in 0 until n) input.putShort((0.25f * 32767 * sin(2 * PI * freq * i / 48_000)).toInt().toShort())
        input.flip()
        p.queueInput(input)
        val out = p.output
        var max = 0f
        var i = 0
        while (out.hasRemaining()) {
            val v = abs(out.short / 32768f)
            if (i++ > n / 2) max = maxOf(max, v)
        }
        return max
    }

    @Test
    fun offLeavesSamplesAlone() {
        assertEquals(0.25f, peak(1000f), 0.01f)
    }

    @Test
    fun bandBoostsItsFrequencyOnly() {
        // Como el test de la PC: +12 dB en 1 kHz (×3,98), con la atenuación previa.
        val gains = MutableList(10) { 0f }.also { it[5] = 12f }
        Eq.set(EqSettings(true, gains))
        val pre = 10f.pow(-12f * 0.7f / 20f)
        val at1k = peak(1000f)
        val at100 = peak(100f)
        assertEquals(3.98f, at1k / 0.25f / pre, 0.3f)
        assertEquals(1f, at100 / 0.25f / pre, 0.1f)
        assertTrue(at1k > 0.3f)
    }

    @Test
    fun settingRoundTrips() {
        val s = EqSettings(true, EqPreset.Rock.gains)
        assertEquals(s, EqSettings.parse(s.format()))
        assertEquals("1;5.0,4.0,2.0,-1.0,-2.0,-1.0,2.0,3.0,4.0,4.0", s.format())
        assertEquals(null, EqSettings.parse("1;1,2"))
    }
}
