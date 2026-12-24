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
    private val file = File.createTempFile("surco", ".part")
    private val server = MockWebServer()
    private val http = OkHttpClient()

    /** Una canción de 4 minutos y pico. */
    private val song = bytes(4_000_000)
    private val ranges: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private val agents: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private var ignoreRange = false

    /** Qué archivo da cada URL. */
    private val files = mutableMapOf("/a" to song)

    private fun bytes(n: Int) = ByteArray(n) { (it % 251).toByte() }

    /** Como YouTube: cada URL contesta un solo pedido y después da 403. */
    @Before
    fun start() {
        val used = mutableSetOf<String>()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val range = request.getHeader("Range").orEmpty()
                ranges += range
                agents += request.getHeader("User-Agent").orEmpty()
                val path = request.path.orEmpty()
                val data = files[path] ?: return MockResponse().setResponseCode(404)
                if (!used.add(path)) return MockResponse().setResponseCode(403)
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

    private fun url(path: String) = server.url(path).toString()

    @Test
    fun downloadsSongInOneRequest() {
        file.writeText("lo que había antes")
        val seen = mutableListOf<Float>()
        assertEquals(song.size.toLong(), AudioDownloader(file).run(http, url("/a"), "Surco", progress = { seen += it }))
        assertArrayEquals(song, file.readBytes())
        assertEquals(1, ranges.size)
        assertEquals(listOf("Surco"), agents)
        assertEquals(1f, seen.last())
        assertEquals(seen.sorted(), seen)
    }

    @Test
    fun longAudioContinuesWithAnotherUrl() {
        val long = bytes(12_000_000)
        files["/a"] = long
        files["/b"] = long
        val download = AudioDownloader(file)
        val e = assertThrows(HttpStatusException::class.java) { download.run(http, url("/a"), null) }
        assertEquals(403, e.code)
        download.run(http, url("/b"), null)
        assertArrayEquals(long, file.readBytes())
        assertEquals("bytes=${AudioDownloader.CHUNK}-${long.size - 1}", ranges.last())
    }

    @Test
    fun startsOverWhenNewUrlIsAnotherFile() {
        files["/a"] = bytes(12_000_000)
        files["/b"] = bytes(11_000_000)
        files["/c"] = song
        val download = AudioDownloader(file)
        assertThrows(HttpStatusException::class.java) { download.run(http, url("/a"), null) }
        // Tiene otro largo: se descarta lo bajado, y /b ya no contesta otro pedido.
        assertThrows(HttpStatusException::class.java) { download.run(http, url("/b"), null) }
        download.run(http, url("/c"), null)
        assertArrayEquals(song, file.readBytes())
    }

    @Test
    fun acceptsServerWithoutRanges() {
        ignoreRange = true
        AudioDownloader(file).run(http, url("/a"), null)
        assertArrayEquals(song, file.readBytes())
    }

    @Test
    fun stopsWhenCancelled() {
        assertThrows(DownloadCancelled::class.java) {
            AudioDownloader(file).run(http, url("/a"), null, cancelled = { file.length() > 500_000 })
        }
        assertTrue(file.length() < song.size)
    }

    @Test
    fun failsWhenServerDies() {
        val url = url("/a")
        server.shutdown()
        assertThrows(IOException::class.java) { AudioDownloader(file).run(http, url, null) }
    }
}
