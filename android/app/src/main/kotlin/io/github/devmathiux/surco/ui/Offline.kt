package io.github.devmathiux.surco.ui

import android.text.format.Formatter
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.DownloadDone
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Storage
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.PlaylistDetail
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.playback.DownloadWait
import io.github.devmathiux.surco.playback.Downloads
import io.github.devmathiux.surco.playback.downloadKey

/** Bytes por milisegundo de audio (128 kb/s), para estimar cuánto va a ocupar. */
private const val BYTES_PER_MS = 16L

/** Duración que se supone para las canciones que no la traen. */
private const val USUAL_MS = 210_000L

/** El video de una canción; si se supo recién al descargarla, ese. */
internal fun downloadVideo(song: Song, known: String?): String? = known ?: Downloads.videos[song.downloadKey()]

/** Avance de la descarga de una canción (1 = descargada), o null si no hay nada que mostrar. */
internal fun downloadMark(song: Song, video: String?): Float? =
    if (video != null && video in Downloads.done) 1f else Downloads.active[song.downloadKey()]

/** Tilde de descargada, o el círculo de cuánto va. */
@Composable
internal fun DownloadMark(progress: Float, size: Dp) {
    if (progress >= 1f) {
        Icon(Icons.Filled.DownloadDone, stringResource(R.string.download_ready), tint = P.accent, modifier = Modifier.size(size))
    } else {
        CircularProgressIndicator(progress = { progress }, modifier = Modifier.size(size), color = P.accent, trackColor = P.border, strokeWidth = 2.dp)
    }
}

/** En la biblioteca: si la playlist está descargada o cuánto va. */
@Composable
internal fun PlaylistDownloadMark(id: String) {
    val count = Downloads.counts[id] ?: return
    if (count.total == 0 || (count.done == 0 && !count.busy)) return
    Spacer(Modifier.width(12.dp))
    DownloadMark(if (count.busy) count.done.toFloat() / count.total else 1f, 20.dp)
}

/** Descargar la playlist para escucharla sin conexión, y cómo va. */
@Composable
internal fun OfflineBar(vm: SurcoViewModel, detail: PlaylistDetail) {
    val p = P
    val ctx = LocalContext.current
    var removing by remember(detail.id) { mutableStateOf(false) }
    val pinned = detail.id in Downloads.pinned
    val count = Downloads.counts[detail.id]?.takeIf { pinned }
    val estimate = remember(detail) {
        detail.songs.sumOf { it.durationMs.toLong().takeIf { ms -> ms > 0 } ?: USUAL_MS } * BYTES_PER_MS
    }
    val failed = count != null && !count.busy && !count.complete
    Row(
        Modifier
            .padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 8.dp)
            .fillMaxWidth()
            .card(p, RoundedCornerShape(if (p.radius == 0.dp) 0.dp else 12.dp))
            .then(
                when {
                    !pinned -> Modifier.clickable { vm.download(detail.id) }
                    failed -> Modifier.clickable { vm.retryDownloads() }
                    else -> Modifier
                },
            )
            .padding(start = 14.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
            when {
                !pinned -> Icon(Icons.Filled.Download, null, tint = p.accent)
                count == null -> CircularProgressIndicator(Modifier.size(22.dp), color = p.accent, strokeWidth = 2.5.dp)
                count.busy -> DownloadMark(count.done.toFloat() / count.total, 22.dp)
                failed -> Icon(Icons.Filled.ErrorOutline, null, tint = p.textSecondary)
                else -> Icon(Icons.Filled.DownloadDone, null, tint = p.accent)
            }
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
            Text(
                when {
                    !pinned -> stringResource(R.string.download_offer)
                    count == null || count.busy ->
                        stringResource(R.string.download_progress, count?.done ?: 0, count?.total ?: detail.songs.size)
                    failed -> stringResource(R.string.download_partial, count.done, count.total)
                    else -> stringResource(R.string.download_ready)
                },
                color = p.text,
                fontWeight = FontWeight.SemiBold,
                fontSize = 15.sp,
            )
            val detailText = when {
                !pinned -> stringResource(R.string.download_offer_hint, Formatter.formatShortFileSize(ctx, estimate))
                count == null -> null
                count.busy -> when (Downloads.waiting) {
                    DownloadWait.Wifi -> stringResource(R.string.download_wait_wifi_hint)
                    DownloadWait.Network -> stringResource(R.string.download_wait_network)
                    DownloadWait.Space -> stringResource(R.string.download_wait_space)
                    DownloadWait.Blocked -> stringResource(R.string.download_wait_blocked)
                    null -> count.bytes.takeIf { it > 0 }?.let { Formatter.formatShortFileSize(ctx, it) }
                }
                failed -> stringResource(R.string.download_retry_hint)
                else -> Formatter.formatShortFileSize(ctx, count.bytes)
            }
            detailText?.let { Text(it, color = p.textSecondary, style = MaterialTheme.typography.bodySmall) }
        }
        if (pinned) {
            IconButton(onClick = { removing = true }) {
                Icon(
                    if (count?.busy != false) Icons.Filled.Close else Icons.Filled.Delete,
                    stringResource(R.string.download_remove),
                    tint = p.textSecondary,
                )
            }
        } else {
            TextButton(onClick = { vm.download(detail.id) }) { Text(stringResource(R.string.download_button), color = p.accent) }
        }
    }
    if (removing) {
        ConfirmRemove(stringResource(R.string.download_remove_confirm, detail.name), { vm.removeDownload(detail.id) }) { removing = false }
    }
}

@Composable
private fun ConfirmRemove(text: String, onConfirm: () -> Unit, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        text = { Text(text, color = P.text) },
        confirmButton = { TextButton(onClick = { onClose(); onConfirm() }) { Text(stringResource(R.string.remove), color = P.accent) } },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel), color = P.accent) } },
    )
}

/** Ajustes › Descargas. */
@Composable
internal fun DownloadSettings(vm: SurcoViewModel) {
    var removing by remember { mutableStateOf(false) }
    Column {
        SettingRow(
            Icons.Filled.Wifi,
            stringResource(R.string.download_wifi_only),
            stringResource(R.string.download_wifi_only_hint),
            onClick = { vm.toggleWifiOnly() },
        ) {
            Switch(
                checked = Downloads.wifiOnly,
                onCheckedChange = { vm.toggleWifiOnly() },
                colors = SwitchDefaults.colors(
                    checkedTrackColor = P.accent,
                    checkedThumbColor = P.onAccent,
                    uncheckedTrackColor = P.raised,
                    uncheckedThumbColor = P.textSecondary,
                    uncheckedBorderColor = P.border,
                ),
            )
        }
        val used = Downloads.done.values.sum()
        val any = Downloads.pinned.isNotEmpty() || used > 0
        SettingRow(
            Icons.Filled.Storage,
            stringResource(R.string.download_space),
            Formatter.formatShortFileSize(LocalContext.current, used),
            onClick = { if (any) removing = true },
        ) {
            if (any) Text(stringResource(R.string.download_remove_all), color = P.accent)
        }
    }
    if (removing) {
        ConfirmRemove(stringResource(R.string.download_remove_all_confirm), { vm.removeAllDownloads() }) { removing = false }
    }
}
