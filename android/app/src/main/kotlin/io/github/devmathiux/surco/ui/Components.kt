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
import androidx.compose.foundation.basicMarquee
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
import androidx.compose.foundation.shape.CornerBasedShape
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
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.isSpecified
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.effects.vibrancy
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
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
import kotlin.math.roundToInt

// ── Superficies ────────────────────────────────────────────────────────────

/** Tarjeta: fondo un poco más claro, borde fino y esquinas del tema. */
fun Modifier.card(p: Palette, shape: Shape = RoundedCornerShape(p.corner)): Modifier =
    if (p.glassy) {
        glass(p, shape)
    } else {
        this
            .clip(shape)
            .background(p.card, shape)
            .border(if (p.id == "brutal") 2.dp else 1.dp, p.border, shape)
    }

/**
 * Vidrio tipo Liquid Glass (Vidrio y Brillo), con la librería Backdrop: el
 * fondo se ve a través apenas desenfocado, con más color (vibrancy) y
 * refractado en los bordes como una lente, más un brillo en el contorno.
 * La refracción necesita Android 13; el desenfoque, Android 12. Antes de
 * eso queda solo el velo y el brillo del borde.
 */
fun Modifier.glass(p: Palette, shape: Shape, tint: Color = Color.Unspecified): Modifier = composed {
    val backdrop = LocalGlass.current
    if (backdrop == null) {
        Modifier.clip(shape).background(p.card, shape).border(1.dp, p.border, shape)
    } else {
        Modifier
            .drawBackdrop(
                backdrop = backdrop,
                shape = { shape },
                effects = {
                    vibrancy()
                    blur(3.dp.toPx())
                    // La lente solo sabe de esquinas redondeadas (con otra
                    // forma, como la barra de abajo, la librería tira error).
                    if (shape is CornerBasedShape) lens(14.dp.toPx(), 28.dp.toPx())
                },
                onDrawSurface = {
                    drawRect(p.card)
                    if (tint.isSpecified) drawRect(tint.copy(alpha = 0.6f))
                },
            )
            .clip(shape)
    }
}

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
            if (big) {
                FittingTitle(title)
            } else {
                Text(
                    title,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold,
                    color = P.text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            subtitle?.let { Text(it, color = P.textSecondary, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        actions()
    }
}

/**
 * Título grande (el saludo del inicio): hasta dos renglones y, si igual no
 * entra, achica la letra de a poco (28 sp a 20 sp) en vez de cortarlo.
 */
@Composable
private fun FittingTitle(title: String) {
    var size by remember(title) { mutableStateOf(28f) }
    var ready by remember(title) { mutableStateOf(false) }
    Text(
        title,
        fontSize = size.sp,
        lineHeight = (size + 4).sp,
        fontWeight = FontWeight.Bold,
        color = P.text,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.drawWithContent { if (ready) drawContent() },
        onTextLayout = {
            if (it.hasVisualOverflow && size > 20f) size -= 2f else ready = true
        },
    )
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
            AsyncImage(model = uri, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size).then(Thumb))
        }
    }
}

fun videoCover(id: String?): Uri? = id?.let(::thumbnail)

/**
 * Las miniaturas de YouTube (hqdefault) son 4:3 con el video 16:9 adentro y
 * franjas negras arriba y abajo: recortadas en cuadrado hay que acercarlas
 * para que no se vean las franjas.
 */
val Thumb: Modifier = Modifier.graphicsLayer(scaleX = THUMB_ZOOM, scaleY = THUMB_ZOOM)
private const val THUMB_ZOOM = 1.34f

/**
 * Texto de una línea que, si no entra, se desliza para mostrarse entero
 * (como en la PC). Solo para la canción que está sonando: en las listas,
 * con [on] en false, queda cortado.
 */
fun Modifier.slide(on: Boolean = true): Modifier = if (!on) this else this.basicMarquee(
    iterations = Int.MAX_VALUE,
    initialDelayMillis = 1_500,
    repeatDelayMillis = 2_000,
    velocity = 30.dp,
)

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
                AsyncImage(model = thumbnail(covers[0]), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size).then(Thumb))
            else -> Column {
                for (r in 0..1) {
                    Row {
                        for (c in 0..1) {
                            AsyncImage(
                                model = thumbnail(covers[r * 2 + c]),
                                contentDescription = null,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(size / 2).clipToBounds().then(Thumb),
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
    /** Avance de la descarga (1 = descargada), o null si no se descarga. */
    download: Float? = null,
    menu: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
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
        if (!p.plain) Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(
                title,
                Modifier.slide(current),
                color = if (current) p.accent else p.text,
                fontWeight = FontWeight.SemiBold,
                fontSize = 16.sp,
                maxLines = 1,
                overflow = if (current) TextOverflow.Clip else TextOverflow.Ellipsis,
            )
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (download != null) {
                    DownloadMark(download, 14.dp)
                    Spacer(Modifier.width(6.dp))
                }
                Text(
                    subtitle,
                    Modifier.slide(current),
                    color = p.textSecondary,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                    overflow = if (current) TextOverflow.Clip else TextOverflow.Ellipsis,
                )
            }
        }
        if (current) {
            Equalizer(playing, modifier = Modifier.padding(horizontal = 8.dp))
        } else if (showPlay) {
            Icon(Icons.Filled.PlayArrow, null, tint = p.textSecondary, modifier = Modifier.padding(horizontal = 8.dp))
        }
        trailing?.invoke()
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
    /** Con el reproductor, ofrece cambiar el video (canciones de playlists). */
    player: PlayerConnection? = null,
) {
    var choosing by remember { mutableStateOf(false) }
    var changing by remember { mutableStateOf(false) }
    DropdownMenuItem(text = { Text(stringResource(R.string.favorites) + " ♥") }, onClick = { vm.toggleFavorite(song); dismiss() })
    onPlayNext?.let { DropdownMenuItem(text = { Text(stringResource(R.string.play_next)) }, onClick = { it(); dismiss() }) }
    onEnqueue?.let { DropdownMenuItem(text = { Text(stringResource(R.string.add_queue)) }, onClick = { it(); dismiss() }) }
    onRadio?.let { DropdownMenuItem(text = { Text(stringResource(R.string.start_radio)) }, onClick = { it(); dismiss() }) }
    DropdownMenuItem(text = { Text(stringResource(R.string.add_to)) }, onClick = { choosing = true })
    if (player != null) DropdownMenuItem(text = { Text(stringResource(R.string.change_video)) }, onClick = { changing = true })
    onRemove?.let { DropdownMenuItem(text = { Text(stringResource(R.string.remove_from_playlist)) }, onClick = { it(); dismiss() }) }
    if (choosing) {
        AddToDialog(vm.ownPlaylists(), onPick = { vm.addTo(it, song) }, onNew = { vm.createPlaylist(it, song) }, onClose = { choosing = false; dismiss() }, has = vm.playlistsWith(song))
    }
    if (changing && player != null) {
        ChangeVideoDialog(song, vm, player, onClose = { changing = false; dismiss() })
    }
}

@Composable
fun AddToDialog(
    playlists: List<PlaylistSummary>,
    onPick: (PlaylistSummary) -> Unit,
    onNew: (String) -> Unit,
    onClose: () -> Unit,
    /** Las que ya tienen la canción: se muestran, pero no se pueden elegir. */
    has: Set<String> = emptySet(),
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
                    if (p.id in has) {
                        Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(p.name, Modifier.weight(1f), color = P.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Spacer(Modifier.width(8.dp))
                            Text(stringResource(R.string.already_there), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
                        }
                    } else {
                        Text(
                            p.name,
                            Modifier.fillMaxWidth().clickable { onPick(p); onClose() }.padding(vertical = 10.dp),
                            color = P.text,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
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

/**
 * El vinilo del reproductor (con la etiqueta del color de acento y la S
 * de dos semicírculos) girando mientras suena; en pausa queda quieto donde
 * estaba.
 */
@Composable
fun Vinyl(spinning: Boolean, modifier: Modifier = Modifier) {
    val p = P
    val angle = remember { androidx.compose.animation.core.Animatable(0f) }
    androidx.compose.runtime.LaunchedEffect(spinning) {
        while (spinning) {
            val start = angle.value % 360f
            angle.snapTo(start)
            angle.animateTo(start + 360f, tween(VINYL_TURN_MS, easing = androidx.compose.animation.core.LinearEasing))
        }
    }
    Canvas(modifier.graphicsLayer { rotationZ = angle.value }) {
        val r = size.minDimension / 2
        val c = center
        drawCircle(Color(0xFF0B0B0B), r, c)
        drawCircle(Color(0xFF2A2A2A), r, c, style = androidx.compose.ui.graphics.drawscope.Stroke(r * 0.012f))
        // Surcos.
        for (k in 0 until 7) {
            val gr = r * (0.48f + k * 0.07f)
            drawCircle(Color.White.copy(alpha = if (k % 2 == 0) 0.07f else 0.04f), gr, c, style = androidx.compose.ui.graphics.drawscope.Stroke(r * 0.008f))
        }
        // Brillo que gira con el disco (así se nota que da vueltas).
        drawArc(
            Color.White.copy(alpha = 0.10f),
            startAngle = -60f,
            sweepAngle = 40f,
            useCenter = true,
            topLeft = Offset(c.x - r * 0.95f, c.y - r * 0.95f),
            size = Size(r * 1.9f, r * 1.9f),
        )
        // Etiqueta y S.
        val label = r * 0.36f
        drawCircle(p.accent, label, c)
        val s = label * 0.42f
        val stroke = androidx.compose.ui.graphics.drawscope.Stroke(label * 0.16f, cap = androidx.compose.ui.graphics.StrokeCap.Round)
        drawArc(p.onAccent, 90f, 180f, false, Offset(c.x - s / 2, c.y - s), Size(s, s), style = stroke)
        drawArc(p.onAccent, -90f, 180f, false, Offset(c.x - s / 2, c.y), Size(s, s), style = stroke)
        drawCircle(Color(0xFF0B0B0B), label * 0.08f, c)
    }
}

private const val VINYL_TURN_MS = 1_800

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

/**
 * El logo de Surco (`R.drawable.logo`) con las líneas azules pintadas del
 * acento: el azul oscuro pasa a ser [accent] y el celeste el acento aclarado
 * (sin degradado si [flat]). El relleno negro queda igual. Es la misma cuenta
 * que el iPhone (`tintedLogo`); la PC lo dibuja en vectorial (`icons.rs`, `Logo`).
 */
@Composable
fun SurcoLogo(modifier: Modifier = Modifier) {
    val p = P
    val res = androidx.compose.ui.platform.LocalContext.current.resources
    val bitmap = remember(p.accent, p.plain) {
        val opts = android.graphics.BitmapFactory.Options().apply { inScaled = false; inMutable = true }
        val bmp = android.graphics.BitmapFactory.decodeResource(res, io.github.devmathiux.surco.R.drawable.logo, opts)
        tintLogo(bmp, p.accent, p.plain)
        bmp.asImageBitmap()
    }
    androidx.compose.foundation.Image(bitmap, contentDescription = null, modifier = modifier)
}

private fun tintLogo(bmp: android.graphics.Bitmap, accent: Color, flat: Boolean) {
    val w = bmp.width
    val h = bmp.height
    val px = IntArray(w * h)
    bmp.getPixels(px, 0, w, 0, 0, w, h)
    val fill = floatArrayOf(13f, 17f, 26f)
    val a = floatArrayOf(accent.red * 255f, accent.green * 255f, accent.blue * 255f)
    val light = FloatArray(3) { a[it] + (255f - a[it]) * 0.35f }
    for (i in px.indices) {
        val c = px[i]
        val alpha = c ushr 24
        if (alpha == 0) continue
        // getPixels da colores sin premultiplicar.
        val r = (c shr 16) and 0xFF
        val g = (c shr 8) and 0xFF
        val b = c and 0xFF
        // Cuánto de línea tiene el píxel (las líneas tienen azul >= 221).
        val t = ((b - 26f) / 195f).coerceIn(0f, 1f)
        if (t < 0.02f) continue
        val lineR = fill[0] + (r - fill[0]) / t
        val lineG = fill[1] + (g - fill[1]) / t
        // El borde (casi sin rojo) es el acento puro; las líneas del disco y
        // el brazo van del acento (verde 107) al acento aclarado (verde 178).
        val u = if (flat || lineR < 20f) 0f else ((lineG - 107f) / 71f).coerceIn(0f, 1f)
        var out = alpha shl 24
        for (k in 0 until 3) {
            val shade = a[k] + (light[k] - a[k]) * u
            val v = (fill[k] + t * (shade - fill[k])).roundToInt().coerceIn(0, 255)
            out = out or (v shl (16 - 8 * k))
        }
        px[i] = out
    }
    bmp.setPixels(px, 0, w, 0, 0, w, h)
}
