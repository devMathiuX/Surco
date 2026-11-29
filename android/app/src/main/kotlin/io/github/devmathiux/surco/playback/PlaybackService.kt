package io.github.devmathiux.surco.playback

import android.app.PendingIntent
import android.content.Intent
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.devmathiux.surco.MainActivity
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import okhttp3.Dns
import okhttp3.OkHttpClient
import java.io.IOException
import java.net.Inet4Address
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/**
 * Reproduce en segundo plano con Media3: notificación con controles,
 * pantalla bloqueada, Bluetooth, auriculares y foco de audio vienen
 * resueltos por `MediaSessionService`.
 *
 * El video de cada canción y la URL del audio los pide el núcleo en Rust
 * recién cuando ExoPlayer va a cargarla (ver [resolve]).
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {

    private var session: MediaSession? = null

    /** Video elegido para cada elemento de la cola (para el historial). */
    private val videos = ConcurrentHashMap<String, String>()

    /** Elementos que tienen que pedir una URL nueva (la anterior dio 403). */
    private val refresh = ConcurrentHashMap.newKeySet<String>()

    /** Reintentos por 403 de cada elemento. */
    private val retries = ConcurrentHashMap<String, Int>()

    /** Elementos ya anotados en el historial en esta pasada. */
    private val recorded = ConcurrentHashMap.newKeySet<String>()

    @Volatile
    private var currentId: String? = null

    /** Videos que ya sonaron en esta sesión: la radio no los repite. */
    private val played = ConcurrentHashMap.newKeySet<String>()

    /** Títulos de lo que ya sonó (para no traer otra versión de lo mismo). */
    private val playedTitles = java.util.Collections.synchronizedList(mutableListOf<String>())

    /** Video desde el que se pidieron parecidas por última vez. */
    private var radioSeed: String? = null
    private var radioJob: kotlinx.coroutines.Job? = null
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + kotlinx.coroutines.Dispatchers.Main)

    override fun onCreate() {
        super.onCreate()
        // La URL del audio queda atada a la IP que la pidió, y el núcleo la
        // pide por IPv4: la descarga tiene que salir por IPv4 también.
        val http = OkHttpClient.Builder()
            .dns(Ipv4First)
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .build()
        val dataSource = ResolvingDataSource.Factory(ChunkedDataSource.Factory(OkHttpDataSource.Factory(http))) { spec ->
            val playable = Playable.parse(spec.uri) ?: return@Factory spec
            val key = spec.key ?: spec.uri.toString()
            val stream = resolve(key, playable)
            spec.buildUpon()
                .setUri(stream.url)
                .setHttpRequestHeaders(stream.userAgent?.let { mapOf("User-Agent" to it) } ?: emptyMap())
                .build()
        }

        // El ecualizador guardado (el mismo ajuste que la PC).
        EqSettings.parse(runCatching { core.setting("equalizer") }.getOrNull())?.let(Eq::set)
        val renderers = object : DefaultRenderersFactory(this) {
            override fun buildAudioSink(
                context: android.content.Context,
                enableFloatOutput: Boolean,
                enableAudioTrackPlaybackParams: Boolean,
            ): AudioSink = DefaultAudioSink.Builder(context)
                .setAudioProcessors(arrayOf(EqProcessor()))
                .setEnableFloatOutput(enableFloatOutput)
                .setEnableAudioTrackPlaybackParams(enableAudioTrackPlaybackParams)
                .build()
        }
        val player = ExoPlayer.Builder(this, renderers)
            .setMediaSourceFactory(DefaultMediaSourceFactory(this).setDataSourceFactory(dataSource))
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(C.USAGE_MEDIA)
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .build(),
                /* handleAudioFocus = */ true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        player.addListener(Listener(player))

        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notification) },
        )
        session = MediaSession.Builder(this, player)
            .setSessionActivity(open)
            .setCallback(Callback())
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    /** Si se cierra la app desde recientes estando en pausa, se apaga todo. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        scope.cancel()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    /**
     * Video y URL del audio de un elemento. Corre en el hilo de carga de
     * ExoPlayer, así que puede bloquear.
     */
    private fun resolve(key: String, playable: Playable): io.github.devmathiux.surco.core.Stream {
        val mediaKey = key.substringBefore('|')
        return try {
            runBlocking {
                val video = when (playable) {
                    is Playable.FromVideo -> playable.id
                    is Playable.FromSong -> playable.video ?: core.resolve(playable.song).youtubeId
                }
                if (videos.put(mediaKey, video) == null) showArtwork(mediaKey, video)
                val stream = core.stream(video, refresh.remove(mediaKey))
                recordIfCurrent(mediaKey, playable)
                stream
            }
        } catch (e: Exception) {
            Log.w(TAG, "no se pudo cargar $mediaKey", e)
            throw IOException(e.message ?: "no se pudo cargar la canción", e)
        }
    }

    /**
     * Pone la miniatura del video en la notificación y la pantalla bloqueada
     * cuando recién se supo qué video es. Cambiar solo los metadatos no corta
     * la reproducción.
     */
    private fun showArtwork(mediaKey: String, video: String) {
        val player = session?.player ?: return
        android.os.Handler(player.applicationLooper).post {
            val index = (0 until player.mediaItemCount).firstOrNull { player.getMediaItemAt(it).mediaId == mediaKey }
                ?: return@post
            if (index == player.currentMediaItemIndex) extendQueue()
            val item = player.getMediaItemAt(index)
            if (item.mediaMetadata.artworkUri != null) return@post
            val meta = item.mediaMetadata.buildUpon().setArtworkUri(thumbnail(video)).build()
            player.replaceMediaItem(index, item.buildUpon().setMediaMetadata(meta).build())
        }
    }

    private fun recordIfCurrent(mediaKey: String, playable: Playable) {
        if (mediaKey != currentId || !recorded.add(mediaKey)) return
        val playlist = (playable as? Playable.FromSong)?.playlistId
        runCatching { core.recordPlay(playable.historySong(), playlist, videos[mediaKey]) }
            .onFailure { Log.w(TAG, "no se pudo anotar en el historial", it) }
    }

    /** Video de un elemento de la cola, si ya se sabe. */
    private fun videoOf(item: MediaItem): String? {
        val playable = (item.localConfiguration?.uri ?: item.requestMetadata.mediaUri)?.let(Playable::parse)
        return (playable as? Playable.FromVideo)?.id ?: videos[item.mediaId] ?: (playable as? Playable.FromSong)?.video
    }

    /**
     * Cola sin fin: cuando quedan pocas por delante, agrega canciones
     * parecidas a la que suena (el Mix de YouTube), sin repetir lo que ya
     * está en la cola o ya sonó. Se apaga con el ajuste "autoplay" (el
     * mismo de la PC) o con repetir prendido.
     */
    private fun extendQueue() {
        val player = session?.player ?: return
        if (player.repeatMode != Player.REPEAT_MODE_OFF || player.mediaItemCount == 0) return
        val ahead = player.mediaItemCount - 1 - player.currentMediaItemIndex
        if (ahead > RADIO_AHEAD || radioJob?.isActive == true) return
        val current = player.currentMediaItem ?: return
        val seed = videoOf(current) ?: return
        if (seed == radioSeed) return
        val autoplay = runCatching { core.setting("autoplay") }.getOrNull() != "0"
        if (!autoplay) return
        radioSeed = seed
        val items = (0 until player.mediaItemCount).map { player.getMediaItemAt(it) }
        val ids = (items.mapNotNull(::videoOf) + played).distinct()
        val titles = (items.mapNotNull { it.mediaMetadata.title?.toString() } + playedTitles.toList()).distinct()
        radioJob = scope.launch {
            val found = withContext(kotlinx.coroutines.Dispatchers.IO) {
                runCatching { core.similar(seed, ids, titles, RADIO_BATCH.toUInt()) }
                    .onFailure { Log.w(TAG, "no se pudieron traer parecidas a $seed", it) }
                    .getOrDefault(emptyList())
            }
            val p = session?.player ?: return@launch
            // Si mientras tanto cambió la cola (otra playlist), no se agrega.
            if (p.currentMediaItem?.let(::videoOf) != seed && p.currentMediaItem?.mediaId != current.mediaId) return@launch
            val queued = (0 until p.mediaItemCount).mapNotNull { videoOf(p.getMediaItemAt(it)) }.toSet()
            p.addMediaItems(found.filter { it.id !in queued }.map { videoMediaItem(it.id, it.title, it.channel) })
        }
    }

    private inner class Listener(private val player: ExoPlayer) : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            currentId = mediaItem?.mediaId
            if (mediaItem == null) return
            val id = mediaItem.mediaId
            // Cola nueva (otra playlist, otra búsqueda): la radio arranca de cero.
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED) radioSeed = null
            // Cada vez que empieza a sonar (también al repetir) cuenta en el historial.
            recorded.remove(id)
            retries.remove(id)
            val playable = mediaItem.localConfiguration?.uri?.let(Playable::parse)
            // Si ya se había cargado de antemano, se anota ahora.
            if (playable != null && videos.containsKey(id)) recordIfCurrent(id, playable)
            videoOf(mediaItem)?.let(played::add)
            mediaItem.mediaMetadata.title?.let { playedTitles.add(it.toString()) }
            extendQueue()
        }

        override fun onRepeatModeChanged(repeatMode: Int) {
            if (repeatMode == Player.REPEAT_MODE_OFF) {
                radioSeed = null
                extendQueue()
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            val id = player.currentMediaItem?.mediaId ?: return
            val http = generateSequence(error.cause) { it.cause }
                .filterIsInstance<HttpDataSource.InvalidResponseCodeException>()
                .firstOrNull()
            val tries = retries.merge(id, 1, Int::plus) ?: 1
            if (http?.responseCode == 403 && tries <= MAX_RETRIES) {
                // La URL venció o YouTube la rechazó: se pide otra y se sigue
                // desde donde estaba.
                Log.i(TAG, "403 en $id, pido una URL nueva")
                refresh.add(id)
                player.prepare()
                player.play()
                return
            }
            Log.w(TAG, "falló $id, paso a la siguiente", error)
            if (player.hasNextMediaItem()) {
                player.seekToNextMediaItem()
                player.prepare()
                player.play()
            }
        }
    }

    /** Arma los `MediaItem` que manda la interfaz (o Android Auto, Bluetooth…). */
    private inner class Callback : MediaSession.Callback {
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> = Futures.immediateFuture(
            mediaItems.map { item ->
                val uri = item.requestMetadata.mediaUri ?: item.localConfiguration?.uri
                item.buildUpon().setUri(uri).setCustomCacheKey(item.mediaId).build()
            }.toMutableList(),
        )
    }

    /** Direcciones IPv4 primero; si el host no tiene, las que haya. */
    private object Ipv4First : Dns {
        override fun lookup(hostname: String): List<java.net.InetAddress> {
            val all = Dns.SYSTEM.lookup(hostname)
            return all.filterIsInstance<Inet4Address>().ifEmpty { all }
        }
    }

    companion object {
        private const val TAG = "Surco"
        private const val MAX_RETRIES = 2
        /** Con estas o menos por delante se piden parecidas. */
        private const val RADIO_AHEAD = 1
        /** Parecidas que se agregan cada vez. */
        private const val RADIO_BATCH = 15
    }
}
