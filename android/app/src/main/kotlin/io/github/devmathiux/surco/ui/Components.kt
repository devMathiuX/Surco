package io.github.devmathiux.surco.ui

import android.net.Uri
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.playback.thumbnail

/** Portada (miniatura del video) o un cuadrado con una nota si no hay. */
@Composable
fun Cover(uri: Uri?, size: Dp, modifier: Modifier = Modifier) {
    if (P.plain) return
    val shape = RoundedCornerShape(minOf(P.radius, size / 6))
    Box(
        modifier.size(size).clip(shape).background(P.raised),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Filled.MusicNote, null, tint = P.textSecondary, modifier = Modifier.size(size / 2.4f))
        if (uri != null) {
            AsyncImage(model = uri, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size))
        }
    }
}

fun videoCover(id: String?): Uri? = id?.let(::thumbnail)

/** Una fila de canción con portada y menú (⋮, o tocando largo). */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SongRow(
    title: String,
    subtitle: String,
    cover: Uri?,
    current: Boolean,
    onClick: () -> Unit,
    menu: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    Row(
        Modifier
            .fillMaxWidth()
            .combinedClickable(onClick = onClick, onLongClick = { if (menu != null) open = true })
            .padding(start = 16.dp, top = 6.dp, bottom = 6.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(cover, 44.dp)
        if (!P.plain) Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                title,
                color = if (current) P.accent else P.text,
                fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(subtitle, color = P.textSecondary, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (menu != null) {
            Box {
                IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.more), tint = P.textSecondary) }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) { menu { open = false } }
            }
        }
    }
}

/**
 * Menú de una canción: favoritas, cola, agregar a una playlist y (en una
 * playlist propia) sacarla.
 */
@Composable
fun SongMenuItems(
    song: Song,
    vm: SurcoViewModel,
    dismiss: () -> Unit,
    onPlayNext: (() -> Unit)?,
    onEnqueue: (() -> Unit)?,
    onRemove: (() -> Unit)? = null,
) {
    var choosing by remember { mutableStateOf(false) }
    DropdownMenuItem(text = { Text(stringResource(R.string.favorites) + " ♥") }, onClick = { vm.toggleFavorite(song); dismiss() })
    onPlayNext?.let { DropdownMenuItem(text = { Text(stringResource(R.string.play_next)) }, onClick = { it(); dismiss() }) }
    onEnqueue?.let { DropdownMenuItem(text = { Text(stringResource(R.string.add_queue)) }, onClick = { it(); dismiss() }) }
    DropdownMenuItem(text = { Text(stringResource(R.string.add_to)) }, onClick = { choosing = true })
    onRemove?.let { DropdownMenuItem(text = { Text(stringResource(R.string.remove_from_playlist)) }, onClick = { it(); dismiss() }) }
    if (choosing) {
        AddToDialog(vm.ownPlaylists(), onPick = { vm.addTo(it, song) }, onNew = { vm.createPlaylist(it, song) }, onClose = { choosing = false; dismiss() })
    }
}

@Composable
fun AddToDialog(
    playlists: List<PlaylistSummary>,
    onPick: (PlaylistSummary) -> Unit,
    onNew: (String) -> Unit,
    onClose: () -> Unit,
) {
    var naming by remember { mutableStateOf(false) }
    if (naming) {
        NameDialog(stringResource(R.string.new_playlist), "", stringResource(R.string.create), onDone = { onNew(it); onClose() }, onClose = onClose)
        return
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.add_to)) },
        text = {
            LazyColumn {
                item {
                    Row(
                        Modifier.fillMaxWidth().combinedClickableCompat { naming = true }.padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Filled.Add, null, tint = P.accent)
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.new_playlist), color = P.accent)
                    }
                }
                items(playlists, key = { it.id }) { p ->
                    Text(
                        p.name,
                        Modifier.fillMaxWidth().combinedClickableCompat { onPick(p); onClose() }.padding(vertical = 10.dp),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@OptIn(ExperimentalFoundationApi::class)
private fun Modifier.combinedClickableCompat(onClick: () -> Unit) = this.combinedClickable(onClick = onClick)

/** Pide un nombre (playlist nueva o cambiar el nombre). */
@Composable
fun NameDialog(title: String, initial: String, confirm: String, onDone: (String) -> Unit, onClose: () -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        text = {
            OutlinedTextField(name, { name = it }, singleLine = true, label = { Text(stringResource(R.string.playlist_name)) })
        },
        confirmButton = {
            TextButton(onClick = { onDone(name); onClose() }, enabled = name.isNotBlank()) { Text(confirm) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 8.dp),
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
        color = P.text,
    )
}

fun formatMs(ms: Long): String {
    val s = ms / 1000
    return "%d:%02d".format(s / 60, s % 60)
}
