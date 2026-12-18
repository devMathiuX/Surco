package io.github.devmathiux.surco.ui

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionToken
import io.github.devmathiux.surco.Lang
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.playback.PlaybackService
import io.github.devmathiux.surco.playback.Playable
import io.github.devmathiux.surco.playback.SleepTimer
import io.github.devmathiux.surco.playback.historySong
import io.github.devmathiux.surco.playback.videoMediaItem
import io.github.devmathiux.surco.playback.withVideo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.guava.await
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** Lo que muestra el reproductor. */
data class NowPlaying(
    val title: String = "",
    val artist: String = "",
    val artwork: Uri? = null,
    val playing: Boolean = false,
    val loading: Boolean = false,
    val hasNext: Boolean = false,
    val mediaId: String? = null,
    /** La canción que suena (para favoritas y "Agregar a"). */
    val song: Song? = null,
    val shuffle: Boolean = false,
    val repeat: Int = Player.REPEAT_MODE_OFF,
    val index: Int = 0,
    /** Es una canción (de una playlist), no un video suelto: se le puede cambiar el video. */
    val fromSong: Boolean = false,
)

/** Un elemento de la cola tal como se muestra. */
data class QueueEntry(val index: Int, val title: String, val artist: String, val mediaId: String, val artwork: android.net.Uri? = null)

/** Fuentes que no son playlists (se muestran traducidas). */
const val FROM_RADIO = "\u0000radio"
const val FROM_SEARCH = "\u0000search"

/** Conexión de la interfaz con [PlaybackService]. */
class PlayerConnection {
    private var controller: MediaController? = null
    private var ticker: Job? = null

    var now by mutableStateOf(NowPlaying())
        private set
    var queue by mutableStateOf<List<QueueEntry>>(emptyList())
        private set
    var position by mutableLongStateOf(0L)
        private set
    var duration by mutableLongStateOf(0L)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    /** Temporizador para dormir: hora en que se pausa (epoch ms, 0 = no). */
    var sleepAt by mutableLongStateOf(0L)
        private set
    /** Temporizador: pausa al terminar la canción que suena. */
    var sleepEnd by mutableStateOf(false)
        private set

    /** De dónde viene lo que suena ("Búsqueda", el nombre de la playlist…). */
    var source by mutableStateOf<String?>(null)
        private set

    /** ID de la playlist propia de donde sale lo que suena (para sacarla desde el reproductor). */
    var sourceId by mutableStateOf<String?>(null)
        private set

    suspend fun connect(context: Context, scope: CoroutineScope) {
        if (controller != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val c = MediaController.Builder(context, token)
            .setListener(object : MediaController.Listener {
                override fun onExtrasChanged(controller: MediaController, extras: android.os.Bundle) {
                    readSleep(extras)
                }
            })
            .buildAsync()
            .await()
        readSleep(c.sessionExtras)
        c.addListener(object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                refresh(player)
                if (events.contains(Player.EVENT_TIMELINE_CHANGED)) refreshQueue(player)
            }

            override fun onPlayerError(e: PlaybackException) {
                val raw = "${e.errorCodeName} ${Errors.raw(e)}"
                val shown = e.cause?.message ?: e.message.orEmpty()
                error = Errors.friendly(context, raw, shown, Lang.resources(context).getString(R.string.error_play))
            }
        })
        controller = c
        refresh(c)
        refreshQueue(c)
        // La posición no tiene evento: se lee mientras la app está a la vista.
        ticker = scope.launch {
            while (isActive) {
                position = c.currentPosition.coerceAtLeast(0)
                duration = c.duration.takeIf { it > 0 } ?: 0L
                delay(500)
            }
        }
    }

    private fun readSleep(extras: android.os.Bundle) {
        sleepAt = extras.getLong(SleepTimer.AT)
        sleepEnd = extras.getBoolean(SleepTimer.END)
    }

    /** Temporizador: pausar en `minutes` minutos, al terminar la canción (`end`) o apagarlo. */
    fun setSleep(minutes: Int, end: Boolean) {
        val c = controller ?: return
        val args = android.os.Bundle().apply {
            putInt(SleepTimer.MINUTES, minutes)
            putBoolean(SleepTimer.END, end)
        }
        c.sendCustomCommand(SessionCommand(SleepTimer.COMMAND, android.os.Bundle.EMPTY), args)
    }

    /**
     * Cambió el video de la canción `song`: si está en la cola, se reemplaza
     * (la que suena sigue desde el mismo segundo con el video nuevo).
     */
    fun changeVideo(song: Song, video: String) {
        val c = controller ?: return
        for (i in 0 until c.mediaItemCount) {
            val item = c.getMediaItemAt(i)
            val playable = (item.localConfiguration?.uri ?: item.requestMetadata.mediaUri)?.let(Playable::parse)
            if ((playable as? Playable.FromSong)?.song != song) continue
            val current = i == c.currentMediaItemIndex
            val position = c.currentPosition
            c.replaceMediaItem(i, item.withVideo(video))
            if (current) c.seekTo(i, position)
        }
    }

    fun release() {
        ticker?.cancel()
        controller?.release()
        controller = null
    }

    private fun refresh(p: Player) {
        val meta = p.mediaMetadata
        val item = p.currentMediaItem
        val playable = (item?.localConfiguration?.uri ?: item?.requestMetadata?.mediaUri)?.let(Playable::parse)
        now = NowPlaying(
            title = meta.title?.toString().orEmpty(),
            artist = meta.artist?.toString().orEmpty(),
            artwork = meta.artworkUri,
            playing = p.isPlaying,
            loading = p.playbackState == Player.STATE_BUFFERING,
            hasNext = p.hasNextMediaItem(),
            mediaId = item?.mediaId,
            song = playable?.historySong(),
            shuffle = p.shuffleModeEnabled,
            repeat = p.repeatMode,
            index = p.currentMediaItemIndex,
            fromSong = playable is Playable.FromSong,
        )
    }

    private fun refreshQueue(p: Player) {
        queue = (0 until p.mediaItemCount).map { i ->
            val item = p.getMediaItemAt(i)
            QueueEntry(i, item.mediaMetadata.title?.toString().orEmpty(), item.mediaMetadata.artist?.toString().orEmpty(), item.mediaId, item.mediaMetadata.artworkUri)
        }
    }

    /** Reemplaza la cola y empieza a sonar desde `start`. */
    fun play(items: List<MediaItem>, start: Int, shuffle: Boolean = false, from: String? = null, fromId: String? = null) {
        val c = controller ?: return
        error = null
        source = from
        sourceId = fromId
        c.shuffleModeEnabled = shuffle
        c.setMediaItems(items, if (shuffle) (items.indices).random() else start, 0L)
        c.prepare()
        c.play()
    }

    /**
     * Radio: suena `video` y el servicio sigue con canciones parecidas (ver
     * `PlaybackService.extendQueue`).
     */
    fun radio(video: String, title: String, channel: String?, from: String = FROM_RADIO) =
        play(listOf(videoMediaItem(video, title, channel)), 0, from = from)

    /** Agrega al final de la cola, o después de la que suena. */
    fun enqueue(item: MediaItem, next: Boolean) {
        val c = controller ?: return
        if (c.mediaItemCount == 0) return play(listOf(item), 0)
        if (next) c.addMediaItem(c.currentMediaItemIndex + 1, item) else c.addMediaItem(item)
    }

    /** La que suena, otra vez: después de esta o al final de la cola. */
    fun enqueueCurrent(next: Boolean) {
        val c = controller ?: return
        val item = c.currentMediaItem ?: return
        if (next) c.addMediaItem(c.currentMediaItemIndex + 1, item) else c.addMediaItem(item)
    }

    fun toggle() {
        val c = controller ?: return
        if (c.isPlaying) {
            c.pause()
        } else {
            if (c.playbackState == Player.STATE_IDLE) c.prepare()
            c.play()
        }
    }

    fun next() = controller?.seekToNext()
    fun previous() = controller?.seekToPrevious()
    fun seek(ms: Long) {
        controller?.seekTo(ms)
        position = ms
    }

    fun jumpTo(index: Int) {
        val c = controller ?: return
        c.seekTo(index, 0L)
        c.play()
    }

    fun removeAt(index: Int) = controller?.removeMediaItem(index)

    fun move(from: Int, to: Int) = controller?.moveMediaItem(from, to)

    fun toggleShuffle() {
        val c = controller ?: return
        c.shuffleModeEnabled = !c.shuffleModeEnabled
    }

    fun cycleRepeat() {
        val c = controller ?: return
        c.repeatMode = when (c.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    fun dismissError() {
        error = null
    }
}
