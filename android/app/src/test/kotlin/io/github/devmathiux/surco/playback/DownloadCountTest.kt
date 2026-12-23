package io.github.devmathiux.surco.playback

import io.github.devmathiux.surco.core.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadCountTest {
    private val videos = mapOf("a" to "va", "b" to "vb", "c" to "vb")

    @Test
    fun countsSharedVideoOnceInSize() {
        val c = countDownloads(listOf("a", "b", "c"), videos, mapOf("va" to 10L, "vb" to 5L), emptySet())
        assertEquals(DownloadCount(3, 3, 0, 15), c)
        assertTrue(c.complete)
        assertFalse(c.busy)
    }

    @Test
    fun unresolvedSongIsPendingUntilItFails() {
        val songs = listOf("a", "sin video")
        val done = mapOf("va" to 10L)
        assertTrue(countDownloads(songs, videos, done, emptySet()).busy)
        val c = countDownloads(songs, videos, done, setOf("sin video"))
        assertFalse(c.busy)
        assertFalse(c.complete)
        assertEquals(1, c.failed)
    }

    @Test
    fun downloadedSongIsNotFailed() {
        assertEquals(0, countDownloads(listOf("a"), videos, mapOf("va" to 10L), setOf("a")).failed)
    }

    @Test
    fun keyDependsOnSpotifyIdOrTitleAndArtists() {
        val song = Song("Tema", listOf("Uno", "Dos"), null, 1u, null, null)
        assertEquals(song.downloadKey(), song.copy(album = "Otro").downloadKey())
        assertTrue(song.downloadKey() != song.copy(artists = listOf("Uno")).downloadKey())
        assertEquals("id", song.copy(spotifyId = "id").downloadKey())
    }
}
