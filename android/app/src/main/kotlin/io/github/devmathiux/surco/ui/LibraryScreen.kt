package io.github.devmathiux.surco.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.playback.toMediaItem

/** `source` de las playlists creadas en Surco (crates/mobile/src/library.rs). */
private const val OWN_SOURCE_NAME = "propia"

private enum class LibraryTab { Playlists, Imported, Favorites }

@Composable
internal fun LibraryScreen(vm: SurcoViewModel, player: PlayerConnection, initialLink: String?) {
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var creating by remember { mutableStateOf(false) }
    val current = LibraryTab.entries[tab]
    // Favoritas primero, después el orden de la biblioteca.
    val lists = remember(vm.playlists) { vm.playlists.sortedBy { if (vm.isFavoritesPlaylist(it.id)) 0 else 1 } }
    LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
        item {
            Header(stringResource(R.string.nav_library), big = true) {
                IconButton(onClick = { vm.show(Screen.Settings(Screen.Library)) }) {
                    Icon(Icons.Filled.Settings, stringResource(R.string.settings), tint = P.textSecondary)
                }
            }
        }
        item {
            Tabs(
                listOf(R.string.tab_playlists, R.string.tab_imported, R.string.tab_favorites).map { stringResource(it) },
                tab,
            ) { tab = it }
        }
        when (current) {
            LibraryTab.Playlists -> {
                item { ImportCard(vm, initialLink) }
                item { SectionTitle(stringResource(R.string.your_playlists)) }
                item {
                    OutlinePill(
                        stringResource(R.string.new_playlist),
                        onClick = { creating = true },
                        icon = Icons.Filled.Add,
                        modifier = Modifier.padding(start = 20.dp, bottom = 8.dp),
                    )
                }
                if (lists.isEmpty()) {
                    item { Text(stringResource(R.string.library_empty), Modifier.padding(20.dp), color = P.textSecondary) }
                }
                items(lists, key = { it.id }) { p -> PlaylistRow(p) { vm.show(Screen.Playlist(p.id, Screen.Library)) } }
                item { SectionTitle(stringResource(R.string.tip_title)) }
                item { Tip(stringResource(R.string.tip_text)) }
            }
            LibraryTab.Imported -> {
                val imported = lists.filter { it.source != OWN_SOURCE_NAME && !vm.isFavoritesPlaylist(it.id) }
                if (imported.isEmpty()) {
                    item { Text(stringResource(R.string.imported_empty), Modifier.padding(20.dp), color = P.textSecondary) }
                }
                items(imported, key = { it.id }) { p -> PlaylistRow(p) { vm.show(Screen.Playlist(p.id, Screen.Library)) } }
            }
            LibraryTab.Favorites -> {
                val fav = vm.favorites
                if (fav == null || fav.songs.isEmpty()) {
                    item { Text(stringResource(R.string.favorites_empty), Modifier.padding(20.dp), color = P.textSecondary) }
                } else {
                    val items = fav.songs.mapIndexed { i, s -> s.toMediaItem(fav.id, i, fav.videos.getOrNull(i)) }
                    item {
                        Row(Modifier.padding(horizontal = 20.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(pluralStringResource(R.plurals.songs, fav.songs.size, fav.songs.size), color = P.textSecondary, modifier = Modifier.weight(1f))
                            PillButton(stringResource(R.string.play_all), onClick = { player.play(items, 0, from = fav.name) }, icon = Icons.Filled.PlayArrow)
                        }
                    }
                    itemsIndexed(fav.songs) { i, song ->
                        val playing = player.now.mediaId == items[i].mediaId
                        SongRow(
                            title = song.title,
                            subtitle = song.artists.joinToString(", "),
                            cover = videoCover(fav.videos.getOrNull(i)),
                            current = playing,
                            playing = playing && player.now.playing,
                            onClick = { player.play(items, i, from = fav.name) },
                            menu = { dismiss ->
                                SongMenuItems(song, vm, dismiss, onPlayNext = { player.enqueue(items[i], true) }, onEnqueue = { player.enqueue(items[i], false) })
                            },
                        )
                    }
                }
            }
        }
    }
    if (creating) {
        NameDialog(stringResource(R.string.new_playlist), "", stringResource(R.string.create), onDone = { vm.createPlaylist(it) }, onClose = { creating = false })
    }
}

/** Pestañas con subrayado del acento. */
@Composable
private fun Tabs(labels: List<String>, selected: Int, onSelect: (Int) -> Unit) {
    val p = P
    Column(Modifier.fillMaxWidth().padding(top = 4.dp)) {
        Row(Modifier.padding(horizontal = 12.dp)) {
            labels.forEachIndexed { i, label ->
                val on = i == selected
                Column(
                    Modifier.clickable { onSelect(i) }.padding(horizontal = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        label,
                        Modifier.padding(vertical = 10.dp),
                        color = if (on) p.accent else p.textSecondary,
                        fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium,
                        fontSize = 16.sp,
                    )
                    Box(
                        Modifier
                            .width(if (on) 56.dp else 0.dp)
                            .height(3.dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(if (on) p.accent else Color.Transparent),
                    )
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(p.border))
    }
}

@Composable
private fun ImportCard(vm: SurcoViewModel, initialLink: String?) {
    var link by rememberSaveable { mutableStateOf(initialLink.orEmpty()) }
    val clipboard = LocalClipboardManager.current
    val p = P
    Column(
        Modifier
            .padding(start = 20.dp, end = 20.dp, top = 18.dp)
            .fillMaxWidth()
            .card(p)
            .padding(18.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.import_title), color = p.text, fontWeight = FontWeight.SemiBold, fontSize = 18.sp)
                Text(stringResource(R.string.import_subtitle), color = p.textSecondary, style = MaterialTheme.typography.bodyMedium)
            }
            SpotifyMark()
            Spacer(Modifier.width(8.dp))
            YouTubeMark()
        }
        Spacer(Modifier.height(14.dp))
        val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 10.dp)
        Row(
            Modifier.fillMaxWidth().clip(shape).border(1.dp, p.border, shape).padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).padding(vertical = 14.dp)) {
                if (link.isEmpty()) Text(stringResource(R.string.import_hint), color = p.textSecondary)
                BasicTextField(
                    value = link,
                    onValueChange = { link = it },
                    singleLine = true,
                    textStyle = TextStyle(color = p.text, fontSize = 16.sp),
                    cursorBrush = SolidColor(p.accent),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { vm.import(link); link = "" }),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            IconButton(onClick = { clipboard.getText()?.text?.let { link = it.trim() } }) {
                Icon(Icons.Filled.ContentPaste, stringResource(R.string.paste), tint = p.textSecondary)
            }
        }
        Spacer(Modifier.height(14.dp))
        PillButton(
            stringResource(R.string.import_button),
            onClick = { vm.import(link); link = "" },
            enabled = link.isNotBlank(),
            busy = vm.importing,
        )
    }
}

/** El círculo verde con las tres ondas, dibujado (sin el logo de la marca). */
@Composable
private fun SpotifyMark() {
    Canvas(Modifier.size(30.dp)) {
        drawCircle(Color(0xFF1DB954))
        val w = size.width
        for ((i, k) in listOf(0.30f, 0.47f, 0.63f).withIndex()) {
            val half = w * (0.27f - i * 0.04f)
            drawArc(
                Color.Black,
                startAngle = 200f,
                sweepAngle = 140f,
                useCenter = false,
                topLeft = Offset(w / 2 - half, w * k - half * 0.35f),
                size = androidx.compose.ui.geometry.Size(half * 2, half * 1.2f),
                style = Stroke(width = w * (0.085f - i * 0.012f), cap = StrokeCap.Round),
            )
        }
    }
}

/** Rectángulo rojo redondeado con el triángulo blanco. */
@Composable
private fun YouTubeMark() {
    Canvas(Modifier.size(width = 32.dp, height = 24.dp)) {
        drawRoundRect(Color(0xFFFF0000), cornerRadius = androidx.compose.ui.geometry.CornerRadius(size.height * 0.28f))
        val w = size.width
        val h = size.height
        val path = androidx.compose.ui.graphics.Path().apply {
            moveTo(w * 0.40f, h * 0.30f)
            lineTo(w * 0.66f, h * 0.50f)
            lineTo(w * 0.40f, h * 0.70f)
            close()
        }
        drawPath(path, Color.White)
    }
}

@Composable
private fun PlaylistRow(p: PlaylistSummary, onOpen: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onOpen)
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PlaylistCover(p, 60.dp)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(p.name, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = P.text)
            val count = pluralStringResource(R.plurals.songs, p.trackCount.toInt(), p.trackCount.toInt())
            val source = sourceName(p.source)
            Text(listOfNotNull(count, source).joinToString(" • "), color = P.textSecondary, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/** De dónde vino una playlist, para mostrar. */
@Composable
private fun sourceName(source: String): String? = when (source) {
    OWN_SOURCE_NAME, "" -> null
    "csv" -> "CSV"
    "YouTube", "youtube" -> "YouTube"
    else -> "Spotify"
}

@Composable
private fun Tip(text: String) {
    val p = P
    Row(
        Modifier.padding(horizontal = 20.dp).fillMaxWidth().card(p).padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(p.raised), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Link, null, tint = p.textSecondary, modifier = Modifier.size(20.dp))
        }
        Spacer(Modifier.width(12.dp))
        Text(text, color = p.textSecondary, style = MaterialTheme.typography.bodyMedium)
    }
}
