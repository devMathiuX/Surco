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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.Artist
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.core.Video
import io.github.devmathiux.surco.playback.videoMediaItem

@Composable
internal fun SearchScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val focus = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    LaunchedEffect(Unit) { if (vm.query.isEmpty()) runCatching { focus.requestFocus() } }
    Column(Modifier.fillMaxSize()) {
        SearchField(vm, focus, onBack = { vm.back() }, onDone = { focusManager.clearFocus() })
        if (vm.query.isNotBlank()) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                item { FilterChip(stringResource(R.string.filter_all), vm.filter == SearchFilter.All) { vm.filter = SearchFilter.All } }
                item { FilterChip(stringResource(R.string.filter_songs), vm.filter == SearchFilter.Songs) { vm.filter = SearchFilter.Songs } }
                item { FilterChip(stringResource(R.string.filter_artists), vm.filter == SearchFilter.Artists) { vm.filter = SearchFilter.Artists } }
            }
        }
        if (vm.searching) LinearProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 20.dp), color = P.accent, trackColor = P.raised)
        val items = remember(vm.results) { vm.results.map { videoMediaItem(it.id, it.title, it.channel) } }
        val best = remember(vm.results, vm.artists, vm.query) { bestArtist(vm.query, vm.artists) }
        LazyColumn(contentPadding = PaddingValues(bottom = 12.dp)) {
            if (vm.query.isBlank() || (vm.results.isEmpty() && vm.suggestions.isNotEmpty())) {
                items(vm.suggestions) { s ->
                    Row(
                        Modifier.fillMaxWidth().clickable { vm.search(s) }.padding(horizontal = 20.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Filled.Search, null, tint = P.textSecondary, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(14.dp))
                        Text(s, color = P.text)
                    }
                }
            }
            when (vm.filter) {
                SearchFilter.All -> {
                    if (best != null || vm.results.isNotEmpty()) {
                        item { SectionTitle(stringResource(R.string.best_result)) }
                        item {
                            if (best != null) {
                                ArtistCard(best, onOpen = { vm.search(best.name); vm.filter = SearchFilter.Songs }) {
                                    vm.results.firstOrNull()?.let { v -> player.radio(v.id, v.title, v.channel, FROM_SEARCH) }
                                }
                            } else {
                                val v = vm.results.first()
                                VideoCard(v) { player.radio(v.id, v.title, v.channel, FROM_SEARCH) }
                            }
                        }
                    }
                    if (vm.results.isNotEmpty()) item { SectionTitle(stringResource(R.string.songs_found)) }
                    songs(vm, player, items, if (best == null) 1 else 0)
                }
                SearchFilter.Songs -> songs(vm, player, items, 0)
                SearchFilter.Artists -> items(vm.artists, key = { it.id }) { a ->
                    ArtistRow(a) { vm.search(a.name); vm.filter = SearchFilter.Songs }
                }
            }
        }
    }
}

/** Campo de búsqueda redondeado, con volver y borrar. */
@Composable
private fun SearchField(vm: SurcoViewModel, focus: FocusRequester, onBack: () -> Unit, onDone: () -> Unit) {
    val p = P
    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 16.dp)
    Row(
        Modifier
            .padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 4.dp)
            .fillMaxWidth()
            .card(p, shape)
            .padding(horizontal = 4.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back), tint = p.textSecondary) }
        Box(Modifier.weight(1f).padding(vertical = 14.dp)) {
            if (vm.query.isEmpty()) Text(stringResource(R.string.search_hint), color = p.textSecondary, fontSize = 17.sp)
            BasicTextField(
                value = vm.query,
                onValueChange = vm::search,
                singleLine = true,
                textStyle = TextStyle(color = p.text, fontSize = 17.sp),
                cursorBrush = SolidColor(p.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onDone() }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus),
            )
        }
        if (vm.query.isNotEmpty()) {
            IconButton(onClick = { vm.search("") }) { Icon(Icons.Filled.Close, null, tint = p.textSecondary) }
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.songs(
    vm: SurcoViewModel,
    player: PlayerConnection,
    items: List<androidx.media3.common.MediaItem>,
    skip: Int,
) {
    val shown = vm.results.drop(skip)
    itemsIndexed(shown, key = { i, v -> "${i + skip}-${v.id}" }) { j, v ->
        val i = j + skip
        val current = player.now.mediaId == items[i].mediaId
        SongRow(
            title = v.title,
            subtitle = listOfNotNull(v.channel, v.durationSecs?.let { formatMs(it.toLong() * 1000) }).joinToString(" • "),
            cover = videoCover(v.id),
            current = current,
            playing = current && player.now.playing,
            // Suena esta y después parecidas, no el resto de la búsqueda.
            onClick = { player.radio(v.id, v.title, v.channel, FROM_SEARCH) },
            menu = { dismiss ->
                val song = Song(v.title, listOfNotNull(v.channel), null, (v.durationSecs ?: 0u) * 1000u, null, null)
                SongMenuItems(song, vm, dismiss, onPlayNext = { player.enqueue(items[i], true) }, onEnqueue = { player.enqueue(items[i], false) })
            },
        )
    }
}

/** El artista que se buscó, si el primero coincide con lo escrito. */
private fun bestArtist(query: String, artists: List<Artist>): Artist? {
    val q = norm(query)
    if (q.isEmpty()) return null
    return artists.firstOrNull()?.takeIf { a ->
        val n = norm(a.name.removeSuffix(" - Topic"))
        n == q || (q.length >= 4 && n.startsWith(q))
    }
}

private fun norm(s: String) = java.text.Normalizer.normalize(s.lowercase(), java.text.Normalizer.Form.NFD)
    .replace(Regex("\\p{M}"), "")
    .replace(Regex("[^a-z0-9]+"), " ")
    .trim()

@Composable
private fun Initial(name: String, size: Int) {
    val p = P
    Box(
        Modifier.size(size.dp).clip(CircleShape).background(androidx.compose.ui.graphics.Brush.linearGradient(listOf(p.accent, p.accent2))),
        contentAlignment = Alignment.Center,
    ) {
        Text(name.take(1).uppercase(), color = p.onAccent, fontWeight = FontWeight.Bold, fontSize = (size / 2.4).sp)
    }
}

@Composable
private fun ArtistCard(a: Artist, onOpen: () -> Unit, onPlay: () -> Unit) {
    val p = P
    Row(
        Modifier
            .padding(horizontal = 20.dp)
            .fillMaxWidth()
            .glow(p, RoundedCornerShape(p.corner), 10.dp)
            .card(p)
            .clickable(onClick = onOpen)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Initial(a.name, 72)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(a.name, color = p.text, fontWeight = FontWeight.SemiBold, fontSize = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                listOfNotNull(stringResource(R.string.artist), a.followers?.let { stringResource(R.string.subscribers, compactCount(it.toLong())) }).joinToString(" • "),
                color = p.textSecondary,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        RoundPlay(onPlay)
    }
}

@Composable
private fun VideoCard(v: Video, onPlay: () -> Unit) {
    val p = P
    Row(
        Modifier
            .padding(horizontal = 20.dp)
            .fillMaxWidth()
            .glow(p, RoundedCornerShape(p.corner), 10.dp)
            .card(p)
            .clickable(onClick = onPlay)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(videoCover(v.id), 72.dp, corner = if (p.radius == 0.dp) 0.dp else 12.dp)
        if (!p.plain) Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(v.title, color = p.text, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            v.channel?.let { Text(it, color = p.textSecondary, style = MaterialTheme.typography.bodyMedium, maxLines = 1) }
        }
        RoundPlay(onPlay)
    }
}

@Composable
private fun RoundPlay(onClick: () -> Unit) {
    val p = P
    Box(
        Modifier.size(48.dp).clip(CircleShape).background(p.text.copy(alpha = 0.9f)).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Filled.PlayArrow, stringResource(R.string.play), tint = p.background)
    }
}

@Composable
private fun ArtistRow(a: Artist, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Initial(a.name, 52)
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(a.name, color = P.text, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            a.followers?.let {
                Text(stringResource(R.string.subscribers, compactCount(it.toLong())), color = P.textSecondary, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
