package io.github.devmathiux.surco.playback

import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.File
import java.io.IOException
import java.util.Collections

class AudioDownloaderTest {
    private val data = ByteArray(2_500_000) { (it % 251).toByte() }
    private val ranges: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private val agents: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private val file = File.createTempFile("surco", ".part")
    private lateinit var server: MockWebServer

    /** 403 a partir de este pedido (0 = nunca). */
    private var refuseFrom = 0
    private var ignoreRange = false

    @Before
    fun start() {
        server = MockWebServer()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val range = request.getHeader("Range").orEmpty()
                ranges += range
                agents += request.getHeader("User-Agent").orEmpty()
                if (refuseFrom > 0 && ranges.size >= refuseFrom) return MockResponse().setResponseCode(403)
                if (ignoreRange) return MockResponse().setBody(Buffer().write(data))
                val (from, to) = range.removePrefix("bytes=").split('-').map { it.toInt() }
                val last = minOf(to, data.size - 1)
                return MockResponse().setResponseCode(206)
                    .setHeader("Content-Range", "bytes $from-$last/${data.size}")
                    .setBody(Buffer().write(data, from, last - from + 1))
            }
        }
        server.start()
    }

    @After
    fun stop() {
        server.shutdown()
        file.delete()
    }

    private val url get() = server.url("/audio").toString()
    private val downloader = AudioDownloader(OkHttpClient())

    @Test
    fun downloadsWholeFileInChunks() {
        file.writeText("lo que había antes")
        val seen = mutableListOf<Float>()
        assertEquals(data.size.toLong(), downloader.download(url, "Surco", file, progress = { seen += it }))
        assertArrayEquals(data, file.readBytes())
        assertEquals(listOf("bytes=0-1048575", "bytes=1048576-2097151", "bytes=2097152-2499999"), ranges)
        assertEquals(setOf("Surco"), agents.toSet())
        assertEquals(1f, seen.last())
        assertEquals(seen.sorted(), seen)
    }

    @Test
    fun acceptsServerWithoutRanges() {
        ignoreRange = true
        downloader.download(url, null, file)
        assertArrayEquals(data, file.readBytes())
    }

    @Test
    fun reportsRefusalInTheMiddle() {
        refuseFrom = 2
        val e = assertThrows(HttpStatusException::class.java) { downloader.download(url, null, file) }
        assertEquals(403, e.code)
    }

    @Test
    fun stopsWhenCancelled() {
        assertThrows(DownloadCancelled::class.java) {
            downloader.download(url, null, file, cancelled = { ranges.size >= 2 })
        }
        assertTrue(file.length() < data.size)
    }

    @Test
    fun failsWhenServerDies() {
        val url = url
        server.shutdown()
        assertThrows(IOException::class.java) { downloader.download(url, null, file) }
    }
}
