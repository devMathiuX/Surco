package io.github.devmathiux.surco.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Search
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core.Resolved
import io.github.devmathiux.surco.core.Song
import io.github.devmathiux.surco.core.Video

/**
 * Elegir el video de una canción (como el selector de la PC): los
 * candidatos de YouTube, con el elegido marcado, y un campo para buscar con
 * otras palabras o pegar un link. Sirve también para las que Surco no
 * encontró.
 */
@Composable
fun ChangeVideoDialog(song: Song, vm: SurcoViewModel, player: PlayerConnection, onClose: () -> Unit) {
    var options by remember(song) { mutableStateOf<Resolved?>(null) }
    var failed by remember(song) { mutableStateOf(false) }
    var query by remember(song) { mutableStateOf(vm.manualQuery(song)) }
    var searching by remember(song) { mutableStateOf(false) }
    var found by remember(song) { mutableStateOf<List<Video>?>(null) }
    var searchError by remember(song) { mutableStateOf<String?>(null) }
    var searchRun by remember(song) { mutableStateOf(0) }
    LaunchedEffect(song) {
        vm.videoOptions(song).fold({ options = it }, { failed = true })
    }
    LaunchedEffect(searchRun) {
        if (searchRun == 0) return@LaunchedEffect
        searching = true
        searchError = null
        vm.findVideos(song, query.trim()).fold(
            { found = it },
            { found = null; searchError = vm.errorText(it) },
        )
        searching = false
    }
    val notFound = stringResource(R.string.pick_nothing)
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = {
            Column {
                Text(stringResource(R.string.change_video), color = P.text)
                Text(
                    "${song.title} · ${song.artists.joinToString(", ")}",
                    color = P.textSecondary,
                    style = MaterialTheme.typography.bodySmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
        text = {
            val o = options
            val chosenId = o?.youtubeId
            val list: List<Video> = found ?: o?.candidates.orEmpty()
            LazyColumn {
                item {
                    OutlinedTextField(
                        value = query,
                        onValueChange = { query = it },
                        singleLine = true,
                        placeholder = { Text(stringResource(R.string.pick_placeholder)) },
                        trailingIcon = {
                            IconButton(onClick = { if (query.isNotBlank()) searchRun++ }, enabled = !searching) {
                                Icon(Icons.Filled.Search, stringResource(R.string.search_action), tint = P.textSecondary)
                            }
                        },
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { if (query.isNotBlank()) searchRun++ }),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedTextColor = P.text,
                            unfocusedTextColor = P.text,
                            focusedBorderColor = P.accent,
                            unfocusedBorderColor = P.border,
                            cursorColor = P.accent,
                            focusedPlaceholderColor = P.textSecondary,
                            unfocusedPlaceholderColor = P.textSecondary,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(Modifier.height(8.dp))
                    val status = when {
                        searching -> stringResource(R.string.pick_searching)
                        searchError != null -> searchError
                        found?.isEmpty() == true -> notFound
                        found != null -> null
                        o == null && !failed -> stringResource(R.string.change_video_loading)
                        list.isEmpty() -> stringResource(R.string.pick_not_found)
                        else -> stringResource(R.string.change_video_hint)
                    }
                    if (status != null) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (searching || (o == null && !failed && found == null)) {
                                CircularProgressIndicator(color = P.accent, modifier = Modifier.padding(end = 10.dp).width(18.dp).height(18.dp), strokeWidth = 2.dp)
                            }
                            Text(status, color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
                        }
                        Spacer(Modifier.height(8.dp))
                    }
                }
                items(list, key = { it.id }) { v ->
                    val chosen = v.id == chosenId
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clickable {
                                if (v.id != chosenId) vm.useVideo(song, v, player)
                                onClose()
                            }
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                v.title,
                                color = if (chosen) P.accent else P.text,
                                fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                listOfNotNull(
                                    v.channel ?: stringResource(R.string.unknown_channel),
                                    v.durationSecs?.let { formatMs(it.toLong() * 1000) },
                                ).joinToString(" · "),
                                color = P.textSecondary,
                                style = MaterialTheme.typography.bodySmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (chosen) Icon(Icons.Filled.Check, null, tint = P.accent)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Temporizador para dormir: pausar en unos minutos o al terminar la canción. */
@Composable
fun SleepDialog(player: PlayerConnection, onPicked: (String) -> Unit, onClose: () -> Unit) {
    val active = player.sleepAt > 0 || player.sleepEnd
    val ctx = androidx.compose.ui.platform.LocalContext.current
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = {
            Column {
                Text(stringResource(R.string.sleep_timer), color = P.text)
                sleepLabel(player)?.let { Text(it, color = P.accent, style = MaterialTheme.typography.bodySmall) }
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                for (m in SLEEP_MINUTES) {
                    Option(stringResource(R.string.sleep_minutes, m)) {
                        player.setSleep(m, false)
                        onPicked(io.github.devmathiux.surco.Lang.resources(ctx).getString(R.string.sleep_set, m))
                        onClose()
                    }
                }
                Option(stringResource(R.string.sleep_end_of_song), selected = player.sleepEnd) {
                    player.setSleep(0, true)
                    onPicked(io.github.devmathiux.surco.Lang.resources(ctx).getString(R.string.sleep_set_end))
                    onClose()
                }
                if (active) {
                    Option(stringResource(R.string.sleep_off)) {
                        player.setSleep(0, false)
                        onClose()
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun Option(label: String, selected: Boolean = false, onClick: () -> Unit) {
    Box(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 12.dp)) {
        Text(label, color = if (selected) P.accent else P.text)
    }
}

/** "Se pausa en 23 min", o null sin temporizador. */
@Composable
fun sleepLabel(player: PlayerConnection): String? = when {
    player.sleepEnd -> stringResource(R.string.sleep_left_end)
    player.sleepAt > 0 -> {
        // Se recalcula con cada tic de la posición (cada medio segundo).
        @Suppress("UNUSED_VARIABLE") val tick = player.position
        val left = ((player.sleepAt - System.currentTimeMillis()) / 60_000.0).let { kotlin.math.ceil(it).toInt() }.coerceAtLeast(1)
        stringResource(R.string.sleep_left, left)
    }
    else -> null
}

private val SLEEP_MINUTES = listOf(15, 30, 45, 60, 90)
