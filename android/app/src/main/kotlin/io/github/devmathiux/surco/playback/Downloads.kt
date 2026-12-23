package io.github.devmathiux.surco.playback

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.devmathiux.surco.core
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.core.Stream
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Cómo va la descarga de una playlist. */
data class DownloadCount(val total: Int, val done: Int, val failed: Int, val bytes: Long) {
    val complete get() = total > 0 && done == total
    /** Todavía queda algo por bajar (sin contar lo que falló). */
    val busy get() = done + failed < total
}

/** Por qué las descargas están esperando. */
enum class DownloadWait { Wifi, Network, Space, Blocked }

/** Una canción por bajar. `video`: null si todavía no se sabe cuál es. */
data class DownloadJob(val key: String, val song: Song, val video: String?, val tries: Int = 0)

/** Identifica una canción entre playlists (la misma se baja una sola vez), como `cache_key` del núcleo. */
fun Song.downloadKey(): String = spotifyId ?: "$title\n${artists.joinToString("\n")}\n${durationMs / 1000u}"

/** Cuenta de una playlist: `keys` son sus canciones y `videos` el video de cada una. */
fun countDownloads(
    keys: List<String>,
    videos: Map<String, String>,
    done: Map<String, Long>,
    failed: Set<String>,
): DownloadCount {
    val ready = keys.filter { videos[it] in done }
    return DownloadCount(
        total = keys.size,
        done = ready.size,
        failed = keys.count { it in failed && videos[it] !in done },
        bytes = ready.mapNotNull { videos[it] }.distinct().sumOf { done[it] ?: 0L },
    )
}

/**
 * Playlists descargadas para escuchar sin conexión.
 *
 * El usuario marca playlists enteras. [sync] compara lo marcado con lo que
 * hay en disco: borra lo que ya no hace falta y arma la lista de lo que
 * falta, que baja [DownloadService]. Así una canción que se agrega a la
 * playlist se descarga sola, y una que se saca libera su lugar.
 *
 * Los archivos van en `noBackupFilesDir`: son privados de la app, Android
 * no los borra por falta de espacio (como haría con la caché) y no entran
 * en la copia de seguridad.
 */
object Downloads {
    private const val TAG = "Surco"
    private const val INDEX = "indice.json"
    private val VIDEO_ID = Regex("[A-Za-z0-9_-]{6,20}")
    /** Con menos lugar libre que esto no se baja nada más. */
    private const val MIN_FREE = 200L * 1024 * 1024

    /** Solo pruebas en el emulador (APK debug): audio de mentira, porque YouTube bloquea esas redes. */
    internal var demoStream: Stream? = null

    private lateinit var app: Context
    private lateinit var dir: File
    private val lock = Any()

    /** Playlists marcadas para tener sin conexión. */
    var pinned by mutableStateOf<Set<String>>(emptySet())
        private set
    /** Videos descargados y su tamaño. */
    var done by mutableStateOf<Map<String, Long>>(emptyMap())
        private set
    /** Cómo va cada playlist marcada. */
    var counts by mutableStateOf<Map<String, DownloadCount>>(emptyMap())
        private set
    /** Canciones que se están bajando ahora, de 0 a 1. */
    val active = mutableStateMapOf<String, Float>()
    var waiting by mutableStateOf<DownloadWait?>(null)
        internal set
    var wifiOnly by mutableStateOf(true)
        private set
    /** Video de cada canción de las playlists marcadas, si ya se sabe. */
    var videos by mutableStateOf<Map<String, String>>(emptyMap())
        private set

    /** Canciones de cada playlist marcada. */
    private var members: Map<String, List<String>> = emptyMap()
    private var pending = ArrayDeque<DownloadJob>()
    /** Lo que no se pudo bajar: no se insiste hasta que lo pida el usuario o se reabra la app. */
    private var failed: Set<String> = emptySet()
    private val loudness = HashMap<String, Float>()

    fun init(context: Context) {
        app = context.applicationContext
        dir = app.noBackupFilesDir.resolve("sin-conexion").apply { mkdirs() }
        // Descargas que quedaron a medias.
        dir.listFiles { f -> f.name.endsWith(".part") }?.forEach { it.delete() }
        done = dir.listFiles { f -> f.name.endsWith(AUDIO) }.orEmpty()
            .associate { it.name.removeSuffix(AUDIO) to it.length() }
        runCatching {
            val file = dir.resolve(INDEX)
            if (!file.exists()) return
            val json = JSONObject(file.readText())
            val lists = json.getJSONArray("playlists")
            pinned = (0 until lists.length()).map(lists::getString).toSet()
            wifiOnly = json.optBoolean("wifi", true)
            json.optJSONObject("volumen")?.let { o -> o.keys().forEach { loudness[it] = o.getDouble(it).toFloat() } }
        }.onFailure { Log.w(TAG, "no se pudo leer el índice de descargas", it) }
    }

    private fun save() {
        runCatching {
            val json = JSONObject()
                .put("playlists", JSONArray(pinned.toList()))
                .put("wifi", wifiOnly)
                .put("volumen", JSONObject().apply { loudness.forEach { (k, v) -> put(k, v.toDouble()) } })
            // Escritura atómica: si el sistema mata la app a mitad, queda la anterior.
            val tmp = dir.resolve("$INDEX.tmp")
            tmp.writeText(json.toString())
            if (!tmp.renameTo(dir.resolve(INDEX))) error("no se pudo reemplazar $INDEX")
        }.onFailure { Log.w(TAG, "no se pudo guardar el índice de descargas", it) }
    }

    // ── Para reproducir ──

    private fun file(video: String, ext: String): File? =
        if (VIDEO_ID.matches(video)) dir.resolve(video + ext) else null

    /** El audio descargado de un video, si está. */
    fun audio(video: String): File? = file(video, AUDIO)?.takeIf { it.isFile }

    fun loudness(video: String): Float? = synchronized(lock) { loudness[video] }

    /** La miniatura descargada que corresponde a `uri` (i.ytimg.com/vi/ID/…), si está. */
    fun cover(uri: Uri): File? {
        if (uri.host != "i.ytimg.com") return null
        val video = uri.pathSegments.getOrNull(1) ?: return null
        return file(video, COVER)?.takeIf { it.isFile }
    }

    /** Borra un audio que no se puede leer, para bajarlo de nuevo. `false` si no estaba. */
    fun discard(video: String): Boolean = synchronized(lock) {
        val f = audio(video) ?: return false
        f.delete()
        done = done - video
        recount()
        true
    }

    // ── Marcar playlists (llamar fuera del hilo principal) ──

    /** Marca una playlist y empieza a bajarla. */
    fun pin(id: String) {
        synchronized(lock) {
            pinned = pinned + id
            failed = emptySet()
            save()
        }
        sync()
    }

    /** Deja de tenerla sin conexión y borra lo que no use otra playlist marcada. */
    fun unpin(id: String) {
        synchronized(lock) {
            pinned = pinned - id
            save()
        }
        sync()
    }

    fun unpinAll() {
        synchronized(lock) {
            pinned = emptySet()
            save()
        }
        sync()
    }

    /** Vuelve a intentar lo que falló. */
    fun retry() {
        synchronized(lock) { failed = emptySet() }
        sync()
    }

    fun changeWifiOnly(value: Boolean) {
        synchronized(lock) {
            wifiOnly = value
            save()
        }
    }

    /**
     * Pone al día las descargas con la biblioteca y arranca el servicio si
     * falta algo. Se llama cada vez que cambia la biblioteca.
     */
    fun sync() {
        synchronized(lock) {
            if (pinned.isEmpty() && done.isEmpty() && members.isEmpty()) return
            val details = try {
                val existing = app.core.playlists().map { it.id }.toSet()
                val gone = pinned - existing
                if (gone.isNotEmpty()) {
                    pinned = pinned - gone
                    save()
                }
                pinned.map { app.core.playlist(it) }
            } catch (e: Exception) {
                // Sin saber qué hay en la biblioteca no se borra nada.
                Log.w(TAG, "no se pudo revisar las descargas", e)
                return
            }
            val songs = LinkedHashMap<String, Song>()
            val known = HashMap<String, String>()
            members = details.associate { d ->
                d.id to d.songs.mapIndexed { i, song ->
                    val key = song.downloadKey()
                    songs.putIfAbsent(key, song)
                    d.videos.getOrNull(i)?.let { known[key] = it }
                    key
                }
            }
            videos = known
            clean(known.values.toSet())
            pending = ArrayDeque(
                songs.filter { (key, _) -> known[key] !in done && key !in failed && key !in active }
                    .map { (key, song) -> DownloadJob(key, song, known[key]) },
            )
            recount()
        }
        if (hasPending()) DownloadService.start(app)
    }

    /** Borra los archivos de videos que ya no usa ninguna playlist marcada. */
    private fun clean(wanted: Set<String>) {
        dir.listFiles().orEmpty().forEach { f ->
            val video = when {
                f.name.endsWith(AUDIO) -> f.name.removeSuffix(AUDIO)
                f.name.endsWith(COVER) -> f.name.removeSuffix(COVER)
                else -> return@forEach
            }
            if (video !in wanted) f.delete()
        }
        done = done.filterKeys { it in wanted }
        if (loudness.keys.retainAll(wanted)) save()
    }

    private fun recount() {
        counts = members.mapValues { (_, keys) -> countDownloads(keys, videos, done, failed) }
    }

    // ── Para el servicio ──

    fun hasPending(): Boolean = synchronized(lock) { pending.isNotEmpty() }

    /** La próxima canción por bajar; queda anotada como en curso. */
    internal fun take(): DownloadJob? = synchronized(lock) {
        pending.removeFirstOrNull()?.also { active[it.key] = 0f }
    }

    /** ¿La canción sigue en alguna playlist marcada? */
    internal fun wanted(key: String): Boolean = synchronized(lock) { members.values.any { key in it } }

    internal fun resolved(key: String, video: String) = synchronized(lock) {
        if (videos[key] != video) {
            videos = videos + (key to video)
            recount()
        }
    }

    internal fun part(video: String): File =
        file(video, "$AUDIO.part") ?: throw IllegalArgumentException("video inválido: $video")

    internal fun coverFile(video: String): File? = file(video, COVER)

    /** Terminó de bajar `job`: el archivo pasa a su nombre definitivo. */
    internal fun finished(job: DownloadJob, video: String, part: File, loudnessDb: Float?) = synchronized(lock) {
        active.remove(job.key)
        if (wanted(job.key) && videos[job.key] != video) {
            // Mientras bajaba, el usuario le cambió el video.
            part.delete()
            pending.addLast(job.copy(video = videos[job.key]))
            return@synchronized
        }
        val target = file(video, AUDIO)
        if (!wanted(job.key) || target == null || !part.renameTo(target)) {
            part.delete()
            return@synchronized
        }
        done = done + (video to target.length())
        loudnessDb?.let { loudness[video] = it }
        save()
        recount()
    }

    /** No se pudo ahora: vuelve a la lista (al final) para probar de nuevo. */
    internal fun putBack(job: DownloadJob) = synchronized(lock) {
        active.remove(job.key)
        if (wanted(job.key) && pending.none { it.key == job.key }) pending.addLast(job)
    }

    /** Ya no hace falta, o la frenó el sistema. */
    internal fun dropped(job: DownloadJob) {
        synchronized(lock) { active.remove(job.key) }
    }

    internal fun gaveUp(job: DownloadJob) = synchronized(lock) {
        active.remove(job.key)
        failed = failed + job.key
        recount()
    }

    /** Qué falta para poder bajar, o null si se puede. */
    internal fun obstacle(): DownloadWait? {
        val cm = app.getSystemService(ConnectivityManager::class.java)
        val caps = runCatching { cm.getNetworkCapabilities(cm.activeNetwork) }.getOrNull()
        return when {
            caps == null || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) -> DownloadWait.Network
            wifiOnly && !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) -> DownloadWait.Wifi
            dir.usableSpace < MIN_FREE -> DownloadWait.Space
            else -> null
        }
    }

    private const val AUDIO = ".m4a"
    private const val COVER = ".jpg"
}
