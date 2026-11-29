package io.github.devmathiux.surco.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.devmathiux.surco.core
import io.github.devmathiux.surco.core.PlaylistDetail
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.core.Video
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Pantallas de la app. */
sealed interface Screen {
    data object Library : Screen
    data object Search : Screen
    data class Playlist(val id: String) : Screen
}

class SurcoViewModel(app: Application) : AndroidViewModel(app) {
    private val core = app.core

    var screen by mutableStateOf<Screen>(Screen.Library)
        private set
    var playlists by mutableStateOf<List<PlaylistSummary>>(emptyList())
        private set
    var openPlaylist by mutableStateOf<PlaylistDetail?>(null)
        private set
    var importing by mutableStateOf(false)
        private set
    var notice by mutableStateOf<String?>(null)
        private set

    var query by mutableStateOf("")
        private set
    var results by mutableStateOf<List<Video>>(emptyList())
        private set
    var searching by mutableStateOf(false)
        private set
    private var searchJob: Job? = null

    init {
        reload()
    }

    private fun reload() {
        viewModelScope.launch {
            playlists = withContext(Dispatchers.IO) {
                runCatching { core.playlists() }.getOrDefault(emptyList())
            }
        }
    }

    fun show(s: Screen) {
        screen = s
        if (s is Screen.Playlist) {
            openPlaylist = null
            viewModelScope.launch {
                openPlaylist = withContext(Dispatchers.IO) { runCatching { core.playlist(s.id) }.getOrNull() }
            }
        }
    }

    /** Vuelve atrás; `false` si ya está en la pantalla principal. */
    fun back(): Boolean = when (screen) {
        Screen.Library -> false
        else -> {
            screen = Screen.Library
            true
        }
    }

    fun import(link: String) {
        if (link.isBlank() || importing) return
        importing = true
        viewModelScope.launch {
            try {
                val r = core.importSpotify(link.trim())
                notice = (listOf("Se importó «${r.playlist.name}» (${r.playlist.trackCount} canciones)") + r.warnings)
                    .joinToString("\n")
                reload()
            } catch (e: Exception) {
                notice = e.message ?: "No se pudo importar"
            } finally {
                importing = false
            }
        }
    }

    fun delete(id: String) {
        viewModelScope.launch {
            withContext(Dispatchers.IO) { runCatching { core.deletePlaylist(id) } }
            reload()
        }
    }

    fun dismissNotice() {
        notice = null
    }

    /** Busca mientras se escribe, con una pausa para no buscar letra por letra. */
    fun search(text: String) {
        query = text
        searchJob?.cancel()
        if (text.isBlank()) {
            results = emptyList()
            searching = false
            return
        }
        searchJob = viewModelScope.launch {
            delay(TYPING_PAUSE_MS)
            searching = true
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
        private const val TYPING_PAUSE_MS = 450L
    }
}
