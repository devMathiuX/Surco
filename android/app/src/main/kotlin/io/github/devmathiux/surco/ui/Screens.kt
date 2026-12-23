package io.github.devmathiux.surco.ui

import android.content.Intent
import androidx.compose.foundation.background
import sh.calvin.reorderable.ReorderableItem
import androidx.compose.ui.draw.alpha
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddCircleOutline
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.RectangleShape
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.filterSongs
import io.github.devmathiux.surco.playback.toMediaItem

/** Las pestañas de abajo, sin contar las pantallas que se abren encima. */
private fun Screen.tab(): Screen = when (this) {
    Screen.Home, Screen.Search, Screen.Library -> this
    is Screen.Playlist -> from.tab()
    is Screen.Player -> from.tab()
    is Screen.Queue -> from.tab()
    is Screen.Settings -> from.tab()
    is Screen.Equalizer -> from.tab()
}

@Composable
fun SurcoScreen(vm: SurcoViewModel, player: PlayerConnection, initialLink: String?) {
    LaunchedEffect(player.now.mediaId) { vm.checkFavorite(player.now.song) }
    val s = vm.screen
    val backdrop = P.backdrop
    val glass = rememberLayerBackdrop()
    Box(Modifier.fillMaxSize()) {
        // El fondo va aparte y grabado como capa: es lo que el vidrio de las
        // tarjetas desenfoca y refracta.
        Box(
            Modifier
                .matchParentSize()
                .layerBackdrop(glass)
                .background(P.background)
                .then(if (backdrop != null) Modifier.background(backdrop) else Modifier),
        ) {
            if (P.glassy) Blobs(P)
        }
        CompositionLocalProvider(LocalGlass provides if (P.glassy) glass else null) {
            Scaffold(
                containerColor = Color.Transparent,
                contentColor = P.text,
                bottomBar = {
                    if (s !is Screen.Player) {
                        Column {
                            MiniPlayer(vm, player) { vm.show(Screen.Player(vm.screen)) }
                            BottomTabs(vm, s.tab())
                        }
                    }
                },
                snackbarHost = {
                    val notice = vm.notice ?: player.error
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
                        ) {
                            val icon = errorIcon(notice)
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (icon != null) {
                                    Icon(icon, contentDescription = null, tint = P.textSecondary, modifier = Modifier.size(20.dp))
                                    Spacer(Modifier.width(10.dp))
                                }
                                Text(notice)
                            }
                        }
                    }
                },
            ) { padding ->
                Box(Modifier.padding(padding).fillMaxSize()) {
                    when (s) {
                        Screen.Home -> HomeScreen(vm, player)
                        Screen.Search -> SearchScreen(vm, player)
                        Screen.Library -> LibraryScreen(vm, player, initialLink)
                        is Screen.Playlist -> PlaylistScreen(vm, player, s.id)
                        is Screen.Player -> PlayerScreen(vm, player)
                        is Screen.Queue -> QueueScreen(vm, player)
                        is Screen.Settings -> SettingsScreen(vm)
                        is Screen.Equalizer -> EqualizerScreen(vm)
                    }
                }
            }
            if (vm.pendingShare != null) ShareChoiceDialog(vm)
        }
    }
}

/** Manchas de color suaves del fondo de Vidrio y Brillo: lo que el vidrio deja ver. */
@Composable
private fun Blobs(p: Palette) {
    Canvas(Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        fun blob(color: Color, x: Float, y: Float, r: Float) = drawCircle(
            Brush.radialGradient(listOf(color, Color.Transparent), center = Offset(x, y), radius = r),
            radius = r,
            center = Offset(x, y),
        )
        // Brillo: manda el fondo oscuro y los destellos son un detalle.
        val k = if (p.id == "glow") 0.35f else 1f
        blob(p.accent.copy(alpha = 0.55f * k), w * 0.85f, h * 0.12f, w * 0.75f)
        blob(p.accent2.copy(alpha = 0.40f * k), w * 0.1f, h * 0.48f, w * 0.7f)
        if (p.id != "glow") blob(p.accent.copy(alpha = 0.35f), w * 0.8f, h * 0.85f, w * 0.6f)
    }
}

/** Llegó una playlist por link: seguirla o guardar una copia. */
@Composable
private fun ShareChoiceDialog(vm: SurcoViewModel) {
    AlertDialog(
        onDismissRequest = { vm.pendingShare = null },
        containerColor = P.panel,
        title = { Text(stringResource(R.string.shared_choice_title), color = P.text) },
        text = { Text(stringResource(R.string.shared_choice_message), color = P.textSecondary) },
        confirmButton = {
            TextButton(onClick = { vm.openShared(follow = true) }) { Text(stringResource(R.string.shared_follow), color = P.accent) }
        },
        dismissButton = {
            TextButton(onClick = { vm.openShared(follow = false) }) { Text(stringResource(R.string.shared_copy), color = P.accent) }
        },
    )
}

@Composable
private fun BottomTabs(vm: SurcoViewModel, tab: Screen) {
    val colors = NavigationBarItemDefaults.colors(
        selectedIconColor = P.accent,
        selectedTextColor = P.accent,
        indicatorColor = P.accent.copy(alpha = 0.16f),
        unselectedIconColor = P.textSecondary,
        unselectedTextColor = P.textSecondary,
    )
    NavigationBar(
        modifier = if (P.glassy) Modifier.glass(P, RectangleShape) else Modifier,
        containerColor = if (P.glassy) Color.Transparent else P.panel,
        contentColor = P.text,
    ) {
        NavigationBarItem(tab == Screen.Home, { vm.show(Screen.Home) }, { Icon(Icons.Filled.Home, null) }, label = { Text(stringResource(R.string.nav_home)) }, colors = colors)
        NavigationBarItem(tab == Screen.Search, { vm.show(Screen.Search) }, { Icon(Icons.Filled.Search, null) }, label = { Text(stringResource(R.string.nav_search)) }, colors = colors)
        NavigationBarItem(tab == Screen.Library, { vm.show(Screen.Library) }, { Icon(Icons.Filled.LibraryMusic, null) }, label = { Text(stringResource(R.string.nav_library)) }, colors = colors)
    }
}

// ── Mini reproductor ───────────────────────────────────────────────────────

@Composable
private fun MiniPlayer(vm: SurcoViewModel, player: PlayerConnection, onOpen: () -> Unit) {
    val now = player.now
    if (now.title.isEmpty()) return
    val p = P
    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 16.dp)
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 6.dp)
            .card(p, shape)
            .background(p.raised.copy(alpha = if (p.dark) 0.35f else 0.6f))
            .clickable(onClick = onOpen),
    ) {
        Row(Modifier.padding(start = 10.dp, end = 4.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(now.artwork, 46.dp, corner = if (p.radius == 0.dp) 0.dp else 8.dp)
            if (!p.plain) Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(now.title, Modifier.slide(), fontWeight = FontWeight.SemiBold, maxLines = 1, color = p.text)
                Text(now.artist, Modifier.slide(), color = p.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1)
            }
            now.song?.let { song ->
                IconButton(onClick = { vm.toggleFavorite(song) }) {
                    Icon(
                        if (vm.currentFavorite) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        stringResource(if (vm.currentFavorite) R.string.remove_favorite else R.string.add_favorite),
                        tint = if (vm.currentFavorite) p.accent else p.text,
                    )
                }
            }
            PlayPause(now, player, 46)
            IconButton(onClick = { player.next() }, enabled = now.hasNext) {
                Icon(Icons.Filled.SkipNext, stringResource(R.string.next), tint = if (now.hasNext) p.text else p.textSecondary)
            }
        }
        val progress = if (player.duration > 0) (player.position.toFloat() / player.duration).coerceIn(0f, 1f) else 0f
        Box(Modifier.fillMaxWidth().height(3.dp).background(p.border.copy(alpha = 0.5f))) {
            Box(
                Modifier
                    .fillMaxWidth(progress)
                    .height(3.dp)
                    .background(Brush.horizontalGradient(listOf(p.accent, p.accent2))),
            )
        }
    }
}

/** Botón redondo de reproducir/pausa, con brillo. */
@Composable
fun PlayPause(now: NowPlaying, player: PlayerConnection, size: Int) {
    val p = P
    val shape = if (p.radius == 0.dp) RoundedCornerShape(0.dp) else CircleShape
    Box(
        Modifier
            .size(size.dp)
            .glow(p, shape, (size / 3).dp)
            .clip(shape)
            .background(p.accent, shape)
            .clickable { player.toggle() },
        contentAlignment = Alignment.Center,
    ) {
        if (now.loading) {
            CircularProgressIndicator(Modifier.size((size * 0.45).dp), strokeWidth = 2.dp, color = p.onAccent)
        } else {
            Icon(
                if (now.playing) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                stringResource(if (now.playing) R.string.pause else R.string.play),
                tint = p.onAccent,
                modifier = Modifier.size((size * 0.5).dp),
            )
        }
    }
}

// ── Playlist ───────────────────────────────────────────────────────────────

@Composable
private fun PlaylistScreen(vm: SurcoViewModel, player: PlayerConnection, id: String) {
    val detail = vm.openPlaylist
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var sorting by remember { mutableStateOf(false) }
    // Modo "mover canciones a mano": se arrastran (como en el iPhone).
    var reordering by remember(id) { mutableStateOf(vm.demoReorder) }
    // Lo que se busca dentro de la playlist (como en la PC). Se vacía al
    // cambiar de playlist.
    var query by remember(id) { mutableStateOf("") }
    if (detail == null || detail.id != id) {
        Column {
            Header("", onBack = { vm.back() })
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = P.accent) }
        }
        return
    }
    val items = remember(detail) { detail.songs.mapIndexed { i, s -> s.toMediaItem(detail.id, i, detail.videos.getOrNull(i)) } }
    val summary = vm.playlists.firstOrNull { it.id == id }
    // Las que coinciden (título, artista o álbum, sin mayúsculas ni
    // tildes: lo decide el núcleo, igual que en la PC). Tocar una pone a
    // sonar la playlist entera desde esa.
    val shown = remember(detail, query) {
        if (query.isBlank()) detail.songs.indices.toList()
        else filterSongs(detail.songs, query).map { it.toInt() }
    }
    val listState = rememberLazyListState()
    val drag = rememberReorder(listState, detail, detail.songs.size) { from, to -> vm.moveInPlaylist(detail.id, from, to) }
    LazyColumn(state = listState, contentPadding = PaddingValues(bottom = 8.dp)) {
        item {
            Header(detail.name, onBack = { vm.back() }) {
                if (reordering) {
                    TextButton(onClick = { reordering = false }) { Text(stringResource(R.string.sort_done), color = P.accent) }
                    return@Header
                }
                if (detail.followed) {
                    TextButton(onClick = { vm.keepCopy(detail.id) }) { Text(stringResource(R.string.keep_copy), color = P.accent) }
                }
                if (detail.editable && detail.songs.size > 1) {
                    Box {
                        IconButton(onClick = { sorting = true }) {
                            Icon(Icons.AutoMirrored.Filled.Sort, stringResource(R.string.sort), tint = P.textSecondary)
                        }
                        DropdownMenu(expanded = sorting, onDismissRequest = { sorting = false }) {
                            val order = io.github.devmathiux.surco.core.SortOrder.entries
                            val labels = listOf(R.string.sort_title, R.string.sort_artist, R.string.sort_album, R.string.sort_duration, R.string.sort_reverse)
                            order.zip(labels).forEach { (o, label) ->
                                DropdownMenuItem(text = { Text(stringResource(label)) }, onClick = { sorting = false; vm.sortPlaylist(detail.id, o) })
                            }
                            DropdownMenuItem(text = { Text(stringResource(R.string.sort_manual)) }, onClick = { sorting = false; query = ""; reordering = true })
                        }
                    }
                }
                if (detail.songs.isNotEmpty() && !detail.followed) {
                    val context = LocalContext.current
                    IconButton(onClick = {
                        vm.share(detail.id) { link ->
                            val send = Intent(Intent.ACTION_SEND)
                                .setType("text/plain")
                                .putExtra(Intent.EXTRA_TEXT, context.getString(R.string.share_text, detail.name, link))
                            context.startActivity(Intent.createChooser(send, null))
                        }
                    }) { Icon(Icons.Filled.Share, stringResource(R.string.share_link), tint = P.textSecondary) }
                }
                if (!vm.isFavoritesPlaylist(detail.id) && !detail.followed) {
                    IconButton(onClick = { renaming = true }) { Icon(Icons.Filled.Edit, stringResource(R.string.rename), tint = P.textSecondary) }
                }
                if (!vm.isFavoritesPlaylist(detail.id)) {
                    IconButton(onClick = { deleting = true }) { Icon(Icons.Filled.Delete, stringResource(R.string.remove), tint = P.textSecondary) }
                }
            }
        }
        item {
            Row(Modifier.padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (summary != null && !P.plain) {
                    PlaylistCover(summary, 96.dp)
                    Spacer(Modifier.width(16.dp))
                }
                Column(Modifier.weight(1f)) {
                    Text(
                        pluralStringResource(R.plurals.songs, detail.songs.size, detail.songs.size),
                        color = P.textSecondary,
                    )
                    if (detail.followed) {
                        Text(stringResource(R.string.followed_hint), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
                    }
                    Spacer(Modifier.height(10.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        PillButton(
                            stringResource(R.string.play_all),
                            onClick = { player.play(items, 0, from = detail.name, fromId = detail.id.takeIf { detail.editable }) },
                            enabled = items.isNotEmpty(),
                            icon = Icons.Filled.PlayArrow,
                        )
                        Spacer(Modifier.width(8.dp))
                        IconButton(onClick = { player.play(items, 0, shuffle = true, from = detail.name, fromId = detail.id.takeIf { detail.editable }) }, enabled = items.isNotEmpty()) {
                            Icon(Icons.Filled.Shuffle, stringResource(R.string.shuffle), tint = P.accent)
                        }
                    }
                }
            }
        }
        if (detail.songs.isNotEmpty()) {
            item(key = "playlist-offline") { OfflineBar(vm, detail) }
            item(key = "playlist-search") { PlaylistSearch(query, onChange = { query = it }) }
        }
        if (shown.isEmpty() && detail.songs.isNotEmpty()) {
            item(key = "playlist-no-matches") {
                Text(
                    stringResource(R.string.playlist_no_matches, query.trim()),
                    Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
                    color = P.textSecondary,
                )
            }
        }
        if (reordering) {
            // Como en el iPhone: portada, y se mueve dejando presionada la
            // canción (o arrastrando la manija).
            items(drag.order(), key = { Reorder.key(it) }) { i ->
                val song = detail.songs[i]
                ReorderableItem(drag.lazy, key = Reorder.key(i)) { dragging ->
                    DragRow(
                        title = song.title,
                        subtitle = song.artists.joinToString(", "),
                        cover = videoCover(detail.videos.getOrNull(i)),
                        dragging = dragging,
                        modifier = dragOnLongPress(drag, i),
                    ) {
                        Icon(
                            Icons.Filled.DragHandle,
                            stringResource(R.string.sort_manual),
                            tint = P.textSecondary,
                            modifier = dragHandle(drag, i).padding(12.dp),
                        )
                    }
                }
            }
            return@LazyColumn
        }
        items(shown, key = { "song-$it" }) { i ->
            val song = detail.songs[i]
            val current = player.now.mediaId == items[i].mediaId
            val video = downloadVideo(song, detail.videos.getOrNull(i))
            SongRow(
                title = song.title,
                subtitle = song.artists.joinToString(", "),
                cover = videoCover(video),
                download = downloadMark(song, video),
                current = current,
                playing = current && player.now.playing,
                onClick = { player.play(items, i, from = detail.name, fromId = detail.id.takeIf { detail.editable }) },
                menu = { dismiss ->
                    SongMenuItems(
                        song, vm, dismiss,
                        onPlayNext = { player.enqueue(items[i], true) },
                        onEnqueue = { player.enqueue(items[i], false) },
                        onRemove = if (detail.editable) ({ vm.removeFrom(detail.id, i) }) else null,
                        player = player,
                    )
                },
            )
        }
        // Las seguidas no se editan: agregar recomendadas no aplica.
        if (!detail.followed) recsSection(vm, player, detail.id, detail.name)
    }
    if (renaming) {
        NameDialog(stringResource(R.string.rename), detail.name, stringResource(R.string.save), onDone = { vm.rename(detail.id, it) }, onClose = { renaming = false })
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            containerColor = P.panel,
            text = { Text(stringResource(R.string.remove_playlist_confirm, detail.name), color = P.text) },
            confirmButton = {
                TextButton(onClick = { deleting = false; vm.delete(detail.id); vm.back() }) { Text(stringResource(R.string.remove)) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** Buscador dentro de una playlist. */
@Composable
private fun PlaylistSearch(query: String, onChange: (String) -> Unit) {
    val p = P
    Row(
        Modifier
            .padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 8.dp)
            .fillMaxWidth()
            .card(p, RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 12.dp))
            .padding(start = 12.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Search, null, tint = p.textSecondary, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(8.dp))
        Box(Modifier.weight(1f).padding(vertical = 12.dp)) {
            if (query.isEmpty()) Text(stringResource(R.string.playlist_search), color = p.textSecondary, fontSize = 15.sp)
            BasicTextField(
                value = query,
                onValueChange = onChange,
                singleLine = true,
                textStyle = TextStyle(color = p.text, fontSize = 15.sp),
                cursorBrush = SolidColor(p.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (query.isNotEmpty()) {
            IconButton(onClick = { onChange("") }) { Icon(Icons.Filled.Close, stringResource(R.string.clear), tint = p.textSecondary) }
        } else {
            Spacer(Modifier.height(48.dp))
        }
    }
}

/**
 * Recomendadas al final de la playlist (como en la PC): canciones parecidas
 * con un + para sumarlas; tocarlas las hace sonar con más parecidas.
 */
private fun androidx.compose.foundation.lazy.LazyListScope.recsSection(
    vm: SurcoViewModel,
    player: PlayerConnection,
    id: String,
    name: String,
) {
    val state = vm.recs[id]
    item(key = "recs-title") {
        Row(Modifier.padding(start = 20.dp, end = 12.dp, top = 24.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.recs_title), color = P.text, fontWeight = FontWeight.SemiBold, fontSize = 18.sp)
                Text(stringResource(R.string.recs_subtitle), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
            }
            if (state is Recs.Ready || state is Recs.Failed) {
                OutlinePill(
                    stringResource(if (state is Recs.Failed) R.string.recs_retry else R.string.recs_more),
                    onClick = { vm.loadRecs(id, again = true) },
                    icon = Icons.Filled.Refresh,
                )
            }
        }
    }
    when (state) {
        null, Recs.Loading -> item(key = "recs-loading") {
            Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = P.accent, modifier = Modifier.size(28.dp))
            }
        }
        Recs.Failed -> item(key = "recs-failed") {
            Text(stringResource(R.string.recs_failed), Modifier.padding(horizontal = 20.dp, vertical = 12.dp), color = P.textSecondary)
        }
        is Recs.Ready -> items(state.list, key = { "rec-" + it.id }) { v ->
            val current = player.now.mediaId == "video#${v.id}"
            SongRow(
                title = v.title,
                subtitle = listOfNotNull(v.channel, v.durationSecs?.let { formatMs(it.toLong() * 1000) }).joinToString(" • "),
                cover = videoCover(v.id),
                current = current,
                playing = current && player.now.playing,
                onClick = { player.radio(v.id, v.title, v.channel, name) },
                trailing = {
                    IconButton(onClick = { vm.addRec(id, v) }) {
                        Icon(Icons.Filled.AddCircleOutline, stringResource(R.string.recs_add), tint = P.accent)
                    }
                },
            )
        }
    }
}

// ── Cola ───────────────────────────────────────────────────────────────────

@Composable
private fun QueueScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val queue = player.queue
    Column {
        Header(stringResource(R.string.queue), onBack = { vm.back() })
        if (queue.isEmpty()) {
            Text(stringResource(R.string.queue_empty), Modifier.padding(20.dp), color = P.textSecondary)
            return
        }
        val listState = rememberLazyListState()
        val drag = rememberReorder(listState, queue, queue.size) { from, to -> player.move(from, to) }
        // Como en el iPhone: portadas, lo que ya sonó más tenue, y se ordena
        // dejando presionada una canción.
        LazyColumn(state = listState) {
            item(key = "queue-hint") {
                Text(
                    stringResource(R.string.drag_hint),
                    Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
                    color = P.textSecondary,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            items(drag.order(), key = { Reorder.key(it) }) { i ->
                val e = queue[i]
                val current = i == player.now.index
                ReorderableItem(drag.lazy, key = Reorder.key(i)) { dragging ->
                    DragRow(
                        title = e.title,
                        subtitle = e.artist,
                        cover = e.artwork ?: laterCover(vm, e.mediaId),
                        dragging = dragging,
                        current = current,
                        faded = i < player.now.index,
                        modifier = dragOnLongPress(drag, i).clickable { player.jumpTo(i) },
                    ) {
                        if (current) Equalizer(player.now.playing, modifier = Modifier.padding(horizontal = 8.dp))
                        IconButton(onClick = { player.removeAt(i) }, enabled = !current) {
                            Icon(Icons.Filled.Close, stringResource(R.string.remove), tint = if (current) Color.Transparent else P.textSecondary)
                        }
                    }
                }
            }
        }
    }
}

/**
 * Portada de una canción de la cola cuyo video se supo después de ponerla a
 * sonar (la playlist abierta se resuelve en segundo plano). El id es
 * `playlist#posición#canción` (ver `toMediaItem`).
 */
private fun laterCover(vm: SurcoViewModel, mediaId: String): android.net.Uri? {
    val parts = mediaId.split('#')
    if (parts.size < 3) return null
    val open = vm.openPlaylist?.takeIf { it.id == parts[0] } ?: return null
    return videoCover(parts[1].toIntOrNull()?.let { open.videos.getOrNull(it) })
}

/** Fila de una lista que se ordena arrastrando (cola, mover canciones). */
@Composable
private fun DragRow(
    title: String,
    subtitle: String,
    cover: android.net.Uri?,
    dragging: Boolean,
    modifier: Modifier,
    current: Boolean = false,
    faded: Boolean = false,
    trailing: @Composable () -> Unit,
) {
    val shape = RoundedCornerShape(minOf(P.corner, 14.dp))
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp)
            .clip(shape)
            .background(if (dragging) P.raised else Color.Transparent)
            .then(modifier)
            .alpha(if (faded && !dragging) 0.5f else 1f)
            .padding(start = 12.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(cover, 44.dp, corner = if (P.radius == 0.dp) 0.dp else 8.dp)
        if (!P.plain) Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(title, color = if (current) P.accent else P.text, fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(subtitle, color = P.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        trailing()
    }
}
