package io.github.devmathiux.surco.playback

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import io.github.devmathiux.surco.Lang
import io.github.devmathiux.surco.MainActivity
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core
import io.github.devmathiux.surco.core.ErrorKind
import io.github.devmathiux.surco.core.Stream
import io.github.devmathiux.surco.core.SurcoException
import io.github.devmathiux.surco.core.errorKind
import io.github.devmathiux.surco.core.streamRoutes
import io.github.devmathiux.surco.ui.Errors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Dns
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.coroutineContext

/**
 * Baja lo que falta de las playlists marcadas (ver [Downloads]) aunque la
 * app esté en segundo plano o la pantalla apagada, con una notificación.
 * Se apaga solo cuando no queda nada.
 */
class DownloadService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var work: Job? = null
    private var lastStart = 0
    private lateinit var wake: PowerManager.WakeLock

    private val http = OkHttpClient.Builder()
        .dns(Ipv4First)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .build()
    /** Sin preferir IPv4: con datos móviles la IPv4 puede cambiar y YouTube corta la URL. */
    private val anyHttp = http.newBuilder().dns(Dns.SYSTEM).build()

    /** Rechazos de YouTube seguidos. */
    private val blocked = AtomicInteger()

    @Volatile
    private var blockedUntil = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        wake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "surco:descargas")
            .apply { setReferenceCounted(false) }
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, str(R.string.downloads), NotificationManager.IMPORTANCE_LOW),
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStart = startId
        try {
            ServiceCompat.startForeground(this, NOTIFICATION, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } catch (e: IllegalStateException) {
            // Android no lo permite ahora (desde el 15 hay un tope por día):
            // sigue la próxima vez que se abra la app.
            Log.w(TAG, "no se puede descargar en segundo plano ahora", e)
            stopSelf()
            return START_NOT_STICKY
        }
        if (work == null) work = scope.launch { run() }
        return START_NOT_STICKY
    }

    private suspend fun run() {
        do {
            coroutineScope {
                repeat(PARALLEL) { launch(Dispatchers.IO) { worker() } }
            }
            // Lo que se marcó o cambió mientras tanto.
        } while (Downloads.hasPending())
        // Mismo hilo que onStartCommand: si llega otro pedido después, arranca de nuevo.
        work = null
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf(lastStart)
    }

    private suspend fun worker() {
        while (true) {
            if (!Downloads.hasPending()) return
            awaitReady()
            val job = Downloads.take() ?: return
            wake.acquire(WAKE_MS)
            notifyProgress()
            try {
                fetch(job)
                blocked.set(0)
            } catch (e: CancellationException) {
                Downloads.dropped(job)
                throw e
            } catch (e: DownloadCancelled) {
                // La cortó un cambio en la playlist, o se terminó el Wi-Fi.
                if (Downloads.wanted(job.key)) Downloads.putBack(job) else Downloads.dropped(job)
            } catch (e: Exception) {
                failed(job, e)
            }
            notifyProgress()
        }
    }

    /** Qué hacer con una canción que no se pudo bajar. */
    private suspend fun failed(job: DownloadJob, e: Exception) {
        Log.w(TAG, "no se pudo descargar ${job.song.title}", e)
        if (Downloads.obstacle() != null) {
            // Se cortó internet: no es culpa de la canción.
            Downloads.putBack(job)
            return
        }
        val kind = errorKind(Errors.raw(e))
        val refused = (e as? HttpStatusException)?.code in listOf(403, 429) || kind == ErrorKind.BLOCKED
        if (refused && blocked.incrementAndGet() >= BLOCKED_LIMIT) {
            // YouTube frenó todo, no a esta canción: un descanso.
            blocked.set(0)
            blockedUntil = System.currentTimeMillis() + BLOCKED_PAUSE_MS
        }
        // Si no está en YouTube, probar de nuevo no cambia nada.
        if (job.tries + 1 >= MAX_TRIES || kind == ErrorKind.NOT_FOUND) {
            Downloads.gaveUp(job)
        } else {
            Downloads.putBack(job.copy(tries = job.tries + 1))
            delay(RETRY_MS)
        }
    }

    private suspend fun fetch(job: DownloadJob) {
        val core = applicationContext.core
        val video = job.video ?: core.resolve(job.song).youtubeId
        Downloads.resolved(job.key, video)
        // Otra canción con el mismo video ya lo bajó.
        if (Downloads.audio(video) != null) return Downloads.dropped(job)
        // Por canción y no por video: dos canciones pueden compartirlo.
        val part = Downloads.part(video).let { it.resolveSibling("${it.name.removeSuffix(".part")}.${Integer.toHexString(job.key.hashCode())}.part") }
        val context = coroutineContext
        val cancelled = { !context[Job]!!.isActive || !Downloads.wanted(job.key) || Downloads.obstacle() != null }
        try {
            val progress: (Float) -> Unit = { p -> Downloads.active[job.key] = p }
            val download = AudioDownloader(part)
            // Si reintenta, la URL anterior no sirvió: se pide otra.
            var stream = Downloads.demoStream ?: core.stream(video, job.tries > 0)
            var client = http
            var route = 0u
            while (true) {
                try {
                    download.run(client, stream.url, stream.userAgent, cancelled, progress)
                    break
                } catch (e: HttpStatusException) {
                    // YouTube cortó la URL: otra nueva, por los mismos caminos que el iPhone.
                    if (e.code != 403) throw e
                    var next: Stream? = null
                    while (next == null) {
                        if (route >= streamRoutes()) throw e
                        Log.i(TAG, "403 en $video, pruebo el camino $route")
                        next = try {
                            core.streamByRoute(video, route)
                        } catch (_: SurcoException.Network) {
                            null
                        }
                        route++
                    }
                    stream = next
                    client = if (stream.ipv4) http else anyHttp
                }
            }
            context.ensureActive()
            cover(video)
            Downloads.finished(job, video, part, stream.loudnessDb)
        } finally {
            part.delete()
        }
    }

    /** La miniatura, para verla sin conexión. Si falla, la canción sirve igual. */
    private fun cover(video: String) {
        val file = Downloads.coverFile(video) ?: return
        if (file.exists()) return
        runCatching {
            http.newCall(Request.Builder().url(thumbnail(video).toString()).build()).execute().use { r ->
                if (!r.isSuccessful) throw HttpStatusException(r.code)
                val tmp = file.resolveSibling("${file.name}.part")
                tmp.outputStream().use { out -> r.body!!.byteStream().copyTo(out) }
                tmp.renameTo(file)
            }
        }.onFailure { Log.w(TAG, "sin miniatura para $video", it) }
    }

    /** Espera a que haya Wi-Fi (o internet), lugar y que YouTube afloje. */
    private suspend fun awaitReady() {
        while (Downloads.hasPending()) {
            val why = Downloads.obstacle()
                ?: DownloadWait.Blocked.takeIf { System.currentTimeMillis() < blockedUntil }
            if (Downloads.waiting != why) {
                Downloads.waiting = why
                notifyProgress()
            }
            if (why == null) return
            // Esperando no hace falta tener el teléfono despierto.
            if (Downloads.active.isEmpty()) wake.release()
            delay(WAIT_MS)
        }
    }

    private suspend fun notifyProgress() = withContext(Dispatchers.Main) {
        // Si ya se está apagando, no se vuelve a mostrar.
        if (work != null) getSystemService(NotificationManager::class.java).notify(NOTIFICATION, notification())
    }

    private fun notification(): Notification {
        val counts = Downloads.counts.values
        val total = counts.sumOf { it.total }
        val done = counts.sumOf { it.done + it.failed }
        val open = PendingIntent.getActivity(
            this, 1, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val waiting = when (Downloads.waiting) {
            DownloadWait.Wifi -> str(R.string.download_wait_wifi)
            DownloadWait.Network -> str(R.string.download_wait_network)
            DownloadWait.Space -> str(R.string.download_wait_space)
            DownloadWait.Blocked -> str(R.string.download_wait_blocked)
            null -> null
        }
        return NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(str(R.string.download_progress, done, total))
            .setContentText(waiting)
            .setProgress(total, done, total == 0)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(open)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .build()
    }

    /** Android 15: se terminó el tiempo diario para descargar en segundo plano. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        Log.w(TAG, "Android frenó las descargas; siguen al volver a abrir la app")
        stopSelf()
    }

    override fun onDestroy() {
        work = null
        scope.cancel()
        wake.release()
        Downloads.waiting = null
        super.onDestroy()
    }

    private fun str(id: Int, vararg args: Any) = Lang.resources(applicationContext).getString(id, *args)

    companion object {
        private const val TAG = "Surco"
        private const val CHANNEL = "descargas"
        private const val NOTIFICATION = 7
        /** Canciones a la vez: más hace que YouTube frene. */
        private const val PARALLEL = 2
        private const val MAX_TRIES = 3
        private const val RETRY_MS = 3_000L
        private const val WAIT_MS = 4_000L
        /** Con tantos rechazos seguidos se descansa. */
        private const val BLOCKED_LIMIT = 3
        private const val BLOCKED_PAUSE_MS = 2 * 60_000L
        /** Tope por canción para tener el teléfono despierto. */
        private const val WAKE_MS = 10 * 60_000L

        fun start(context: Context) {
            // Siempre arranca con la app a la vista, así que alcanza `startService`:
            // `startForegroundService` cierra la app si el servicio tarda más de
            // unos segundos (al abrirla en un teléfono lento). En segundo plano
            // Android no lo deja: las descargas siguen al volver a abrirla.
            runCatching { context.startService(Intent(context, DownloadService::class.java)) }
                .onFailure { Log.w(TAG, "no se pudieron arrancar las descargas", it) }
        }
    }
}
