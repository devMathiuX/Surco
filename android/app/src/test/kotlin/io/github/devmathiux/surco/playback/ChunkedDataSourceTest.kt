package io.github.devmathiux.surco.playback

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test
import org.mockito.Mockito.mock

/** Servidor falso: respeta el rango pedido y manda Content-Range. */
private class FakeServer(private val data: ByteArray) : DataSource {
    val opened = mutableListOf<Pair<Long, Long>>()
    private var pos = 0
    private var until = 0
    private var spec: DataSpec? = null

    override fun addTransferListener(transferListener: TransferListener) {}
    override fun open(dataSpec: DataSpec): Long {
        spec = dataSpec
        pos = dataSpec.position.toInt()
        val len = if (dataSpec.length == C.LENGTH_UNSET.toLong()) data.size - pos else minOf(dataSpec.length.toInt(), data.size - pos)
        until = pos + len
        opened += dataSpec.position to dataSpec.length
        return len.toLong()
    }
    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (pos >= until) return C.RESULT_END_OF_INPUT
        val n = minOf(length, until - pos, 7_000)
        System.arraycopy(data, pos, buffer, offset, n)
        pos += n
        return n
    }
    override fun getUri(): Uri? = null
    override fun getResponseHeaders(): Map<String, List<String>> =
        mapOf("content-range" to listOf("bytes ${spec?.position}-${until - 1}/${data.size}"))
    override fun close() {}
}

class ChunkedDataSourceTest {
    /** En la JVM, Uri es un stub: alcanza con un mock. */
    private val uri: Uri = mock(Uri::class.java)
    private val data = ByteArray(2_500_000) { (it % 251).toByte() }

    private fun readAll(source: DataSource, spec: DataSpec): ByteArray {
        source.open(spec)
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(16 * 1024)
        while (true) {
            val n = source.read(buf, 0, buf.size)
            if (n == C.RESULT_END_OF_INPUT) break
            out.write(buf, 0, n)
        }
        source.close()
        return out.toByteArray()
    }

    @Test
    fun readsWholeFileInChunks() {
        val server = FakeServer(data)
        val got = readAll(ChunkedDataSource(server), DataSpec(uri))
        assertArrayEquals(data, got)
        assertEquals(listOf(0L, ChunkedDataSource.CHUNK, 2 * ChunkedDataSource.CHUNK), server.opened.map { it.first })
        // El primero va sin largo conocido; después se sabe el total y el último se recorta.
        assertEquals(listOf(ChunkedDataSource.CHUNK, ChunkedDataSource.CHUNK, data.size - 2 * ChunkedDataSource.CHUNK), server.opened.map { it.second })
    }

    @Test
    fun respectsRequestedRange() {
        val server = FakeServer(data)
        val spec = DataSpec.Builder().setUri(uri).setPosition(1_000_000).setLength(1_200_000).build()
        val got = readAll(ChunkedDataSource(server), spec)
        assertArrayEquals(data.copyOfRange(1_000_000, 2_200_000), got)
        assertEquals(1_200_000L - ChunkedDataSource.CHUNK, server.opened.last().second)
    }
}
