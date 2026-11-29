package io.github.devmathiux.surco.core

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/**
 * Prueba los enlaces de UniFFI contra la compilación del host del núcleo
 * (target/debug/libsurco_mobile.so): que Kotlin y Rust se entienden.
 */
class CoreBindingTest {
    private val lib = File(System.getProperty("user.dir"), "../../target/debug").canonicalFile

    private fun core(): Core {
        assumeTrue("falta compilar crates/mobile para el host", lib.resolve("libsurco_mobile.so").exists())
        System.setProperty("jna.library.path", lib.path)
        return Core(Files.createTempDirectory("surco").toString())
    }

    @Test
    fun libraryAndSettings() {
        val core = core()
        assertTrue(core.playlists().isEmpty())
        core.setSetting("theme", "glass")
        assertEquals("glass", core.setting("theme"))
        val song = Song("Canción", listOf("Artista"), null, 180_000u, null, "abc")
        core.recordPlay(song, null, "dQw4w9WgXcQ")
        try {
            core.playlist("nada")
            throw AssertionError("tenía que fallar")
        } catch (e: SurcoException.Invalid) {
            assertTrue(e.message.orEmpty().contains("nada"))
        }
    }

    @Test
    fun badSpotifyLinkIsInvalid() = runBlocking {
        val core = core()
        try {
            core.importSpotify("esto no es un link")
            throw AssertionError("tenía que fallar")
        } catch (e: SurcoException.Invalid) {
            // bien
        }
    }

    /** Con la red: `SURCO_LIVE=1 ./gradlew testDebugUnitTest`. */
    @Test
    fun liveImportResolveAndStream() = runBlocking {
        assumeTrue(System.getenv("SURCO_LIVE") == "1")
        val core = core()
        val imported = core.importSpotify("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M")
        println("importada: ${imported.playlist.name} (${imported.playlist.trackCount})")
        val song = core.playlist(imported.playlist.id).songs.first()
        val r = core.resolve(song)
        println("${song.title} -> ${r.youtubeId} (${r.score})")
        val stream = core.stream(r.youtubeId, false)
        assertTrue(stream.url.startsWith("https://"))
        assertEquals(1, core.playlists().size)
    }
}
