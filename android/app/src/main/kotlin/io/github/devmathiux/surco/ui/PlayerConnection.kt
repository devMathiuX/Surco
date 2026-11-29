package io.github.devmathiux.surco.ui

import android.content.ComponentName
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import io.github.devmathiux.surco.playback.PlaybackService
import kotlinx.coroutines.guava.await

/** Lo que muestra la barra del reproductor. */
data class NowPlaying(
    val title: String = "",
    val artist: String = "",
    val playing: Boolean = false,
    val loading: Boolean = false,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
    val mediaId: String? = null,
)

/** Conexión de la interfaz con [PlaybackService]. */
class PlayerConnection {
    private var controller: MediaController? = null

    var now by mutableStateOf(NowPlaying())
        private set
    var error by mutableStateOf<String?>(null)
        private set

    suspend fun connect(context: Context) {
        if (controller != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val c = MediaController.Builder(context, token).buildAsync().await()
        c.addListener(object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) = refresh(player)
            override fun onPlayerError(e: PlaybackException) {
                error = e.cause?.message ?: e.message
            }
        })
        controller = c
        refresh(c)
    }

    fun release() {
        controller?.release()
        controller = null
    }

    private fun refresh(p: Player) {
        val meta: MediaMetadata = p.mediaMetadata
        now = NowPlaying(
            title = meta.title?.toString().orEmpty(),
            artist = meta.artist?.toString().orEmpty(),
            playing = p.isPlaying,
            loading = p.playbackState == Player.STATE_BUFFERING,
            hasNext = p.hasNextMediaItem(),
            hasPrevious = p.hasPreviousMediaItem() || p.currentPosition > 3_000,
            mediaId = p.currentMediaItem?.mediaId,
        )
    }

    /** Reemplaza la cola y empieza a sonar desde `start`. */
    fun play(items: List<MediaItem>, start: Int) {
        val c = controller ?: return
        error = null
        c.setMediaItems(items, start, 0L)
        c.prepare()
        c.play()
    }

    fun toggle() {
        val c = controller ?: return
        if (c.isPlaying) c.pause() else {
            if (c.playbackState == Player.STATE_IDLE) c.prepare()
            c.play()
        }
    }

    fun next() = controller?.seekToNext()
    fun previous() = controller?.seekToPrevious()
    fun dismissError() {
        error = null
    }
}
