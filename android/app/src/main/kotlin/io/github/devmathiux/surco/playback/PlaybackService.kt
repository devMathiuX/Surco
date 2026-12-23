package io.github.devmathiux.surco.playback

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.ShuffleOrder
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.devmathiux.surco.MainActivity
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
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

    /** Cuánto más fuerte que la referencia suena cada elemento (dB), para el volumen parejo. */
    private val loudness = ConcurrentHashMap<String, Float>()

    /** Temporizador: hora (epoch ms) en que se pausa, o 0. */
    @Volatile
    private var sleepAt = 0L

    /** Temporizador: pausar al terminar la canción que suena. */
    @Volatile
    private var sleepEnd = false

    /**
     * Transición entre canciones: dos reproductores que se turnan. Mientras
     * uno termina su canción bajando el volumen, el otro (el de reserva) ya
     * arrancó la siguiente subiéndolo, y pasa a ser el de la sesión.
     */
    private lateinit var standby: ExoPlayer

    /** El que está terminando su canción durante la transición. */
    private var outgoing: ExoPlayer? = null
    private var fadeFrom = 0L
    private var fadeLen = 0L

    /** Para qué cola quedó preparado el de reserva (ver [standbyKey]). */
    private var standbyFor: String? = null

    private val audioAttributes = AudioAttributes.Builder()
        .setUsage(C.USAGE_MEDIA)
        .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
        .build()

    private lateinit var newPlayer: (Boolean) -> ExoPlayer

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
        // `file:` (lo descargado) sale del disco y el resto de la red.
        val source = DefaultDataSource.Factory(this, ChunkedDataSource.Factory(OkHttpDataSource.Factory(http)))
        val dataSource = ResolvingDataSource.Factory(source) { spec ->
            val playable = Playable.parse(spec.uri) ?: return@Factory spec
            val key = spec.key ?: spec.uri.toString()
            val audio = resolve(key, playable)
            spec.buildUpon()
                .setUri(audio.uri)
                .setHttpRequestHeaders(audio.userAgent?.let { mapOf("User-Agent" to it) } ?: emptyMap())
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
        // Solo el de la sesión maneja el foco de audio (si no, al arrancar
        // el de reserva el otro lo perdería y se pausaría).
        newPlayer = { focus ->
            ExoPlayer.Builder(this, renderers)
                .setMediaSourceFactory(DefaultMediaSourceFactory(this).setDataSourceFactory(dataSource))
                .setAudioAttributes(audioAttributes, focus)
                .setHandleAudioBecomingNoisy(true)
                .setWakeMode(C.WAKE_MODE_NETWORK)
                .build()
                .also { it.addListener(Listener(it)) }
        }
        val player = newPlayer(true)
        standby = newPlayer(false)
        Mix.load(core)
        // Lo que sonaba la última vez, en pausa donde quedó.
        QueueState.load(filesDir)?.let { saved ->
            player.setMediaItems(saved.items, saved.index, saved.positionMs)
            player.shuffleModeEnabled = saved.shuffle
            player.repeatMode = saved.repeat
        }

        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notification) },
        )
        // Las portadas de lo descargado también se ven sin conexión.
        val covers = ResolvingDataSource.Factory(DefaultDataSource.Factory(this)) { spec ->
            Downloads.cover(spec.uri)?.let { spec.withUri(Uri.fromFile(it)) } ?: spec
        }
        session = MediaSession.Builder(this, player)
            .setSessionActivity(open)
            .setCallback(Callback())
            .setBitmapLoader(CacheBitmapLoader(DataSourceBitmapLoader(DataSourceBitmapLoader.DEFAULT_EXECUTOR_SERVICE.get(), covers)))
            .build()
        scope.launch { volumeLoop() }
    }

    /**
     * Cada 100 ms mientras suena: volumen parejo, transición entre canciones
     * y temporizador (que baja el volumen los últimos segundos). Cada 10 s
     * guarda la cola para retomarla.
     */
    private suspend fun volumeLoop() {
        var sinceSave = 0L
        while (kotlinx.coroutines.currentCoroutineContext().isActive) {
            val player = session?.player as? ExoPlayer
            if (player == null || (!player.isPlaying && outgoing == null)) {
                delay(500)
                continue
            }
            val step = if (Mix.crossfadeMs > 0) 50L else 100L
            delay(step)
            sinceSave += step
            if (sinceSave >= SAVE_EVERY_MS) {
                sinceSave = 0
                saveQueue()
            }
            val now = System.currentTimeMillis()
            var sleepFade = 1f
            if (sleepAt > 0) {
                val left = sleepAt - now
                if (left <= 0) {
                    player.pause()
                    finishFade()
                    setSleep(0, false)
                    continue
                }
                if (left < SLEEP_FADE_MS) sleepFade = left.toFloat() / SLEEP_FADE_MS
            }
            crossfadeStep(player)
            var fadeIn = 1f
            outgoing?.let { out ->
                // Si se pausó durante la transición, la que terminaba se corta.
                if (!player.playWhenReady) {
                    finishFade()
                    return@let
                }
                val x = ((SystemClock.elapsedRealtime() - fadeFrom).toFloat() / fadeLen).coerceIn(0f, 1f)
                fadeIn = Mix.curve(x)
                out.volume = (gain(out) * Mix.curve(1f - x) * sleepFade).coerceIn(0f, 1f)
                if (x >= 1f || out.playbackState == Player.STATE_ENDED) finishFade()
            }
            val target = (gain(player) * fadeIn * sleepFade).coerceIn(0f, 1f)
            if (kotlin.math.abs(player.volume - target) > 0.004f) player.volume = target
        }
    }

    /** Volumen parejo de lo que suena en un reproductor. */
    private fun gain(player: Player): Float =
        if (Mix.normalize) {
            io.github.devmathiux.surco.core.normalizeGain(player.currentMediaItem?.mediaId?.let(loudness::get))
        } else {
            1f
        }

    /** Si se puede hacer la transición hacia la siguiente. */
    private fun canCrossfade(player: ExoPlayer, fade: Long): Boolean =
        fade > 0 && player.isPlaying && !sleepEnd &&
            player.repeatMode != Player.REPEAT_MODE_ONE &&
            player.nextMediaItemIndex != C.INDEX_UNSET &&
            player.duration != C.TIME_UNSET && player.duration > fade * 3

    /** La cola tal como está: si cambia, hay que volver a preparar el de reserva. */
    private fun standbyKey(player: ExoPlayer): String {
        val next = player.nextMediaItemIndex
        return listOf(
            player.currentMediaItem?.mediaId, next, player.mediaItemCount,
            player.getMediaItemAt(next).mediaId, player.shuffleModeEnabled, player.repeatMode,
        ).joinToString("|")
    }

    /**
     * Prepara la siguiente en el de reserva unos segundos antes y, cuando
     * quedan los segundos de la transición, la arranca.
     */
    private fun crossfadeStep(player: ExoPlayer) {
        if (outgoing != null) return
        val fade = Mix.crossfadeMs
        if (!canCrossfade(player, fade)) {
            if (standbyFor != null && !player.isPlaying) dropStandby()
            return
        }
        val left = player.duration - player.currentPosition
        val key = standbyKey(player)
        if (standbyFor != null && standbyFor != key) dropStandby()
        if (left <= fade + PREPARE_AHEAD_MS && standbyFor == null) prepareStandby(player, key)
        if (left <= fade && left > MIN_FADE_MS && standbyFor == key &&
            standby.playbackState == Player.STATE_READY
        ) {
            startFade(player, left.coerceAtMost(fade))
        }
    }

    /** Copia la cola en el de reserva, parada en la siguiente y en silencio. */
    private fun prepareStandby(player: ExoPlayer, key: String) {
        val items = (0 until player.mediaItemCount).map(player::getMediaItemAt)
        standby.playWhenReady = false
        standby.volume = 0f
        standby.setMediaItems(items, player.nextMediaItemIndex, 0)
        standby.repeatMode = player.repeatMode
        if (player.shuffleModeEnabled) {
            // El mismo orden aleatorio, así sigue igual después del cambio.
            val order = shuffleOrder(player)
            if (order.size == items.size) {
                standby.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(order.toIntArray(), System.nanoTime()))
            }
        }
        standby.shuffleModeEnabled = player.shuffleModeEnabled
        standby.prepare()
        standbyFor = key
    }

    private fun shuffleOrder(player: Player): List<Int> {
        val timeline = player.currentTimeline
        val out = mutableListOf<Int>()
        var i = timeline.getFirstWindowIndex(true)
        while (i != C.INDEX_UNSET && out.size <= timeline.windowCount) {
            out.add(i)
            i = timeline.getNextWindowIndex(i, Player.REPEAT_MODE_OFF, true)
        }
        return out
    }

    private fun dropStandby() {
        standbyFor = null
        standby.stop()
        standby.clearMediaItems()
    }

    /**
     * Arranca la transición: el de reserva empieza la siguiente y pasa a ser
     * el de la sesión (notificación, controles, cola). El otro termina su
     * canción bajando el volumen y queda de reserva.
     */
    private fun startFade(player: ExoPlayer, length: Long) {
        val incoming = standby
        standbyFor = null
        outgoing = player
        standby = player
        fadeFrom = SystemClock.elapsedRealtime()
        fadeLen = length.coerceAtLeast(1)
        player.setAudioAttributes(audioAttributes, false)
        incoming.setAudioAttributes(audioAttributes, true)
        incoming.volume = 0f
        incoming.play()
        session?.player = incoming
        // La que termina se queda solo con su canción: no pasa a otra.
        val index = player.currentMediaItemIndex
        if (index + 1 < player.mediaItemCount) player.removeMediaItems(index + 1, player.mediaItemCount)
        if (index > 0) player.removeMediaItems(0, index)
        player.repeatMode = Player.REPEAT_MODE_OFF
        transitioned(incoming.currentMediaItem, Player.MEDIA_ITEM_TRANSITION_REASON_AUTO)
    }

    /** Terminó la transición (o se cortó): el que bajaba queda parado. */
    private fun finishFade() {
        val out = outgoing ?: return
        outgoing = null
        out.stop()
        out.clearMediaItems()
        out.volume = 0f
    }

    /** Guarda la cola para seguir donde quedó al volver a abrir. */
    private fun saveQueue() {
        val player = session?.player ?: return
        runCatching {
            val state = QueueState.capture(player)
            if (state == null) QueueState.clear(filesDir) else state.save(filesDir)
        }.onFailure { Log.w(TAG, "no se pudo guardar la cola", it) }
    }

    /**
     * Temporizador para dormir: pausar en `minutes` minutos, al terminar la
     * canción (`end`) o apagarlo (0 y false). Lo que queda se publica en los
     * extras de la sesión para la interfaz.
     */
    private fun setSleep(minutes: Int, end: Boolean) {
        sleepAt = if (minutes > 0) System.currentTimeMillis() + minutes * 60_000L else 0L
        sleepEnd = end && minutes <= 0
        session?.player?.let { p ->
            (p as? ExoPlayer)?.pauseAtEndOfMediaItems = sleepEnd
            if (sleepAt == 0L && !sleepEnd) p.volume = 1f
        }
        session?.setSessionExtras(
            android.os.Bundle().apply {
                putLong(SleepTimer.AT, sleepAt)
                putBoolean(SleepTimer.END, sleepEnd)
            },
        )
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    /** Si se cierra la app desde recientes estando en pausa, se apaga todo. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        saveQueue()
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        saveQueue()
        scope.cancel()
        session?.run {
            setOf(player, standby, outgoing).filterNotNull().forEach { it.release() }
            release()
        }
        session = null
        super.onDestroy()
    }

    /**
     * De dónde sale el audio de un elemento: el archivo si está descargado, o
     * la URL de YouTube. Corre en el hilo de carga de
     * ExoPlayer, así que puede bloquear.
     */
    private fun resolve(key: String, playable: Playable): AudioSource {
        val mediaKey = key.substringBefore('|')
        return try {
            runBlocking {
                val video = when (playable) {
                    is Playable.FromVideo -> playable.id
                    is Playable.FromSong -> playable.video ?: core.resolve(playable.song).youtubeId
                }
                if (videos.put(mediaKey, video) == null) showArtwork(mediaKey, video)
                Downloads.audio(video)?.let { file ->
                    Downloads.loudness(video)?.let { loudness[mediaKey] = it }
                    recordIfCurrent(mediaKey, playable)
                    return@runBlocking AudioSource(Uri.fromFile(file), null)
                }
                val stream = core.stream(video, refresh.remove(mediaKey))
                stream.loudnessDb?.let { loudness[mediaKey] = it }
                recordIfCurrent(mediaKey, playable)
                AudioSource(Uri.parse(stream.url), stream.userAgent)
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

    /** Empezó a sonar otro elemento en el reproductor de la sesión. */
    private fun transitioned(mediaItem: MediaItem?, reason: Int) {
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
        saveQueue()
    }

    private inner class Listener(private val player: ExoPlayer) : Player.Listener {
        /** Es el de la sesión (no el de reserva ni el que está terminando). */
        private val active get() = player === session?.player

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            if (active) transitioned(mediaItem, reason)
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (active && !isPlaying) saveQueue()
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            // Temporizador "al terminar esta canción": ya pausó, se apaga.
            if (active && reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM && sleepEnd) {
                setSleep(0, false)
            }
        }

        override fun onRepeatModeChanged(repeatMode: Int) {
            if (active && repeatMode == Player.REPEAT_MODE_OFF) {
                radioSeed = null
                extendQueue()
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            if (!active) {
                // Falló la de reserva (no hay transición) o la que terminaba.
                Log.w(TAG, "falló el reproductor de la transición", error)
                if (player === outgoing) finishFade() else if (player === standby) dropStandby()
                return
            }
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
            val broken = error.errorCode in PARSING_ERRORS && tries <= MAX_RETRIES
            if (broken && videos[id]?.let(Downloads::discard) == true) {
                // El archivo descargado no se puede leer: se borra y se usa la red.
                Log.w(TAG, "descarga ilegible de $id, la borro", error)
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
        override fun onConnect(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
        ): MediaSession.ConnectionResult {
            val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon()
                .add(SessionCommand(SleepTimer.COMMAND, android.os.Bundle.EMPTY))
                .build()
            return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                .setAvailableSessionCommands(commands)
                .build()
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: android.os.Bundle,
        ): ListenableFuture<SessionResult> {
            if (customCommand.customAction == SleepTimer.COMMAND) {
                setSleep(args.getInt(SleepTimer.MINUTES), args.getBoolean(SleepTimer.END))
                return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
            }
            return super.onCustomCommand(session, controller, customCommand, args)
        }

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

    private class AudioSource(val uri: Uri, val userAgent: String?)

    companion object {
        private const val TAG = "Surco"
        private const val MAX_RETRIES = 2
        private val PARSING_ERRORS =
            PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED..PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED
        /** Con estas o menos por delante se piden parecidas. */
        private const val RADIO_AHEAD = 1
        /** Parecidas que se agregan cada vez. */
        private const val RADIO_BATCH = 15
        /** Cada cuánto se guarda la cola mientras suena. */
        private const val SAVE_EVERY_MS = 10_000L
        /** El de reserva empieza a cargar la siguiente estos ms antes de la transición. */
        private const val PREPARE_AHEAD_MS = 15_000L
        /** Con menos de esto por delante ya no se hace la transición. */
        private const val MIN_FADE_MS = 1_000L
        /** El temporizador baja el volumen en estos últimos ms. */
        private const val SLEEP_FADE_MS = 10_000L
    }
}

/** Direcciones IPv4 primero; si el host no tiene, las que haya. */
internal object Ipv4First : Dns {
    override fun lookup(hostname: String): List<java.net.InetAddress> {
        val all = Dns.SYSTEM.lookup(hostname)
        return all.filterIsInstance<Inet4Address>().ifEmpty { all }
    }
}

/** Temporizador para dormir: comando de la sesión y sus datos. */
object SleepTimer {
    const val COMMAND = "io.github.devmathiux.surco.SLEEP"
    const val MINUTES = "minutes"
    const val END = "end"
    /** Extras de la sesión: hora en que se pausa (epoch ms, 0 = no). */
    const val AT = "sleepAt"
}
