package io.github.devmathiux.surco.ui

import android.content.Intent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.Player
import io.github.devmathiux.surco.R

@Composable
internal fun PlayerScreen(vm: SurcoViewModel, player: PlayerConnection) {
    val now = player.now
    val p = P
    var menu by remember { mutableStateOf(vm.demoMenu) }
    var changing by remember { mutableStateOf(false) }
    var sleeping by remember { mutableStateOf(false) }
    val ctx = LocalContext.current
    Box(Modifier.fillMaxSize()) {
        AccentHalo(strength = 0.22f)
        Column(Modifier.fillMaxSize().padding(horizontal = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { vm.back() }) { Icon(Icons.Filled.KeyboardArrowDown, stringResource(R.string.back), tint = p.text, modifier = Modifier.size(30.dp)) }
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(stringResource(R.string.now_playing), color = p.text, fontWeight = FontWeight.SemiBold, fontSize = 18.sp)
                    sleepLabel(player)?.let {
                        Text(it, color = p.accent, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                    }
                    sourceLabel(player.source)?.let {
                        Text(
                            stringResource(R.string.playing_from, it),
                            color = p.textSecondary,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            textAlign = TextAlign.Center,
                        )
                    }
                }
                IconButton(onClick = { sleeping = true }) {
                    val on = player.sleepAt > 0 || player.sleepEnd
                    Icon(Icons.Filled.Bedtime, stringResource(R.string.sleep_timer), tint = if (on) p.accent else p.text)
                }
                IconButton(onClick = { vm.show(Screen.Queue((vm.screen as Screen.Player).from)) }) {
                    Icon(Icons.AutoMirrored.Filled.QueueMusic, stringResource(R.string.queue), tint = p.text)
                }
            }
            Spacer(Modifier.weight(0.4f))
            BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                val side = minOf(maxWidth, 340.dp)
                if (p.plain) {
                    // Minimal no tiene portadas: el vinilo gira mientras suena.
                    Vinyl(now.playing, Modifier.size(side * 0.85f))
                } else {
                    val shape = RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 20.dp)
                    Box(Modifier.size(side).glow(p, shape, 36.dp)) {
                        Cover(now.artwork, side, corner = if (p.radius == 0.dp) 0.dp else 20.dp)
                    }
                }
            }
            Spacer(Modifier.weight(0.4f))
            Spacer(Modifier.height(28.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(now.title, Modifier.slide(), fontSize = 24.sp, fontWeight = FontWeight.Bold, color = p.text, maxLines = 1)
                    Spacer(Modifier.height(4.dp))
                    Text(now.artist, Modifier.slide(), color = p.accent, fontSize = 16.sp, maxLines = 1)
                }
                now.song?.let { song ->
                    IconButton(onClick = { vm.toggleFavorite(song) }) {
                        Icon(
                            if (vm.currentFavorite) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                            stringResource(if (vm.currentFavorite) R.string.remove_favorite else R.string.add_favorite),
                            tint = if (vm.currentFavorite) p.accent else p.text,
                            modifier = Modifier.size(28.dp),
                        )
                    }
                    // Mismo menú que en las listas: cola, "Agregar a", cambiar el video y
                    // (si suena desde una playlist propia) sacarla de ahí.
                    Box {
                        IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.more), tint = p.text, modifier = Modifier.size(28.dp)) }
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            val from = player.sourceId
                            SongMenuItems(
                                song, vm, { menu = false },
                                onPlayNext = { player.enqueueCurrent(true) },
                                onEnqueue = { player.enqueueCurrent(false) },
                                onRemove = from?.let { id -> { vm.removeSongFrom(id, player.source, song) } },
                                player = if (now.fromSong) player else null,
                            )
                        }
                    }
                    if (now.fromSong) {
                        IconButton(onClick = { changing = true }) { Icon(Icons.Filled.SwapHoriz, stringResource(R.string.change_video), tint = p.text) }
                    }
                }
                videoIdOf(now)?.let { id ->
                    IconButton(onClick = {
                        val send = Intent(Intent.ACTION_SEND).setType("text/plain")
                            .putExtra(Intent.EXTRA_TEXT, "${now.title} — https://youtu.be/$id")
                        ctx.startActivity(Intent.createChooser(send, null))
                    }) { Icon(Icons.Filled.Share, stringResource(R.string.share), tint = p.text) }
                }
            }
            Spacer(Modifier.height(18.dp))
            var dragging by remember { mutableStateOf(false) }
            var dragValue by remember { mutableFloatStateOf(0f) }
            val duration = player.duration.coerceAtLeast(1)
            WaveSeek(
                seed = now.mediaId.orEmpty(),
                progress = if (dragging) dragValue else (player.position.toFloat() / duration).coerceIn(0f, 1f),
                onDrag = { dragging = true; dragValue = it },
                onDone = { player.seek((dragValue * duration).toLong()); dragging = false },
            )
            Row(Modifier.fillMaxWidth().padding(top = 6.dp)) {
                Text(formatMs(if (dragging) (dragValue * duration).toLong() else player.position), color = p.textSecondary, style = MaterialTheme.typography.bodySmall)
                Spacer(Modifier.weight(1f))
                Text(formatMs(player.duration), color = p.textSecondary, style = MaterialTheme.typography.bodySmall)
            }
            Row(
                Modifier.fillMaxWidth().padding(vertical = 22.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = { player.toggleShuffle() }) {
                    Icon(Icons.Filled.Shuffle, stringResource(R.string.shuffle), tint = if (now.shuffle) p.accent else p.text)
                }
                IconButton(onClick = { player.previous() }) {
                    Icon(Icons.Filled.SkipPrevious, stringResource(R.string.previous), tint = p.text, modifier = Modifier.size(38.dp))
                }
                PlayPause(now, player, 80)
                IconButton(onClick = { player.next() }, enabled = now.hasNext) {
                    Icon(Icons.Filled.SkipNext, stringResource(R.string.next), tint = if (now.hasNext) p.text else p.textSecondary, modifier = Modifier.size(38.dp))
                }
                IconButton(onClick = { player.cycleRepeat() }) {
                    Icon(
                        if (now.repeat == Player.REPEAT_MODE_ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
                        stringResource(R.string.repeat),
                        tint = if (now.repeat == Player.REPEAT_MODE_OFF) p.text else p.accent,
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
        }
    }
    val song = now.song
    if (changing && song != null) {
        ChangeVideoDialog(song, vm, player, onClose = { changing = false })
    }
    if (sleeping) {
        SleepDialog(player, onPicked = { vm.say(it) }, onClose = { sleeping = false })
    }
}

/** "Búsqueda", "Radio" o el nombre de la playlist. */
@Composable
private fun sourceLabel(source: String?): String? = when (source) {
    null -> null
    FROM_SEARCH -> stringResource(R.string.from_search)
    FROM_RADIO -> stringResource(R.string.from_radio)
    else -> source
}

/** El video de lo que suena, sacado de la miniatura (i.ytimg.com/vi/ID/...). */
private fun videoIdOf(now: NowPlaying): String? =
    now.artwork?.pathSegments?.let { s -> s.getOrNull(s.indexOf("vi") + 1) }?.takeIf { it.length == 11 }

/**
 * Barra de progreso con forma de onda: barras de alturas fijas por canción
 * (no es el audio real), lo ya escuchado con el degradé del acento.
 */
@Composable
private fun WaveSeek(seed: String, progress: Float, onDrag: (Float) -> Unit, onDone: () -> Unit) {
    val p = P
    val drag by rememberUpdatedState(onDrag)
    val done by rememberUpdatedState(onDone)
    val heights = remember(seed) {
        val r = java.util.Random(seed.hashCode().toLong())
        FloatArray(BARS) { i ->
            // Más alto en el medio, con ruido.
            val shape = 0.45f + 0.55f * kotlin.math.sin(Math.PI * i / BARS).toFloat()
            (0.25f + 0.75f * r.nextFloat()) * shape
        }
    }
    Canvas(
        Modifier
            .fillMaxWidth()
            .height(44.dp)
            .pointerInput(Unit) {
                detectTapGestures { o ->
                    drag((o.x / size.width).coerceIn(0f, 1f))
                    done()
                }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragEnd = { done() },
                    onDragCancel = { done() },
                ) { change, _ -> drag((change.position.x / size.width).coerceIn(0f, 1f)) }
            },
    ) {
        val w = size.width
        val h = size.height
        val step = w / BARS
        val bar = step * 0.5f
        val played = Brush.horizontalGradient(listOf(p.accent, p.accent2), startX = 0f, endX = w * progress.coerceAtLeast(0.01f))
        for (i in 0 until BARS) {
            val x = i * step
            val bh = (h * 0.9f * heights[i]).coerceAtLeast(3f)
            val top = (h - bh) / 2
            val isPlayed = x + bar / 2 <= w * progress
            if (isPlayed) {
                drawRoundRect(played, Offset(x, top), Size(bar, bh), CornerRadius(bar / 2))
            } else {
                drawRoundRect(p.textSecondary.copy(alpha = 0.35f), Offset(x, top), Size(bar, bh), CornerRadius(bar / 2))
            }
        }
        // El punto donde va.
        val cx = (w * progress).coerceIn(6.dp.toPx(), w - 6.dp.toPx())
        drawCircle(p.accent.copy(alpha = 0.35f), radius = 11.dp.toPx(), center = Offset(cx, h / 2))
        drawCircle(p.accent, radius = 7.dp.toPx(), center = Offset(cx, h / 2))
    }
}

private const val BARS = 56
