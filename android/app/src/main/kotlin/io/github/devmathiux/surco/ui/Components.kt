package io.github.devmathiux.surco.ui

import android.net.Uri
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.PlayArrow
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlaylistSummary
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.playback.thumbnail

// ── Superficies ────────────────────────────────────────────────────────────

/** Tarjeta: fondo un poco más claro, borde fino y esquinas del tema. */
fun Modifier.card(p: Palette, shape: Shape = RoundedCornerShape(p.corner)): Modifier =
    this
        .clip(shape)
        .background(p.card, shape)
        .border(if (p.id == "brutal") 2.dp else 1.dp, p.border, shape)

/** Brillo del acento alrededor de un elemento (solo en temas oscuros). */
fun Modifier.glow(p: Palette, shape: Shape, radius: Dp = 18.dp, color: Color = p.accent): Modifier =
    if (p.glow) this.shadow(radius, shape, clip = false, ambientColor = color, spotColor = color) else this

/** Encabezado de una pantalla: volver, título, subtítulo y acciones. */
@Composable
fun Header(
    title: String,
    subtitle: String? = null,
    onBack: (() -> Unit)? = null,
    big: Boolean = false,
    actions: @Composable () -> Unit = {},
) {
    Row(
        Modifier.fillMaxWidth().padding(start = if (onBack != null) 4.dp else 20.dp, end = 8.dp, top = 12.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onBack != null) {
            IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back), tint = P.text) }
        }
        Column(Modifier.weight(1f)) {
            Text(
                title,
                fontSize = if (big) 28.sp else 22.sp,
                fontWeight = FontWeight.Bold,
                color = P.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            subtitle?.let { Text(it, color = P.textSecondary, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        actions()
    }
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier, action: (@Composable () -> Unit)? = null) {
    Row(modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, top = 22.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), fontSize = 19.sp, fontWeight = FontWeight.SemiBold, color = P.text)
        action?.invoke()
    }
}

/** Botón principal: píldora del color de acento, con brillo. */
@Composable
fun PillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    icon: ImageVector? = null,
    busy: Boolean = false,
) {
    val p = P
    val shape = if (p.radius == 0.dp) RoundedCornerShape(0.dp) else CircleShape
    Row(
        modifier
            .then(if (enabled) Modifier.glow(p, shape, 14.dp) else Modifier)
            .clip(shape)
            .background(if (enabled) p.accent else p.raised, shape)
            .clickable(enabled = enabled && !busy, onClick = onClick)
            .padding(horizontal = 22.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        val content = if (enabled) p.onAccent else p.textSecondary
        if (busy) {
            androidx.compose.material3.CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = content)
        } else {
            icon?.let {
                Icon(it, null, tint = content, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(text, color = content, fontWeight = FontWeight.SemiBold)
        }
    }
}

/** Botón secundario: píldora con borde del acento. */
@Composable
fun OutlinePill(text: String, onClick: () -> Unit, icon: ImageVector? = null, modifier: Modifier = Modifier) {
    val p = P
    val shape = if (p.radius == 0.dp) RoundedCornerShape(0.dp) else CircleShape
    Row(
        modifier
            .clip(shape)
            .border(1.5.dp, p.accent.copy(alpha = 0.8f), shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon?.let {
            Icon(it, null, tint = p.accent, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp))
        }
        Text(text, color = p.accent, fontWeight = FontWeight.SemiBold)
    }
}

/** Filtro tipo píldora (Todo, Canciones…). */
@Composable
fun FilterChip(text: String, selected: Boolean, onClick: () -> Unit) {
    val p = P
    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 12.dp)
    Box(
        Modifier
            .then(if (selected) Modifier.glow(p, shape, 10.dp) else Modifier)
            .clip(shape)
            .background(if (selected) p.accent.copy(alpha = if (p.dark) 0.55f else 0.9f) else Color.Transparent, shape)
            .border(1.dp, if (selected) p.accent else p.border.copy(alpha = 1f), shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 9.dp),
    ) {
        Text(text, color = if (selected) (if (p.dark) p.text else p.onAccent) else p.text, fontWeight = FontWeight.Medium)
    }
}

// ── Portadas ───────────────────────────────────────────────────────────────

/** Portada (miniatura del video) o un cuadrado con una nota si no hay. */
@Composable
fun Cover(uri: Uri?, size: Dp, modifier: Modifier = Modifier, corner: Dp? = null) {
    if (P.plain) return
    val shape = RoundedCornerShape(corner ?: minOf(P.corner, size / 5))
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

/** Portada de una playlist: favoritas con corazón, si no un mosaico de sus canciones. */
@Composable
fun PlaylistCover(p: PlaylistSummary, size: Dp) {
    val palette = P
    val shape = RoundedCornerShape(minOf(palette.corner, size / 5))
    if (p.id == SurcoViewModel.FAV_ID) {
        Box(
            Modifier.size(size).clip(shape).background(
                if (palette.plain) Brush.linearGradient(listOf(palette.raised, palette.raised))
                else Brush.linearGradient(listOf(Color(0xFFFFB3C7), Color(0xFFF7D6E0), Color(0xFFFF9AB0))),
            ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Filled.Favorite, null, tint = if (palette.plain) palette.accent else Color(0xFFE5304F), modifier = Modifier.size(size / 2))
        }
        return
    }
    val covers = p.covers
    Box(Modifier.size(size).clip(shape).background(palette.raised), contentAlignment = Alignment.Center) {
        when {
            palette.plain || covers.isEmpty() ->
                Icon(Icons.AutoMirrored.Filled.QueueMusic, null, tint = palette.accent, modifier = Modifier.size(size / 2))
            covers.size < 4 ->
                AsyncImage(model = thumbnail(covers[0]), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size))
            else -> Column {
                for (r in 0..1) {
                    Row {
                        for (c in 0..1) {
                            AsyncImage(
                                model = thumbnail(covers[r * 2 + c]),
                                contentDescription = null,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(size / 2),
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Barras que se mueven: la canción que suena. */
@Composable
fun Equalizer(playing: Boolean, color: Color = P.accent, modifier: Modifier = Modifier) {
    val t = rememberInfiniteTransition(label = "eq")
    val phase by t.animateFloat(0f, 1f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "eq-phase")
    Canvas(modifier.size(22.dp, 18.dp)) {
        val bars = 5
        val gap = size.width / (bars * 2 - 1)
        for (i in 0 until bars) {
            val base = floatArrayOf(0.45f, 0.8f, 1f, 0.65f, 0.4f)[i]
            val k = if (playing) (0.35f + 0.65f * ((base + phase * (if (i % 2 == 0) 1f else -1f) + 1f) % 1f)) else base * 0.6f
            val h = size.height * k
            drawRoundRect(
                color,
                topLeft = Offset(i * gap * 2, (size.height - h) / 2),
                size = Size(gap, h),
                cornerRadius = CornerRadius(gap / 2),
            )
        }
    }
}

// ── Canciones ──────────────────────────────────────────────────────────────

/**
 * Una fila de canción con portada y menú (⋮, o tocando largo). `boxed`
 * la dibuja como tarjeta (inicio).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SongRow(
    title: String,
    subtitle: String,
    cover: Uri?,
    current: Boolean,
    onClick: () -> Unit,
    playing: Boolean = false,
    boxed: Boolean = false,
    showPlay: Boolean = false,
    menu: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    val p = P
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (boxed) Modifier.padding(horizontal = 16.dp, vertical = 4.dp).card(p) else Modifier)
            .combinedClickable(onClick = onClick, onLongClick = { if (menu != null) open = true })
            .padding(start = if (boxed) 10.dp else 20.dp, top = 8.dp, bottom = 8.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(cover, 52.dp, corner = if (p.radius == 0.dp) 0.dp else 10.dp)
        if (!p.plain) Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(
                title,
                color = if (current) p.accent else p.text,
                fontWeight = FontWeight.SemiBold,
                fontSize = 16.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(subtitle, color = p.textSecondary, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (current) {
            Equalizer(playing, modifier = Modifier.padding(horizontal = 8.dp))
        } else if (showPlay) {
            Icon(Icons.Filled.PlayArrow, null, tint = p.textSecondary, modifier = Modifier.padding(horizontal = 8.dp))
        }
        if (menu != null) {
            Box {
                IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.more), tint = p.textSecondary) }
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
    onRadio: (() -> Unit)? = null,
) {
    var choosing by remember { mutableStateOf(false) }
    DropdownMenuItem(text = { Text(stringResource(R.string.favorites) + " ♥") }, onClick = { vm.toggleFavorite(song); dismiss() })
    onPlayNext?.let { DropdownMenuItem(text = { Text(stringResource(R.string.play_next)) }, onClick = { it(); dismiss() }) }
    onEnqueue?.let { DropdownMenuItem(text = { Text(stringResource(R.string.add_queue)) }, onClick = { it(); dismiss() }) }
    onRadio?.let { DropdownMenuItem(text = { Text(stringResource(R.string.start_radio)) }, onClick = { it(); dismiss() }) }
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
        containerColor = P.panel,
        title = { Text(stringResource(R.string.add_to), color = P.text) },
        text = {
            LazyColumn {
                item {
                    Row(
                        Modifier.fillMaxWidth().clickable { naming = true }.padding(vertical = 10.dp),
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
                        Modifier.fillMaxWidth().clickable { onPick(p); onClose() }.padding(vertical = 10.dp),
                        color = P.text,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Pide un nombre (playlist nueva o cambiar el nombre). */
@Composable
fun NameDialog(title: String, initial: String, confirm: String, onDone: (String) -> Unit, onClose: () -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = { Text(title, color = P.text) },
        text = {
            OutlinedTextField(name, { name = it }, singleLine = true, label = { Text(stringResource(R.string.playlist_name)) })
        },
        confirmButton = {
            TextButton(onClick = { onDone(name); onClose() }, enabled = name.isNotBlank()) { Text(confirm) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Fondo de pantalla con un brillo suave del acento arriba (temas oscuros). */
@Composable
fun AccentHalo(modifier: Modifier = Modifier, strength: Float = 0.18f) {
    val p = P
    if (!p.glow) return
    Canvas(modifier.fillMaxSize()) {
        drawRect(
            Brush.radialGradient(
                listOf(p.accent.copy(alpha = strength), Color.Transparent),
                center = Offset(size.width * 0.5f, size.height * 0.28f),
                radius = size.width * 0.85f,
            ),
        )
    }
}

fun formatMs(ms: Long): String {
    val s = ms / 1000
    return "%d:%02d".format(s / 60, s % 60)
}

/** "51.500" → "51,5 k". */
fun compactCount(n: Long): String = when {
    n >= 1_000_000 -> "%.1f M".format(n / 1_000_000.0).replace(".0 ", " ")
    n >= 1_000 -> "%.1f k".format(n / 1_000.0).replace(".0 ", " ")
    else -> n.toString()
}

val NoPadding = PaddingValues(0.dp)
