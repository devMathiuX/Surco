package io.github.devmathiux.surco.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core
import io.github.devmathiux.surco.core.Artist
import io.github.devmathiux.surco.core.Home
import io.github.devmathiux.surco.core.PlaylistDetail
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.core.Video
import io.github.devmathiux.surco.playback.Downloads
import androidx.compose.ui.graphics.toArgb
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Qué muestra el buscador. */
enum class SearchFilter { All, Songs, Artists }

/** Pantallas de la app. Las de arriba son las pestañas de abajo. */
sealed interface Screen {
    data object Home : Screen
    data object Search : Screen
    data object Library : Screen
    data class Playlist(val id: String, val from: Screen) : Screen
    data class Player(val from: Screen) : Screen
    data class Queue(val from: Screen) : Screen
    data class Settings(val from: Screen) : Screen
    data class Equalizer(val from: Screen) : Screen
}

class SurcoViewModel(private val app: Application) : AndroidViewModel(app) {
    private val core = app.core

    var screen by mutableStateOf<Screen>(Screen.Home)
        private set
    var palette by mutableStateOf(Palettes.first())
        private set
    var home by mutableStateOf<Home?>(null)
        private set
    var playlists by mutableStateOf<List<PlaylistSummary>>(emptyList())
        private set
    var openPlaylist by mutableStateOf<PlaylistDetail?>(null)
        private set
    /** Solo capturas de CI: el reproductor grande abre con el menú ⋯ abierto. */
    var demoMenu = false
    /** Solo capturas del CI: abrir la playlist ya en "mover canciones a mano". */
    var demoReorder = false
    /** Recomendadas al final de cada playlist (por ID), como en la PC. */
    val recs = androidx.compose.runtime.mutableStateMapOf<String, Recs>()
    var importing by mutableStateOf(false)
        private set
    var notice by mutableStateOf<String?>(null)
        private set
    /** La canción que suena está en favoritas. */
    var currentFavorite by mutableStateOf(false)
        private set

    var query by mutableStateOf("")
        private set
    var suggestions by mutableStateOf<List<String>>(emptyList())
        private set
    var results by mutableStateOf<List<Video>>(emptyList())
        private set
    var artists by mutableStateOf<List<Artist>>(emptyList())
        private set
    var searching by mutableStateOf(false)
        private set
    var filter by mutableStateOf(SearchFilter.All)

    /** Canciones de favoritas (pestaña Favoritos de la biblioteca). */
    var favorites by mutableStateOf<PlaylistDetail?>(null)
        private set

    /** Ecualizador (el mismo ajuste que la PC). */
    var eq by mutableStateOf(io.github.devmathiux.surco.playback.EqSettings())
        private set

    /** Al terminar la cola sigue con canciones parecidas (ajuste de la PC). */
    var autoplay by mutableStateOf(true)
        private set

    /** Volumen parejo entre canciones (ajuste de la PC, apagado de entrada). */
    var normalize by mutableStateOf(false)
        private set

    /** Segundos de transición entre canciones (0 = sin transición). */
    var crossfade by mutableStateOf(0)
        private set
    private var searchJob: Job? = null

    // ── Cuenta ──
    var accountEmail by mutableStateOf<String?>(null)
        private set
    var sharing by mutableStateOf(false)
        private set
    /** Mail al que se mandó el código (paso 2 del login). */
    var codeSentTo by mutableStateOf<String?>(null)
        private set
    var accountBusy by mutableStateOf(false)
        private set
    var syncing by mutableStateOf(false)
        private set
    var lastSyncOk by mutableStateOf(false)
        private set
    private var syncLoop: Job? = null

    /** Versión nueva publicada (número y link a la página del release). */
    var update by mutableStateOf<Pair<String, String>?>(null)
        private set

    init {
        loadTheme()
        reload()
        accountEmail = runCatching { core.accountEmail() }.getOrNull()
        checkUpdate()
        refreshFollowed()
    }

    /**
     * Mira si hay un release más nuevo con APK. Los APK de prueba (debug)
     * no avisan: son otra app.
     */
    private fun checkUpdate() {
        val debuggable = app.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0
        if (debuggable) return
        val current = version()
        viewModelScope.launch {
            val found = withContext(Dispatchers.IO) {
                runCatching {
                    val conn = java.net.URL(RELEASES_API).openConnection() as java.net.HttpURLConnection
                    conn.connectTimeout = 10_000
                    conn.readTimeout = 10_000
                    conn.setRequestProperty("Accept", "application/vnd.github+json")
                    val json = org.json.JSONObject(conn.inputStream.bufferedReader().use { it.readText() })
                    val tag = json.getString("tag_name").removePrefix("v")
                    val assets = json.getJSONArray("assets")
                    val hasApk = (0 until assets.length()).any { assets.getJSONObject(it).getString("name").endsWith(".apk") }
                    if (hasApk && newer(tag, current)) tag to json.getString("html_url") else null
                }.getOrNull()
            }
            update = found
            if (found != null) notice = str(R.string.update_available, found.first)
        }
    }

    private fun newer(a: String, b: String): Boolean {
        val pa = a.split('.').map { it.toIntOrNull() ?: 0 }
        val pb = b.split('.').map { it.toIntOrNull() ?: 0 }
        for (i in 0 until maxOf(pa.size, pb.size)) {
            val x = pa.getOrElse(i) { 0 }
            val y = pb.getOrElse(i) { 0 }
            if (x != y) return x > y
        }
        return false
    }

    /**
     * Mientras la app está a la vista: sincroniza al abrir, sube lo que
     * cambió cada 15 s y trae lo de la nube cada 5 min (como la PC).
     */
    fun startSyncLoop() {
        if (syncLoop?.isActive == true) return
        syncLoop = viewModelScope.launch {
            var sincePull = 0L
            syncNow()
            while (true) {
                delay(SYNC_TICK_MS)
                sincePull += SYNC_TICK_MS
                if (accountEmail == null) continue
                val pending = withContext(Dispatchers.IO) { core.hasPendingChanges() }
                if (pending || sincePull >= PULL_EVERY_MS) {
                    sincePull = 0
                    syncNow()
                }
            }
        }
    }

    fun stopSyncLoop() {
        syncLoop?.cancel()
        syncLoop = null
    }

    fun syncNow() {
        if (accountEmail == null || syncing) return
        syncing = true
        viewModelScope.launch {
            try {
                val r = core.syncNow()
                lastSyncOk = true
                if (r.changed.isNotEmpty()) {
                    if ("settings" in r.changed) loadTheme()
                    reload()
                }
            } catch (e: io.github.devmathiux.surco.core.SurcoException.SignedOut) {
                accountEmail = null
                notice = e.message
            } catch (e: Exception) {
                lastSyncOk = false
                if (screen is Screen.Settings) notice = err(e)
            } finally {
                syncing = false
            }
        }
    }

    fun sendCode(email: String) {
        if (accountBusy) return
        accountBusy = true
        viewModelScope.launch {
            try {
                core.sendCode(email)
                codeSentTo = email.trim()
            } catch (e: Exception) {
                notice = err(e)
            } finally {
                accountBusy = false
            }
        }
    }

    fun verifyCode(code: String) {
        val email = codeSentTo ?: return
        // El código sirve una sola vez: un segundo toque (o "Listo" del
        // teclado más el botón) llegaba tarde y Supabase contestaba 403.
        if (accountBusy) return
        accountBusy = true
        viewModelScope.launch {
            try {
                accountEmail = core.verifyCode(email, code)
                codeSentTo = null
                syncNow()
            } catch (e: Exception) {
                notice = err(e)
            } finally {
                accountBusy = false
            }
        }
    }

    fun changeEmail() {
        codeSentTo = null
    }

    fun signOut() {
        viewModelScope.launch {
            runCatching { core.signOut() }
            accountEmail = null
            lastSyncOk = false
        }
    }

    fun deleteAccount() {
        accountBusy = true
        viewModelScope.launch {
            try {
                core.deleteAccount()
                accountEmail = null
            } catch (e: Exception) {
                notice = err(e)
            } finally {
                accountBusy = false
            }
        }
    }

    /** Aviso corto para un error (ver [Errors]). */
    private fun err(e: Throwable?, context: String? = null) = Errors.message(app, e, context)

    private fun str(id: Int, vararg args: Any) = io.github.devmathiux.surco.Lang.resources(app).getString(id, *args)

    private fun loadTheme() {
        autoplay = runCatching { core.setting("autoplay") }.getOrNull() != "0"
        io.github.devmathiux.surco.playback.Mix.load(core)
        normalize = io.github.devmathiux.surco.playback.Mix.normalize
        crossfade = (io.github.devmathiux.surco.playback.Mix.crossfadeMs / 1000).toInt()
        io.github.devmathiux.surco.playback.EqSettings.parse(runCatching { core.setting("equalizer") }.getOrNull())?.let {
            eq = it
            io.github.devmathiux.surco.playback.Eq.set(it)
        }
        val id = runCatching { core.setting("theme") }.getOrNull()
        val bg = runCatching { core.setting("theme_background") }.getOrNull()
        val accent = runCatching { core.setting("theme_accent") }.getOrNull()
        palette = palette(id, bg, accent)
    }

    fun setTheme(id: String) {
        runCatching { core.setSetting("theme", id) }
        loadTheme()
    }

    /** Color de acento propio: pasa al tema personalizado con el fondo actual. */
    fun setAccent(accent: androidx.compose.ui.graphics.Color) {
        val bg = palette.background
        runCatching {
            core.setSetting("theme_background", hex(bg))
            core.setSetting("theme_accent", hex(accent))
            core.setSetting("theme", "custom")
        }
        loadTheme()
    }

    private fun hex(c: androidx.compose.ui.graphics.Color) =
        "#%06X".format(c.toArgb() and 0xFFFFFF)

    /** Cambia el ecualizador; se oye enseguida. `save` lo guarda (al soltar). */
    fun setEq(value: io.github.devmathiux.surco.playback.EqSettings, save: Boolean = true) {
        eq = value
        io.github.devmathiux.surco.playback.Eq.set(value)
        if (save) runCatching { core.setSetting("equalizer", value.format()) }
    }

    fun toggleAutoplay() {
        autoplay = !autoplay
        runCatching { core.setSetting("autoplay", if (autoplay) "1" else "0") }
    }

    fun toggleNormalize() {
        normalize = !normalize
        io.github.devmathiux.surco.playback.Mix.normalize = normalize
        runCatching { core.setSetting("normalize", if (normalize) "1" else "0") }
    }

    fun changeCrossfade(seconds: Int) {
        crossfade = seconds
        io.github.devmathiux.surco.playback.Mix.crossfadeMs = seconds * 1000L
        runCatching { core.setSetting("crossfade", seconds.toString()) }
    }

    /** Videos posibles para una canción (los busca si no los tenía). */
    suspend fun videoOptions(song: Song): Result<io.github.devmathiux.surco.core.Resolved> = try {
        Result.success(core.videoOptions(song))
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Result.failure(e)
    }

    /** Búsqueda de entrada para elegir el video a mano (título y artistas). */
    fun manualQuery(song: Song): String = runCatching { core.manualQuery(song) }.getOrDefault(song.title)

    /** Buscar a mano el video de una canción (palabras o link de YouTube). */
    suspend fun findVideos(song: Song, query: String): Result<List<io.github.devmathiux.surco.core.Video>> = try {
        Result.success(withContext(Dispatchers.IO) { core.findVideos(song, query) })
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Result.failure(e)
    }

    /** Texto corto para un error (como los avisos). */
    fun errorText(e: Throwable): String = err(e)

    /** El usuario eligió un video (de la lista, de su búsqueda o de un link). */
    fun useVideo(song: Song, video: io.github.devmathiux.surco.core.Video, player: PlayerConnection) {
        viewModelScope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { core.useVideo(song, video) } }
            r.onSuccess {
                player.changeVideo(song, video.id)
                notice = str(R.string.change_video_done)
                (screen as? Screen.Playlist)?.let { loadPlaylist(it.id) }
                syncDownloads()
            }.onFailure { notice = err(it) }
        }
    }

    /** El usuario eligió otro video: queda guardado y, si está en la cola, suena con ese. */
    fun chooseVideo(song: Song, video: String, player: PlayerConnection) {
        viewModelScope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { core.chooseVideo(song, video) } }
            r.onSuccess {
                player.changeVideo(song, video)
                notice = str(R.string.change_video_done)
                (screen as? Screen.Playlist)?.let { loadPlaylist(it.id) }
                syncDownloads()
            }.onFailure { notice = err(it) }
        }
    }

    /** Ordena la playlist (queda guardada así). */
    fun sortPlaylist(id: String, order: io.github.devmathiux.surco.core.SortOrder) {
        viewModelScope.launch {
            val d = withContext(Dispatchers.IO) { runCatching { core.sortPlaylist(id, order) } }
            d.onSuccess { openPlaylist = it }.onFailure { notice = err(it) }
        }
    }

    /** Mueve una canción dentro de la playlist. */
    fun moveInPlaylist(id: String, from: Int, to: Int) {
        val current = openPlaylist
        if (current == null || current.id != id || to !in current.songs.indices) return
        viewModelScope.launch {
            val d = withContext(Dispatchers.IO) { runCatching { core.moveInPlaylist(id, from.toUInt(), to.toUInt()) } }
            d.onSuccess { openPlaylist = it }.onFailure { notice = err(it) }
        }
    }

    /** Relee la biblioteca y el inicio (después de importar, sincronizar…). */
    fun reload() {
        viewModelScope.launch {
            val (lists, h) = withContext(Dispatchers.IO) {
                runCatching { core.playlists() }.getOrDefault(emptyList()) to runCatching { core.home() }.getOrNull()
            }
            playlists = lists
            home = h
            favorites = if (lists.any { it.id == FAV_ID }) {
                withContext(Dispatchers.IO) { runCatching { core.playlist(FAV_ID) }.getOrNull() }
            } else {
                null
            }
            (screen as? Screen.Playlist)?.let { loadPlaylist(it.id) }
            syncDownloads()
        }
    }

    // ── Descargas (ver Downloads) ──

    private fun downloads(block: () -> Unit) {
        viewModelScope.launch(Dispatchers.IO) { block() }
    }

    /** Baja lo nuevo y borra lo que ya no está en las playlists descargadas. */
    private fun syncDownloads() = downloads { Downloads.sync() }

    fun download(id: String) = downloads { Downloads.pin(id) }
    fun removeDownload(id: String) = downloads { Downloads.unpin(id) }
    fun removeAllDownloads() = downloads { Downloads.unpinAll() }
    fun retryDownloads() = downloads { Downloads.retry() }
    fun toggleWifiOnly() = downloads { Downloads.changeWifiOnly(!Downloads.wifiOnly) }

    private fun loadPlaylist(id: String) {
        viewModelScope.launch {
            openPlaylist = withContext(Dispatchers.IO) { runCatching { core.playlist(id) }.getOrNull() }
        }
    }

    fun show(s: Screen) {
        if (s is Screen.Playlist && (openPlaylist?.id != s.id)) {
            openPlaylist = null
            loadPlaylist(s.id)
        }
        if (s is Screen.Playlist && recs[s.id] == null) loadRecs(s.id)
        if (s == Screen.Home) reload()
        screen = s
    }

    /** Vuelve atrás; `false` si ya está en una pestaña principal. */
    fun back(): Boolean {
        val from = when (val s = screen) {
            is Screen.Playlist -> s.from
            is Screen.Player -> s.from
            is Screen.Queue -> s.from
            is Screen.Settings -> s.from
            is Screen.Equalizer -> s.from
            Screen.Search, Screen.Library -> Screen.Home
            Screen.Home -> return false
        }
        show(from)
        return true
    }

    /** Link de una playlist compartida esperando que se elija seguirla o copiarla. */
    var pendingShare by mutableStateOf<String?>(null)

    fun import(link: String) {
        if (link.isBlank() || importing) return
        // Link de Surco: primero se elige seguirla o guardar una copia.
        if (runCatching { core.isSharedLink(link.trim()) }.getOrDefault(false)) {
            pendingShare = link.trim()
            return
        }
        importing = true
        viewModelScope.launch {
            try {
                val r = core.importSpotify(link.trim())
                notice = (listOf(str(R.string.imported, r.playlist.name, r.playlist.trackCount.toInt())) + r.warnings)
                    .joinToString("\n")
                reload()
            } catch (e: Exception) {
                notice = err(e, str(R.string.import_failed))
            } finally {
                importing = false
            }
        }
    }

    /** Sube la playlist y devuelve su link (para el menú de compartir). */
    fun share(id: String, onLink: (String) -> Unit) {
        if (sharing) return
        if (accountEmail == null) {
            notice = str(R.string.share_needs_account)
            return
        }
        sharing = true
        viewModelScope.launch {
            try {
                onLink(core.sharePlaylist(id))
            } catch (e: Exception) {
                notice = err(e, str(R.string.share_failed))
            } finally {
                sharing = false
            }
        }
    }

    private fun io(block: () -> Unit, after: () -> Unit = {}) {
        viewModelScope.launch {
            val err = withContext(Dispatchers.IO) { runCatching(block).exceptionOrNull() }
            if (err != null) notice = err(err)
            after()
        }
    }

    fun delete(id: String) = io({ core.deletePlaylist(id) }) { reload() }

    fun createPlaylist(name: String, first: Song? = null) = io({
        val p = core.createPlaylist(name)
        first?.let { core.addToPlaylist(p.id, it) }
    }) { reload() }

    /** Pide recomendadas para la playlist; con [again], otras distintas. */
    fun loadRecs(id: String, again: Boolean = false) {
        if (recs[id] == Recs.Loading) return
        recs[id] = Recs.Loading
        viewModelScope.launch {
            val r = runCatching { core.playlistRecs(id, again) }
            recs[id] = r.fold({ Recs.Ready(it) }, { Recs.Failed })
        }
    }

    /** Suma una recomendada a la playlist (con ese mismo video). */
    fun addRec(id: String, video: Video) {
        viewModelScope.launch {
            val added = withContext(Dispatchers.IO) { runCatching { core.addVideoToPlaylist(id, video) } }
            added.onFailure { notice = err(it) }
            (recs[id] as? Recs.Ready)?.let { recs[id] = Recs.Ready(it.list.filter { v -> v.id != video.id }) }
            reload()
        }
    }

    fun rename(id: String, name: String) = io({ core.renamePlaylist(id, name) }) { reload() }

    /**
     * Eligió qué hacer con el link compartido: `follow` la sigue (se
     * actualiza sola); si no, queda una copia propia. Después se abre.
     */
    fun openShared(follow: Boolean) {
        val link = pendingShare ?: return
        pendingShare = null
        importing = true
        viewModelScope.launch {
            try {
                val r = core.openShared(link, follow)
                notice = str(R.string.imported, r.playlist.name, r.playlist.trackCount.toInt())
                reload()
                show(Screen.Playlist(r.playlist.id, Screen.Library))
            } catch (e: Exception) {
                notice = err(e, str(R.string.import_failed))
            } finally {
                importing = false
            }
        }
    }

    /** Una playlist que se sigue pasa a ser copia propia (se puede editar). */
    fun keepCopy(id: String) = io({ core.keepCopy(id) }) {
        notice = str(R.string.kept_copy)
        reload()
    }

    /** Al abrir la app: trae lo nuevo de las playlists que se siguen. */
    private fun refreshFollowed() {
        viewModelScope.launch {
            val r = runCatching { core.refreshFollowed() }.getOrNull() ?: return@launch
            if (r.changed) reload()
            if (r.gone.isNotEmpty()) notice = str(R.string.followed_gone, r.gone.joinToString("», «"))
        }
    }

    fun addTo(p: PlaylistSummary, song: Song) {
        viewModelScope.launch {
            val added = withContext(Dispatchers.IO) { runCatching { core.addToPlaylist(p.id, song) } }
            notice = added.fold(
                { if (it) str(R.string.added_to, p.name) else str(R.string.already_in, p.name) },
                { err(it) },
            )
            reload()
        }
    }

    fun removeFrom(id: String, index: Int) {
        viewModelScope.launch {
            val d = withContext(Dispatchers.IO) { runCatching { core.removeFromPlaylist(id, index.toUInt()) } }
            d.onSuccess { openPlaylist = it }.onFailure { notice = err(it) }
            reload()
        }
    }

    /**
     * Saca `song` de la playlist `id` (desde el reproductor, que no sabe la
     * posición). Sigue sonando.
     */
    fun removeSongFrom(id: String, name: String?, song: Song) {
        viewModelScope.launch {
            val d = withContext(Dispatchers.IO) { runCatching { core.removeSongFromPlaylist(id, song) } }
            d.onSuccess {
                if (openPlaylist?.id == id) openPlaylist = it
                notice = str(R.string.removed_from, name ?: it.name)
            }.onFailure { notice = err(it) }
            reload()
        }
    }

    /** IDs de las playlists que ya tienen la canción ("Ya está" en "Agregar a"). */
    fun playlistsWith(song: Song): Set<String> =
        runCatching { core.playlistsWithSong(song).toSet() }.getOrDefault(emptySet())

    fun ownPlaylists(): List<PlaylistSummary> = runCatching { core.ownPlaylists() }.getOrDefault(emptyList())

    fun toggleFavorite(song: Song) {
        viewModelScope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { core.toggleFavorite(song, str(R.string.favorites)) } }
            r.onSuccess { currentFavorite = it }.onFailure { notice = err(it) }
            reload()
        }
    }

    /** Se llama cuando cambia la canción que suena. */
    fun checkFavorite(song: Song?) {
        if (song == null) {
            currentFavorite = false
            return
        }
        viewModelScope.launch {
            currentFavorite = withContext(Dispatchers.IO) { runCatching { core.isFavorite(song) }.getOrDefault(false) }
        }
    }

    fun isFavoritesPlaylist(id: String) = id == FAV_ID

    /** Muestra un aviso (texto ya traducido). */
    fun say(text: String) {
        notice = text
    }

    fun dismissNotice() {
        notice = null
    }

    fun version(): String = runCatching { core.version() }.getOrDefault("")

    /** Busca mientras se escribe, con una pausa para no buscar letra por letra. */
    fun search(text: String) {
        query = text
        searchJob?.cancel()
        if (text.isBlank()) {
            results = emptyList()
            artists = emptyList()
            suggestions = emptyList()
            searching = false
            return
        }
        searchJob = viewModelScope.launch {
            delay(TYPING_PAUSE_MS)
            searching = true
            launch {
                suggestions = orEmpty { core.suggestions(text, app.resources.configuration.locales[0].language) }.take(5)
            }
            val found = launch { artists = orEmpty { core.searchArtists(text, 8u) } }
            try {
                results = core.searchVideos(text, 20u)
                found.join()
            } catch (e: CancellationException) {
                // Se escribió algo más: la búsqueda nueva reemplaza a esta. No es un error.
                throw e
            } catch (e: Exception) {
                notice = err(e)
            } finally {
                if (searchJob == coroutineContext[Job]) searching = false
            }
        }
    }

    /**
     * El resultado, o una lista vacía si falla. A diferencia de `runCatching`,
     * deja pasar la cancelación (si no, una búsqueda vieja borraba la nueva).
     */
    private suspend fun <T> orEmpty(block: suspend () -> List<T>): List<T> = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        emptyList()
    }

    companion object {
        /** ID de favoritas (crates/mobile/src/library.rs, el mismo que la PC). */
        const val FAV_ID = "favoritos"
        private const val TYPING_PAUSE_MS = 450L
        private const val SYNC_TICK_MS = 15_000L
        private const val RELEASES_API = "https://api.github.com/repos/devMathiuX/Surco/releases/latest"
        private const val PULL_EVERY_MS = 5 * 60_000L
    }
}

/** Estado de las recomendadas de una playlist. */
sealed interface Recs {
    data object Loading : Recs
    data object Failed : Recs
    data class Ready(val list: List<Video>) : Recs
}
