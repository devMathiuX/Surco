package io.github.devmathiux.surco.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.playback.toMediaItem
import io.github.devmathiux.surco.playback.videoMediaItem

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SurcoScreen(vm: SurcoViewModel, player: PlayerConnection, initialLink: String?) {
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            val s = vm.screen
            TopAppBar(
                title = {
                    Text(
                        when (s) {
                            Screen.Library -> "Surco"
                            Screen.Search -> "Buscar"
                            is Screen.Playlist -> vm.openPlaylist?.name ?: ""
                        },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                navigationIcon = {
                    if (s is Screen.Playlist) {
                        IconButton(onClick = { vm.back() }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, "Volver")
                        }
                    }
                },
            )
        },
        bottomBar = {
            Column {
                MiniPlayer(player)
                NavigationBar(containerColor = SurcoColors.panel) {
                    NavigationBarItem(
                        selected = vm.screen !is Screen.Search,
                        onClick = { vm.show(Screen.Library) },
                        icon = { Icon(Icons.AutoMirrored.Filled.QueueMusic, null) },
                        label = { Text("Biblioteca") },
                    )
                    NavigationBarItem(
                        selected = vm.screen is Screen.Search,
                        onClick = { vm.show(Screen.Search) },
                        icon = { Icon(Icons.Filled.Search, null) },
                        label = { Text("Buscar") },
                    )
                }
            }
        },
        snackbarHost = {
            val notice = vm.notice ?: player.error
            if (notice != null) {
                Snackbar(
                    modifier = Modifier.padding(12.dp),
                    action = {
                        TextButton(onClick = { vm.dismissNotice(); player.dismissError() }) { Text("OK") }
                    },
                ) { Text(notice) }
            }
        },
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize()) {
            when (val s = vm.screen) {
                Screen.Library -> Library(vm, initialLink)
                Screen.Search -> Search(vm, player)
                is Screen.Playlist -> PlaylistView(vm, player, s.id)
            }
        }
    }
}

@Composable
private fun Library(vm: SurcoViewModel, initialLink: String?) {
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            Text("Importar de Spotify", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.size(8.dp))
            OutlinedTextField(
                value = link,
                onValueChange = { link = it },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                placeholder = { Text("Link de una playlist") },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { vm.import(link); link = "" }),
            )
            Spacer(Modifier.size(8.dp))
            Button(onClick = { vm.import(link); link = "" }, enabled = !vm.importing && link.isNotBlank()) {
                if (vm.importing) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                else Text("Importar")
            }
            Spacer(Modifier.size(16.dp))
            Text("Tus playlists", style = MaterialTheme.typography.titleMedium)
        }
        if (vm.playlists.isEmpty()) {
            item {
                Text(
                    "Todavía no hay playlists. Pegá el link de una playlist de Spotify o compartila a Surco desde la app de Spotify.",
                    color = SurcoColors.textSecondary,
                )
            }
        }
        items(vm.playlists, key = { it.id }) { p -> PlaylistRow(p, onOpen = { vm.show(Screen.Playlist(p.id)) }, onDelete = { vm.delete(p.id) }) }
    }
}

@Composable
private fun PlaylistRow(p: PlaylistSummary, onOpen: () -> Unit, onDelete: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(SurcoColors.surface, RoundedCornerShape(8.dp))
            .clickable(onClick = onOpen)
            .padding(start = 14.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(p.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("${p.trackCount} canciones", color = SurcoColors.textSecondary, style = MaterialTheme.typography.bodySmall)
        }
        IconButton(onClick = onDelete) { Icon(Icons.Filled.Delete, "Quitar", tint = SurcoColors.textSecondary) }
    }
}

@Composable
private fun PlaylistView(vm: SurcoViewModel, player: PlayerConnection, id: String) {
    val detail = vm.openPlaylist
    if (detail == null || detail.id != id) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    val items = remember(detail) { detail.songs.mapIndexed { i, s -> s.toMediaItem(detail.id, i) } }
    LazyColumn(contentPadding = PaddingValues(vertical = 8.dp)) {
        itemsIndexed(detail.songs) { i, song ->
            val current = player.now.mediaId == items[i].mediaId
            SongRow(
                title = song.title,
                subtitle = song.artists.joinToString(", "),
                current = current,
                onClick = { player.play(items, i) },
            )
        }
    }
}

@Composable
private fun Search(vm: SurcoViewModel, player: PlayerConnection) {
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = vm.query,
            onValueChange = vm::search,
            modifier = Modifier.fillMaxWidth().padding(16.dp),
            singleLine = true,
            placeholder = { Text("Canción, artista…") },
            leadingIcon = { Icon(Icons.Filled.Search, null) },
        )
        if (vm.searching) {
            Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        }
        val items = remember(vm.results) { vm.results.map { videoMediaItem(it.id, it.title, it.channel) } }
        LazyColumn {
            itemsIndexed(vm.results) { i, v ->
                SongRow(
                    title = v.title,
                    subtitle = listOfNotNull(v.channel, v.durationSecs?.let(::formatSecs)).joinToString(" · "),
                    current = player.now.mediaId == items[i].mediaId,
                    onClick = { player.play(listOf(items[i]), 0) },
                )
            }
        }
    }
}

@Composable
private fun SongRow(title: String, subtitle: String, current: Boolean, onClick: () -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
    ) {
        Text(
            title,
            color = if (current) SurcoColors.accent else SurcoColors.text,
            fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(subtitle, color = SurcoColors.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun MiniPlayer(player: PlayerConnection) {
    val now = player.now
    if (now.title.isEmpty()) return
    Row(
        Modifier
            .fillMaxWidth()
            .background(SurcoColors.raised)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(now.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(now.artist, color = SurcoColors.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = { player.previous() }, enabled = now.hasPrevious) { Icon(Icons.Filled.SkipPrevious, "Anterior") }
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (now.loading) CircularProgressIndicator(Modifier.size(28.dp), strokeWidth = 2.dp)
            else IconButton(onClick = { player.toggle() }) {
                Icon(if (now.playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (now.playing) "Pausa" else "Reproducir")
            }
        }
        IconButton(onClick = { player.next() }, enabled = now.hasNext) { Icon(Icons.Filled.SkipNext, "Siguiente") }
        Spacer(Modifier.width(4.dp))
    }
}

private fun formatSecs(s: ULong): String {
    val total = s.toLong()
    return "%d:%02d".format(total / 60, total % 60)
}
