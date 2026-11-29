package io.github.devmathiux.surco.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.Player
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlayedSong
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.playback.toMediaItem
import io.github.devmathiux.surco.playback.videoMediaItem
import java.time.LocalTime

/** Las pestañas de abajo, sin contar las pantallas que se abren encima. */
private fun Screen.tab(): Screen = when (this) {
    Screen.Home, Screen.Search, Screen.Library -> this
    is Screen.Playlist -> from.tab()
    is Screen.Player -> from.tab()
    is Screen.Queue -> from.tab()
    is Screen.Settings -> from.tab()
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SurcoScreen(vm: SurcoViewModel, player: PlayerConnection, initialLink: String?) {
    LaunchedEffect(player.now.mediaId) { vm.checkFavorite(player.now.song) }
    val s = vm.screen
    val backdrop = P.backdrop
    Box(
        Modifier
            .fillMaxSize()
            .background(P.background)
            .then(if (backdrop != null) Modifier.background(backdrop) else Modifier),
    ) {
        Scaffold(
            containerColor = Color.Transparent,
            topBar = {
                if (s !is Screen.Player) TopBar(vm, s)
            },
            bottomBar = {
                if (s !is Screen.Player) {
                    Column {
                        MiniPlayer(player) { vm.show(Screen.Player(vm.screen)) }
                        BottomTabs(vm, s.tab())
                    }
                }
            },
            snackbarHost = {
                val notice = vm.notice ?: player.error?.let { stringResource(R.string.play_failed, it) }
                if (notice != null) {
                    LaunchedEffect(notice) {
                        kotlinx.coroutines.delay(if (player.error != null) 10_000 else 4_000)
                        vm.dismissNotice()
                        player.dismissError()
                    }
                    Snackbar(
                        modifier = Modifier.padding(12.dp),
                        containerColor = P.raised,
                        contentColor = P.text,
                        action = {
                            TextButton(onClick = { vm.dismissNotice(); player.dismissError() }) { Text(stringResource(R.string.ok)) }
                        },
                    ) { Text(notice) }
                }
            },
        ) { padding ->
            Box(Modifier.padding(padding).fillMaxSize()) {
                when (s) {
                    Screen.Home -> HomeScreen(vm, player)
                    Screen.Search -> SearchScreen(vm, player)
                    Screen.Library -> LibraryScreen(vm, initialLink)
                    is Screen.Playlist -> PlaylistScreen(vm, player, s.id)
                    is Screen.Player -> PlayerScreen(vm, player)
                    is Screen.Queue -> QueueScreen(player)
                    is Screen.Settings -> SettingsScreen(vm)
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TopBar(vm: SurcoViewModel, s: Screen) {
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    val playlist = (s as? Screen.Playlist)?.let { vm.openPlaylist?.takeIf { p -> p.id == it.id } }
    TopAppBar(
        colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Transparent),
        title = {
            Text(
                when (s) {
                    Screen.Home -> greeting()
                    Screen.Search -> stringResource(R.string.nav_search)
                    Screen.Library -> stringResource(R.string.nav_library)
                    is Screen.Playlist -> playlist?.name.orEmpty()
                    is Screen.Queue -> stringResource(R.string.queue)
                    is Screen.Settings -> stringResource(R.string.settings)
                    is Screen.Player -> ""
                },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                fontWeight = FontWeight.Bold,
            )
        },
        navigationIcon = {
            if (s is Screen.Playlist || s is Screen.Queue || s is Screen.Settings) {
                IconButton(onClick = { vm.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back)) }
            }
        },
        actions = {
            if (playlist != null && playlist.editable && !vm.isFavoritesPlaylist(playlist.id)) {
                IconButton(onClick = { renaming = true }) { Icon(Icons.Filled.Edit, stringResource(R.string.rename)) }
            }
            if (playlist != null && !vm.isFavoritesPlaylist(playlist.id)) {
                IconButton(onClick = { deleting = true }) { Icon(Icons.Filled.Delete, stringResource(R.string.remove)) }
            }
            if (s == Screen.Home || s == Screen.Library) {
                IconButton(onClick = { vm.show(Screen.Settings(s)) }) { Icon(Icons.Filled.Settings, stringResource(R.string.settings)) }
            }
        },
    )
    if (renaming && playlist != null) {
        NameDialog(stringResource(R.string.rename), playlist.name, stringResource(R.string.save), onDone = { vm.rename(playlist.id, it) }, onClose = { renaming = false })
    }
    if (deleting && playlist != null) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            text = { Text(stringResource(R.string.remove_playlist_confirm, playlist.name)) },
            confirmButton = {
                TextButton(onClick = { deleting = false; vm.delete(playlist.id); vm.back() }) { Text(stringResource(R.string.remove)) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

@Composable
private fun greeting(): String {
    val h = LocalTime.now().hour
    return stringResource(
        when (h) {
            in 6..12 -> R.string.greeting_morning
            in 13..19 -> R.string.greeting_afternoon
            else -> R.string.greeting_night
        },
    )
}

@Composable
private fun BottomTabs(vm: SurcoViewModel, tab: Screen) {
    val colors = NavigationBarItemDefaults.colors(
        selectedIconColor = P.accent,
        selectedTextColor = P.accent,
        indicatorColor = P.raised,
        unselectedIconColor = P.textSecondary,
        unselectedTextColor = P.textSecondary,
    )
    NavigationBar(containerColor = P.panel) {
        NavigationBarItem(tab == Screen.Home, { vm.show(Screen.Home) }, { Icon(Icons.Filled.Home, null) }, label = { Text(stringResource(R.string.nav_home)) }, colors = colors)
        NavigationBarItem(tab == Screen.Search, { vm.show(Screen.Search) }, { Icon(Icons.Filled.Search, null) }, label = { Text(stringResource(R.string.nav_search)) }, colors = colors)
        NavigationBarItem(tab == Screen.Library, { vm.show(Screen.Library) }, { Icon(Icons.Filled.LibraryMusic, null) }, label = { Text(stringResource(R.string.nav_library)) }, colors = colors)
    }
}

// ── Inicio ─────────────────────────────────────────────────────────────────

@Composable
private fun HomeScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val home = vm.home
    if (home == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    val empty = home.recentPlaylists.isEmpty() && home.recentSongs.isEmpty() && vm.playlists.isEmpty()
    LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
        if (empty) {
            item {
                Text(stringResource(R.string.home_empty), Modifier.padding(16.dp), color = P.textSecondary)
            }
        }
        val tiles = home.recentPlaylists.ifEmpty { vm.playlists.take(8) }
        if (tiles.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.home_recent_playlists)) }
            item {
                LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    items(tiles, key = { it.id }) { p -> PlaylistTile(p) { vm.show(Screen.Playlist(p.id, Screen.Home)) } }
                }
            }
        }
        if (home.topSongs.isNotEmpty()) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SectionTitle(stringResource(R.string.home_top), Modifier.weight(1f))
                    TextButton(onClick = { player.play(home.topSongs.mediaItems("top"), 0) }, modifier = Modifier.padding(top = 12.dp, end = 8.dp)) {
                        Icon(Icons.Filled.PlayArrow, null)
                        Text(stringResource(R.string.play_all))
                    }
                }
            }
            playedRows(home.topSongs.take(5), "top", vm, player)
        }
        if (home.recentSongs.isNotEmpty()) {
            item { SectionTitle(stringResource(R.string.home_recent_songs)) }
            playedRows(home.recentSongs, "recientes", vm, player)
        }
    }
}

private fun List<PlayedSong>.mediaItems(key: String) = mapIndexed { i, p -> p.song.toMediaItem(null, i, p.youtubeId, list = key) }

private fun androidx.compose.foundation.lazy.LazyListScope.playedRows(
    songs: List<PlayedSong>,
    key: String,
    vm: SurcoViewModel,
    player: PlayerConnection,
) {
    itemsIndexed(songs, key = { i, _ -> "$key$i" }) { i, p ->
        val items = songs.mediaItems(key)
        SongRow(
            title = p.song.title,
            subtitle = p.song.artists.joinToString(", "),
            cover = videoCover(p.youtubeId),
            current = player.now.mediaId == items[i].mediaId,
            onClick = { player.play(items, i) },
            menu = { dismiss ->
                SongMenuItems(p.song, vm, dismiss, onPlayNext = { player.enqueue(items[i], true) }, onEnqueue = { player.enqueue(items[i], false) })
            },
        )
    }
}

@Composable
private fun PlaylistTile(p: PlaylistSummary, onClick: () -> Unit) {
    Column(
        Modifier
            .width(140.dp)
            .background(P.surface, RoundedCornerShape(P.radius))
            .border(if (P.id == "brutal") 2.dp else 0.dp, P.border, RoundedCornerShape(P.radius))
            .clickable(onClick = onClick)
            .padding(12.dp),
    ) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(1f).background(P.raised, RoundedCornerShape(P.radius)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                if (p.id == "favoritos") Icons.Filled.Favorite else Icons.AutoMirrored.Filled.QueueMusic,
                null,
                tint = P.accent,
                modifier = Modifier.size(40.dp),
            )
        }
        Spacer(Modifier.height(8.dp))
        Text(p.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(pluralStringResource(R.plurals.songs, p.trackCount.toInt(), p.trackCount.toInt()), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

// ── Biblioteca ─────────────────────────────────────────────────────────────

@Composable
private fun LibraryScreen(vm: SurcoViewModel, initialLink: String?) {
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    var creating by remember { mutableStateOf(false) }
    // Favoritas primero, después el orden de la biblioteca.
    val lists = remember(vm.playlists) { vm.playlists.sortedBy { if (vm.isFavoritesPlaylist(it.id)) 0 else 1 } }
    LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            Column(
                Modifier.fillMaxWidth().background(P.surface, RoundedCornerShape(P.radius)).padding(14.dp),
            ) {
                Text(stringResource(R.string.import_title), style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.size(8.dp))
                OutlinedTextField(
                    value = link,
                    onValueChange = { link = it },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                    placeholder = { Text(stringResource(R.string.import_hint)) },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { vm.import(link); link = "" }),
                )
                Spacer(Modifier.size(8.dp))
                Button(onClick = { vm.import(link); link = "" }, enabled = !vm.importing && link.isNotBlank()) {
                    if (vm.importing) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = P.onAccent)
                    else Text(stringResource(R.string.import_button))
                }
            }
        }
        item {
            OutlinedButton(onClick = { creating = true }) {
                Icon(Icons.Filled.Add, null)
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.new_playlist))
            }
        }
        if (lists.isEmpty()) {
            item { Text(stringResource(R.string.library_empty), color = P.textSecondary) }
        }
        items(lists, key = { it.id }) { p -> PlaylistRow(p) { vm.show(Screen.Playlist(p.id, Screen.Library)) } }
    }
    if (creating) {
        NameDialog(stringResource(R.string.new_playlist), "", stringResource(R.string.create), onDone = { vm.createPlaylist(it) }, onClose = { creating = false })
    }
}

@Composable
private fun PlaylistRow(p: PlaylistSummary, onOpen: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(P.surface, RoundedCornerShape(P.radius))
            .clickable(onClick = onOpen)
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(44.dp).background(P.raised, RoundedCornerShape(P.radius)), contentAlignment = Alignment.Center) {
            Icon(if (p.id == "favoritos") Icons.Filled.Favorite else Icons.AutoMirrored.Filled.QueueMusic, null, tint = P.accent)
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(p.name, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(pluralStringResource(R.plurals.songs, p.trackCount.toInt(), p.trackCount.toInt()), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
        }
    }
}

// ── Playlist ───────────────────────────────────────────────────────────────

@Composable
private fun PlaylistScreen(vm: SurcoViewModel, player: PlayerConnection, id: String) {
    val detail = vm.openPlaylist
    if (detail == null || detail.id != id) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    val items = remember(detail) { detail.songs.mapIndexed { i, s -> s.toMediaItem(detail.id, i, detail.videos.getOrNull(i)) } }
    LazyColumn(contentPadding = PaddingValues(bottom = 8.dp)) {
        item {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    pluralStringResource(R.plurals.songs, detail.songs.size, detail.songs.size),
                    color = P.textSecondary,
                    modifier = Modifier.weight(1f),
                )
                OutlinedButton(onClick = { player.play(items, 0, shuffle = true) }, enabled = items.isNotEmpty()) {
                    Icon(Icons.Filled.Shuffle, null)
                }
                Spacer(Modifier.width(8.dp))
                Button(onClick = { player.play(items, 0) }, enabled = items.isNotEmpty()) {
                    Icon(Icons.Filled.PlayArrow, null)
                    Text(stringResource(R.string.play_all))
                }
            }
        }
        itemsIndexed(detail.songs) { i, song ->
            SongRow(
                title = song.title,
                subtitle = song.artists.joinToString(", "),
                cover = videoCover(detail.videos.getOrNull(i)),
                current = player.now.mediaId == items[i].mediaId,
                onClick = { player.play(items, i) },
                menu = { dismiss ->
                    SongMenuItems(
                        song, vm, dismiss,
                        onPlayNext = { player.enqueue(items[i], true) },
                        onEnqueue = { player.enqueue(items[i], false) },
                        onRemove = if (detail.editable) ({ vm.removeFrom(detail.id, i) }) else null,
                    )
                },
            )
        }
    }
}

// ── Buscar ─────────────────────────────────────────────────────────────────

@Composable
private fun SearchScreen(vm: SurcoViewModel, player: PlayerConnection) {
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = vm.query,
            onValueChange = vm::search,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            singleLine = true,
            placeholder = { Text(stringResource(R.string.search_hint)) },
            leadingIcon = { Icon(Icons.Filled.Search, null) },
            trailingIcon = {
                if (vm.query.isNotEmpty()) IconButton(onClick = { vm.search("") }) { Icon(Icons.Filled.Close, null) }
            },
        )
        if (vm.suggestions.isNotEmpty()) {
            LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(vm.suggestions) { s -> SuggestionChip(onClick = { vm.search(s) }, label = { Text(s) }) }
            }
        }
        if (vm.searching) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 4.dp), color = P.accent)
        val items = remember(vm.results) { vm.results.map { videoMediaItem(it.id, it.title, it.channel) } }
        LazyColumn {
            itemsIndexed(vm.results, key = { i, v -> "$i-${v.id}" }) { i, v ->
                SongRow(
                    title = v.title,
                    subtitle = listOfNotNull(v.channel, v.durationSecs?.let { formatMs(it.toLong() * 1000) }).joinToString(" · "),
                    cover = videoCover(v.id),
                    current = player.now.mediaId == items[i].mediaId,
                    onClick = { player.play(items, i) },
                    menu = { dismiss ->
                        val song = io.github.devmathiux.surco.core.Song(v.title, listOfNotNull(v.channel), null, (v.durationSecs ?: 0u) * 1000u, null, null)
                        SongMenuItems(song, vm, dismiss, onPlayNext = { player.enqueue(items[i], true) }, onEnqueue = { player.enqueue(items[i], false) })
                    },
                )
            }
        }
    }
}

// ── Reproductor ────────────────────────────────────────────────────────────

@Composable
private fun MiniPlayer(player: PlayerConnection, onOpen: () -> Unit) {
    val now = player.now
    if (now.title.isEmpty()) return
    Column(Modifier.fillMaxWidth().background(P.raised).clickable(onClick = onOpen)) {
        val progress = if (player.duration > 0) player.position.toFloat() / player.duration else 0f
        LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth().height(2.dp), color = P.accent, trackColor = Color.Transparent)
        Row(Modifier.padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(now.artwork, 40.dp)
            if (!P.plain) Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(now.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(now.artist, color = P.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            PlayPause(now, player, 48)
            IconButton(onClick = { player.next() }, enabled = now.hasNext) { Icon(Icons.Filled.SkipNext, stringResource(R.string.next)) }
        }
    }
}

@Composable
private fun PlayPause(now: NowPlaying, player: PlayerConnection, size: Int) {
    Box(Modifier.size(size.dp), contentAlignment = Alignment.Center) {
        if (now.loading) {
            CircularProgressIndicator(Modifier.size((size * 0.6).dp), strokeWidth = 2.dp, color = P.accent)
        } else {
            FilledIconButton(
                onClick = { player.toggle() },
                modifier = Modifier.size(size.dp),
                colors = IconButtonDefaults.filledIconButtonColors(containerColor = P.accent, contentColor = P.onAccent),
            ) {
                Icon(
                    if (now.playing) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                    stringResource(if (now.playing) R.string.pause else R.string.play),
                    modifier = Modifier.size((size * 0.55).dp),
                )
            }
        }
    }
}

@Composable
private fun PlayerScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val now = player.now
    var adding by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().padding(horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { vm.back() }) { Icon(Icons.Filled.KeyboardArrowDown, stringResource(R.string.back)) }
            Text(stringResource(R.string.now_playing), Modifier.weight(1f), textAlign = TextAlign.Center, color = P.textSecondary)
            IconButton(onClick = { vm.show(Screen.Queue((vm.screen as Screen.Player).from)) }) {
                Icon(Icons.AutoMirrored.Filled.QueueMusic, stringResource(R.string.queue))
            }
        }
        Spacer(Modifier.weight(0.5f))
        if (!P.plain) Cover(now.artwork, 300.dp)
        Spacer(Modifier.weight(0.5f))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(now.title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(now.artist, color = P.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            now.song?.let { song ->
                IconButton(onClick = { vm.toggleFavorite(song) }) {
                    Icon(
                        if (vm.currentFavorite) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        stringResource(if (vm.currentFavorite) R.string.remove_favorite else R.string.add_favorite),
                        tint = if (vm.currentFavorite) P.accent else P.textSecondary,
                    )
                }
                IconButton(onClick = { adding = true }) { Icon(Icons.Filled.Add, stringResource(R.string.add_to)) }
            }
        }
        var dragging by remember { mutableStateOf(false) }
        var dragValue by remember { mutableFloatStateOf(0f) }
        val duration = player.duration.coerceAtLeast(1)
        Slider(
            value = if (dragging) dragValue else player.position.toFloat() / duration,
            onValueChange = { dragging = true; dragValue = it },
            onValueChangeFinished = { player.seek((dragValue * duration).toLong()); dragging = false },
            colors = SliderDefaults.colors(thumbColor = P.accent, activeTrackColor = P.accent, inactiveTrackColor = P.raised),
        )
        Row(Modifier.fillMaxWidth()) {
            Text(formatMs(if (dragging) (dragValue * duration).toLong() else player.position), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
            Spacer(Modifier.weight(1f))
            Text(formatMs(player.duration), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
        }
        Row(Modifier.fillMaxWidth().padding(vertical = 16.dp), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { player.toggleShuffle() }) {
                Icon(Icons.Filled.Shuffle, stringResource(R.string.shuffle), tint = if (now.shuffle) P.accent else P.textSecondary)
            }
            IconButton(onClick = { player.previous() }) { Icon(Icons.Filled.SkipPrevious, stringResource(R.string.previous), Modifier.size(36.dp)) }
            PlayPause(now, player, 72)
            IconButton(onClick = { player.next() }, enabled = now.hasNext) { Icon(Icons.Filled.SkipNext, stringResource(R.string.next), Modifier.size(36.dp)) }
            IconButton(onClick = { player.cycleRepeat() }) {
                Icon(
                    if (now.repeat == Player.REPEAT_MODE_ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
                    stringResource(R.string.repeat),
                    tint = if (now.repeat == Player.REPEAT_MODE_OFF) P.textSecondary else P.accent,
                )
            }
        }
        Spacer(Modifier.height(24.dp))
    }
    val song = now.song
    if (adding && song != null) {
        AddToDialog(vm.ownPlaylists(), onPick = { vm.addTo(it, song) }, onNew = { vm.createPlaylist(it, song) }, onClose = { adding = false })
    }
}

@Composable
private fun QueueScreen(player: PlayerConnection) {
    val queue = player.queue
    if (queue.isEmpty()) {
        Text(stringResource(R.string.queue_empty), Modifier.padding(16.dp), color = P.textSecondary)
        return
    }
    LazyColumn {
        itemsIndexed(queue, key = { _, e -> "${e.index}-${e.mediaId}" }) { i, e ->
            val current = i == player.now.index
            Row(
                Modifier.fillMaxWidth().clickable { player.jumpTo(i) }.padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(e.title, color = if (current) P.accent else P.text, fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(e.artist, color = P.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                IconButton(onClick = { player.move(i, i - 1) }, enabled = i > 0) { Icon(Icons.Filled.KeyboardArrowUp, null, tint = P.textSecondary) }
                IconButton(onClick = { player.move(i, i + 1) }, enabled = i < queue.size - 1) { Icon(Icons.Filled.KeyboardArrowDown, null, tint = P.textSecondary) }
                IconButton(onClick = { player.removeAt(i) }, enabled = !current) { Icon(Icons.Filled.Close, stringResource(R.string.remove), tint = P.textSecondary) }
            }
        }
    }
}

// ── Ajustes ────────────────────────────────────────────────────────────────

@Composable
private fun SettingsScreen(vm: SurcoViewModel) {
    val names = mapOf(
        "dark" to R.string.theme_dark, "green" to R.string.theme_green, "light" to R.string.theme_light,
        "light-pink" to R.string.theme_light_pink, "glass" to R.string.theme_glass, "brutal" to R.string.theme_brutal,
        "glow" to R.string.theme_glow, "minimal" to R.string.theme_minimal,
    )
    LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { Text(stringResource(R.string.theme), style = MaterialTheme.typography.titleMedium) }
        items(Palettes, key = { it.id }) { p ->
            val selected = vm.palette.id == p.id
            Row(
                Modifier
                    .fillMaxWidth()
                    .background(p.background, RoundedCornerShape(p.radius))
                    .border(if (selected) 2.dp else 1.dp, if (selected) p.accent else p.border, RoundedCornerShape(p.radius))
                    .clickable { vm.setTheme(p.id) }
                    .padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(20.dp).background(p.accent, RoundedCornerShape(p.radius / 2)))
                Spacer(Modifier.width(12.dp))
                Text(stringResource(names.getValue(p.id)), color = p.text, fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal)
            }
        }
        vm.update?.let { (version, url) ->
            item {
                val ctx = androidx.compose.ui.platform.LocalContext.current
                Button(onClick = {
                    ctx.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url)))
                }) { Text(stringResource(R.string.update_download, version)) }
            }
        }
        item { AccountSection(vm) }
        item {
            Spacer(Modifier.height(16.dp))
            Text(stringResource(R.string.version, vm.version()), color = P.textSecondary)
        }
    }
}

@Composable
private fun AccountSection(vm: SurcoViewModel) {
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var confirmDelete by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(top = 16.dp).background(P.surface, RoundedCornerShape(P.radius)).padding(14.dp)) {
        Text(stringResource(R.string.account), style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(8.dp))
        val signedIn = vm.accountEmail
        val sentTo = vm.codeSentTo
        when {
            signedIn != null -> {
                Text(stringResource(R.string.signed_in_as, signedIn))
                Text(
                    stringResource(if (vm.syncing) R.string.syncing else R.string.synced),
                    color = P.textSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { vm.syncNow() }, enabled = !vm.syncing) { Text(stringResource(R.string.sync_now)) }
                    OutlinedButton(onClick = { vm.signOut() }) { Text(stringResource(R.string.sign_out)) }
                }
                TextButton(onClick = { confirmDelete = true }, enabled = !vm.accountBusy) {
                    Text(stringResource(R.string.delete_account), color = MaterialTheme.colorScheme.error)
                }
            }
            sentTo != null -> {
                Text(stringResource(R.string.code_sent, sentTo), color = P.textSecondary)
                OutlinedTextField(
                    code, { code = it.filter(Char::isDigit).take(8) },
                    singleLine = true,
                    label = { Text(stringResource(R.string.code)) },
                    keyboardOptions = KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.NumberPassword, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { vm.verifyCode(code) }),
                )
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { vm.verifyCode(code) }, enabled = !vm.accountBusy && code.length >= 6) { Text(stringResource(R.string.sign_in)) }
                    TextButton(onClick = { code = ""; vm.changeEmail() }) { Text(stringResource(R.string.change_email)) }
                }
            }
            else -> {
                Text(stringResource(R.string.account_intro), color = P.textSecondary)
                OutlinedTextField(
                    email, { email = it },
                    singleLine = true,
                    label = { Text(stringResource(R.string.email)) },
                    keyboardOptions = KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Email, imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { vm.sendCode(email) }),
                )
                Spacer(Modifier.height(8.dp))
                Button(onClick = { vm.sendCode(email) }, enabled = !vm.accountBusy && email.contains('@')) {
                    if (vm.accountBusy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = P.onAccent)
                    else Text(stringResource(R.string.send_code))
                }
            }
        }
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            text = { Text(stringResource(R.string.delete_account_confirm)) },
            confirmButton = {
                TextButton(onClick = { confirmDelete = false; vm.deleteAccount() }) {
                    Text(stringResource(R.string.delete_account), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}
