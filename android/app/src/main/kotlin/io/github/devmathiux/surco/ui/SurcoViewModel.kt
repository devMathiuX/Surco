package io.github.devmathiux.surco.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core
import io.github.devmathiux.surco.core.Home
import io.github.devmathiux.surco.core.PlaylistDetail
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.core.Video
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Pantallas de la app. Las de arriba son las pestañas de abajo. */
sealed interface Screen {
    data object Home : Screen
    data object Search : Screen
    data object Library : Screen
    data class Playlist(val id: String, val from: Screen) : Screen
    data class Player(val from: Screen) : Screen
    data class Queue(val from: Screen) : Screen
    data class Settings(val from: Screen) : Screen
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
    var searching by mutableStateOf(false)
        private set
    private var searchJob: Job? = null

    init {
        loadTheme()
        reload()
    }

    private fun str(id: Int, vararg args: Any) = app.getString(id, *args)

    private fun loadTheme() {
        val id = runCatching { core.setting("theme") }.getOrNull()
        val bg = runCatching { core.setting("theme_background") }.getOrNull()
        val accent = runCatching { core.setting("theme_accent") }.getOrNull()
        palette = palette(id, bg, accent)
    }

    fun setTheme(id: String) {
        runCatching { core.setSetting("theme", id) }
        loadTheme()
    }

    /** Relee la biblioteca y el inicio (después de importar, sincronizar…). */
    fun reload() {
        viewModelScope.launch {
            val (lists, h) = withContext(Dispatchers.IO) {
                runCatching { core.playlists() }.getOrDefault(emptyList()) to runCatching { core.home() }.getOrNull()
            }
            playlists = lists
            home = h
            (screen as? Screen.Playlist)?.let { loadPlaylist(it.id) }
        }
    }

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
            Screen.Search, Screen.Library -> Screen.Home
            Screen.Home -> return false
        }
        show(from)
        return true
    }

    fun import(link: String) {
        if (link.isBlank() || importing) return
        importing = true
        viewModelScope.launch {
            try {
                val r = core.importSpotify(link.trim())
                notice = (listOf(str(R.string.imported, r.playlist.name, r.playlist.trackCount.toInt())) + r.warnings)
                    .joinToString("\n")
                reload()
            } catch (e: Exception) {
                notice = e.message ?: str(R.string.import_failed)
            } finally {
                importing = false
            }
        }
    }

    private fun io(block: () -> Unit, after: () -> Unit = {}) {
        viewModelScope.launch {
            val err = withContext(Dispatchers.IO) { runCatching(block).exceptionOrNull() }
            if (err != null) notice = err.message
            after()
        }
    }

    fun delete(id: String) = io({ core.deletePlaylist(id) }) { reload() }

    fun createPlaylist(name: String, first: Song? = null) = io({
        val p = core.createPlaylist(name)
        first?.let { core.addToPlaylist(p.id, it) }
    }) { reload() }

    fun rename(id: String, name: String) = io({ core.renamePlaylist(id, name) }) { reload() }

    fun addTo(p: PlaylistSummary, song: Song) {
        viewModelScope.launch {
            val added = withContext(Dispatchers.IO) { runCatching { core.addToPlaylist(p.id, song) } }
            notice = added.fold(
                { if (it) str(R.string.added_to, p.name) else str(R.string.already_in, p.name) },
                { it.message },
            )
            reload()
        }
    }

    fun removeFrom(id: String, index: Int) {
        viewModelScope.launch {
            val d = withContext(Dispatchers.IO) { runCatching { core.removeFromPlaylist(id, index.toUInt()) } }
            d.onSuccess { openPlaylist = it }.onFailure { notice = it.message }
            reload()
        }
    }

    fun ownPlaylists(): List<PlaylistSummary> = runCatching { core.ownPlaylists() }.getOrDefault(emptyList())

    fun toggleFavorite(song: Song) {
        viewModelScope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { core.toggleFavorite(song, str(R.string.favorites)) } }
            r.onSuccess { currentFavorite = it }.onFailure { notice = it.message }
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
            suggestions = emptyList()
            searching = false
            return
        }
        searchJob = viewModelScope.launch {
            delay(TYPING_PAUSE_MS)
            searching = true
            launch {
                suggestions = runCatching { core.suggestions(text, app.resources.configuration.locales[0].language) }
                    .getOrDefault(emptyList()).take(5)
            }
            try {
                results = core.searchVideos(text, 20u)
            } catch (e: Exception) {
                notice = e.message
            } finally {
                searching = false
            }
        }
    }

    companion object {
        /** ID de favoritas (crates/mobile/src/library.rs, el mismo que la PC). */
        const val FAV_ID = "favoritos"
        private const val TYPING_PAUSE_MS = 450L
    }
}
