package io.github.devmathiux.surco.ui

import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlayedSong
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.playback.thumbnail
import io.github.devmathiux.surco.playback.toMediaItem
import io.github.devmathiux.surco.playback.videoMediaItem
import java.time.LocalTime

@Composable
internal fun HomeScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val home = vm.home
    val homeLabel = stringResource(R.string.nav_home)
    Box(Modifier.fillMaxSize()) {
        AccentHalo(strength = 0.10f)
        LazyColumn(contentPadding = PaddingValues(bottom = 16.dp)) {
            item {
                Header(greeting(), big = true) {
                    IconButton(onClick = { vm.show(Screen.Settings(Screen.Home)) }) {
                        Icon(Icons.Filled.Settings, stringResource(R.string.settings), tint = P.textSecondary)
                    }
                }
            }
            item { SearchPill { vm.show(Screen.Search) } }
            if (home == null) {
                item {
                    Box(Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = P.accent) }
                }
                return@LazyColumn
            }
            val empty = home.recentPlaylists.isEmpty() && home.recentSongs.isEmpty() && vm.playlists.isEmpty()
            if (empty) {
                item { Text(stringResource(R.string.home_empty), Modifier.padding(20.dp), color = P.textSecondary) }
            }
            if (home.recentSongs.isNotEmpty()) {
                item { SectionTitle(stringResource(R.string.home_recent_songs)) }
                playedRows(home.recentSongs.take(RECENT_ROWS), "recientes", homeLabel, vm, player, boxed = true)
            }
            // Mixes armados a partir de lo último que sonó.
            val seeds = home.recentSongs.filter { it.youtubeId != null }.distinctBy { it.youtubeId }.take(MIXES)
            if (seeds.isNotEmpty()) {
                item { SectionTitle(stringResource(R.string.home_recs)) }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(seeds, key = { it.youtubeId!! }) { s -> MixTile(s, player) }
                    }
                }
            }
            val tiles = home.recentPlaylists.ifEmpty { vm.playlists.take(8) }
            if (tiles.isNotEmpty()) {
                item { SectionTitle(stringResource(R.string.home_recent_playlists)) }
                item {
                    LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(tiles, key = { it.id }) { p -> PlaylistTile(p) { vm.show(Screen.Playlist(p.id, Screen.Home)) } }
                    }
                }
            }
            if (home.topSongs.isNotEmpty()) {
                item {
                    SectionTitle(stringResource(R.string.home_top)) {
                        TextButton(onClick = { player.play(home.topSongs.mediaItems("top"), 0, from = homeLabel) }) {
                            Icon(Icons.Filled.PlayArrow, null, tint = P.accent)
                            Text(stringResource(R.string.play_all), color = P.accent)
                        }
                    }
                }
                playedRows(home.topSongs.take(5), "top", homeLabel, vm, player, boxed = false)
            }
        }
    }
}

/** Barra de búsqueda del inicio: abre la pestaña Buscar. */
@Composable
private fun SearchPill(onClick: () -> Unit) {
    val p = P
    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 28.dp)
    Row(
        Modifier
            .padding(horizontal = 20.dp, vertical = 6.dp)
            .fillMaxWidth()
            .card(p, shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Search, null, tint = p.textSecondary)
        Spacer(Modifier.width(12.dp))
        Text(stringResource(R.string.home_search_hint), color = p.textSecondary, fontSize = 16.sp)
    }
}

/** Número sorteado al abrir la app: la frase queda fija mientras está abierta. */
private val greetingPick = kotlin.random.Random.nextInt(0, 1000)

/** Frase al azar de la franja: mañana 6-12, tarde 12-19, noche 19-24, madrugada 0-6. */
@Composable
private fun greeting(): String {
    val h = LocalTime.now().hour
    val list = stringArrayResource(
        when (h) {
            in 6..11 -> R.array.greetings_morning
            in 12..18 -> R.array.greetings_afternoon
            in 19..23 -> R.array.greetings_night
            else -> R.array.greetings_late
        },
    )
    return list[greetingPick % list.size]
}

private fun List<PlayedSong>.mediaItems(key: String) = mapIndexed { i, p -> p.song.toMediaItem(null, i, p.youtubeId, list = key) }

private fun LazyListScope.playedRows(
    songs: List<PlayedSong>,
    key: String,
    from: String,
    vm: SurcoViewModel,
    player: PlayerConnection,
    boxed: Boolean,
) {
    itemsIndexed(songs, key = { i, _ -> "$key$i" }) { i, p ->
        val items = songs.mediaItems(key)
        val current = player.now.mediaId == items[i].mediaId
        SongRow(
            title = p.song.title,
            subtitle = p.song.artists.joinToString(", "),
            cover = videoCover(p.youtubeId),
            current = current,
            playing = current && player.now.playing,
            boxed = boxed,
            showPlay = boxed,
            onClick = { player.play(items, i, from = from) },
            menu = { dismiss ->
                SongMenuItems(
                    p.song, vm, dismiss,
                    onPlayNext = { player.enqueue(items[i], true) },
                    onEnqueue = { player.enqueue(items[i], false) },
                    onRadio = p.youtubeId?.let { v -> { player.radio(v, p.song.title, p.song.artists.firstOrNull()) } },
                )
            },
        )
    }
}

/** Una radio de canciones parecidas a una que sonó hace poco. */
@Composable
private fun MixTile(seed: PlayedSong, player: PlayerConnection) {
    val p = P
    val video = seed.youtubeId ?: return
    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 14.dp)
    Box(
        Modifier
            .width(140.dp)
            .aspectRatio(1f)
            .clip(shape)
            .background(p.raised)
            .clickable { player.radio(video, seed.song.title, seed.song.artists.firstOrNull()) },
    ) {
        if (!p.plain) {
            AsyncImage(model = thumbnail(video), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().then(Thumb))
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.75f)))))
        }
        Box(
            Modifier.align(Alignment.Center).size(40.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.45f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Filled.PlayArrow, stringResource(R.string.play), tint = Color.White)
        }
        Text(
            stringResource(R.string.mix_of, seed.song.title),
            Modifier.align(Alignment.BottomStart).padding(10.dp),
            color = if (p.plain) p.text else Color.White,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@Composable
private fun PlaylistTile(p: PlaylistSummary, onClick: () -> Unit) {
    Column(Modifier.width(140.dp).clickable(onClick = onClick)) {
        PlaylistCover(p, 140.dp)
        Spacer(Modifier.height(10.dp))
        Text(p.name, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold, maxLines = 1, color = P.text)
        Text(pluralStringResource(R.plurals.songs, p.trackCount.toInt(), p.trackCount.toInt()), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
    }
}

private const val RECENT_ROWS = 4
private const val MIXES = 6
