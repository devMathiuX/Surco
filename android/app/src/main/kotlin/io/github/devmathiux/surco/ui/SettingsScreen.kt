package io.github.devmathiux.surco.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.material.icons.filled.Add
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AllInclusive
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Hexagon
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.core

private val ThemeNames = mapOf(
    "dark" to R.string.theme_dark, "green" to R.string.theme_green, "light" to R.string.theme_light,
    "light-pink" to R.string.theme_light_pink, "glass" to R.string.theme_glass, "brutal" to R.string.theme_brutal,
    "glow" to R.string.theme_glow, "minimal" to R.string.theme_minimal,
)

/** Colores de acento para elegir (además de los de cada tema). */
private val Accents = listOf(
    0xFF4C7EF3, 0xFF8B7CF6, 0xFFB57BFF, 0xFFE879F9, 0xFFFF5C93, 0xFFFF6B6B,
    0xFFFF9F43, 0xFFF5C451, 0xFFB4F233, 0xFF1DB954, 0xFF2DD4BF,
).map { Color(it) }

@Composable
internal fun SettingsScreen(vm: SurcoViewModel) {
    var picking by remember { mutableStateOf(false) }
    var language by remember { mutableStateOf(false) }
    val ctx = androidx.compose.ui.platform.LocalContext.current
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        item { Header(stringResource(R.string.settings), stringResource(R.string.settings_subtitle), onBack = { vm.back() }) }
        item { Group(stringResource(R.string.theme), stringResource(R.string.theme_subtitle)) }
        Palettes.chunked(2).forEach { row ->
            item(key = row.first().id) {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 5.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    row.forEach { p ->
                        ThemeCard(p, vm.palette.id == p.id, Modifier.weight(1f)) { vm.setTheme(p.id) }
                    }
                    if (row.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
        item { Group(stringResource(R.string.more_settings)) }
        item {
            SettingRow(Icons.Filled.AllInclusive, stringResource(R.string.autoplay), stringResource(R.string.autoplay_hint), onClick = { vm.toggleAutoplay() }) {
                Switch(
                    checked = vm.autoplay,
                    onCheckedChange = { vm.toggleAutoplay() },
                    colors = SwitchDefaults.colors(
                        checkedTrackColor = P.accent,
                        checkedThumbColor = P.onAccent,
                        uncheckedTrackColor = P.raised,
                        uncheckedThumbColor = P.textSecondary,
                        uncheckedBorderColor = P.border,
                    ),
                )
            }
        }
        item {
            SettingRow(Icons.AutoMirrored.Filled.VolumeUp, stringResource(R.string.normalize), stringResource(R.string.normalize_hint), onClick = { vm.toggleNormalize() }) {
                Switch(
                    checked = vm.normalize,
                    onCheckedChange = { vm.toggleNormalize() },
                    colors = SwitchDefaults.colors(
                        checkedTrackColor = P.accent,
                        checkedThumbColor = P.onAccent,
                        uncheckedTrackColor = P.raised,
                        uncheckedThumbColor = P.textSecondary,
                        uncheckedBorderColor = P.border,
                    ),
                )
            }
        }
        item {
            // Tocar pasa al largo siguiente: No, 3, 6, 10 s.
            val steps = io.github.devmathiux.surco.playback.Mix.CROSSFADES
            val next = steps[(steps.indexOf(vm.crossfade) + 1).mod(steps.size)]
            SettingRow(Icons.Filled.Tune, stringResource(R.string.crossfade), stringResource(R.string.crossfade_hint), onClick = { vm.changeCrossfade(next) }) {
                Text(
                    if (vm.crossfade == 0) stringResource(R.string.off) else stringResource(R.string.crossfade_seconds, vm.crossfade),
                    color = if (vm.crossfade == 0) P.textSecondary else P.accent,
                )
            }
        }
        item {
            SettingRow(Icons.Filled.GraphicEq, stringResource(R.string.equalizer), stringResource(if (vm.eq.enabled) R.string.on else R.string.off), onClick = { vm.show(Screen.Equalizer(vm.screen)) }) {
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = P.textSecondary)
            }
        }
        item {
            SettingRow(Icons.Filled.Language, stringResource(R.string.language), languageName(io.github.devmathiux.surco.Lang.get(ctx)), onClick = { language = true }) {
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = P.textSecondary)
            }
        }
        item {
            SettingRow(Icons.Filled.Palette, stringResource(R.string.accent_color), null, onClick = { picking = true }) {
                Box(Modifier.size(22.dp).clip(CircleShape).background(P.accent))
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = P.textSecondary)
            }
        }
        vm.update?.let { (version, url) ->
            item {
                val ctx = androidx.compose.ui.platform.LocalContext.current
                PillButton(
                    stringResource(R.string.update_download, version),
                    onClick = { ctx.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))) },
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                )
            }
        }
        item { Group(stringResource(R.string.downloads)) }
        item { DownloadSettings(vm) }
        item { Group(stringResource(R.string.account)) }
        item { AccountSection(vm) }
        item { Group(stringResource(R.string.youtube_title)) }
        item { YoutubeSection() }
        item {
            Text(stringResource(R.string.version, vm.version()), Modifier.padding(horizontal = 20.dp, vertical = 16.dp), color = P.textSecondary)
        }
    }
    if (language) {
        LanguageDialog(
            io.github.devmathiux.surco.Lang.get(ctx),
            onPick = { code ->
                language = false
                if (code != io.github.devmathiux.surco.Lang.get(ctx)) {
                    io.github.devmathiux.surco.Lang.set(ctx, code)
                    // Rehace la pantalla con el idioma nuevo (el estado sigue en el ViewModel).
                    (ctx as? android.app.Activity)?.recreate()
                }
            },
            onClose = { language = false },
        )
    }
    if (picking) {
        AccentDialog(onPick = { vm.setAccent(it); picking = false }, onClose = { picking = false })
    }
}

@Composable
private fun Group(title: String, subtitle: String? = null) {
    Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 8.dp)) {
        Text(title, color = P.text, fontWeight = FontWeight.SemiBold, fontSize = 18.sp)
        subtitle?.let { Text(it, color = P.textSecondary, style = MaterialTheme.typography.bodyMedium) }
    }
}

/** Vista previa de un tema: sus colores en miniatura, con el nombre abajo. */
@Composable
private fun ThemeCard(p: Palette, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val current = P
    val shape = RoundedCornerShape(if (current.radius == 0.dp) 0.dp else 12.dp)
    Column(
        modifier
            .clip(shape)
            .background(p.background)
            .then(if (p.backdrop != null) Modifier.background(p.backdrop) else Modifier)
            .border(if (selected) 2.dp else 1.dp, if (selected) current.accent else current.border, shape)
            .clickable(onClick = onClick),
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(2.4f).padding(start = 12.dp, end = 12.dp, top = 12.dp)) {
            val inner = RoundedCornerShape(p.radius)
            Row(
                Modifier
                    .fillMaxSize()
                    .clip(inner)
                    .background(p.raised.copy(alpha = if (p.dark) 0.9f else 1f))
                    .border(if (p.id == "brutal") 2.dp else 1.dp, if (p.id == "brutal") p.accent else p.border, inner)
                    .padding(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(28.dp).clip(RoundedCornerShape(p.radius)).background(p.panel), contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.Hexagon, null, tint = p.accent, modifier = Modifier.size(16.dp))
                }
                Spacer(Modifier.width(8.dp))
                Column(Modifier.weight(1f)) {
                    Box(Modifier.fillMaxWidth(0.8f).height(6.dp).clip(CircleShape).background(p.textSecondary.copy(alpha = 0.5f)))
                    Spacer(Modifier.height(5.dp))
                    Box(Modifier.fillMaxWidth(0.55f).height(6.dp).clip(CircleShape).background(p.textSecondary.copy(alpha = 0.3f)))
                }
                if (!p.plain) Icon(Icons.Filled.KeyboardArrowDown, null, tint = p.accent, modifier = Modifier.size(18.dp))
            }
            if (selected) {
                Box(
                    Modifier.align(Alignment.TopEnd).padding(top = 0.dp).size(22.dp).clip(CircleShape).background(current.accent),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Filled.Check, null, tint = current.onAccent, modifier = Modifier.size(15.dp)) }
            }
        }
        Row(
            Modifier.fillMaxWidth().background(p.panel.copy(alpha = 0.85f)).padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(width = 18.dp, height = 12.dp).clip(RoundedCornerShape(3.dp)).background(p.accent))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(ThemeNames.getValue(p.id)), color = p.text, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
        }
    }
}

@Composable
internal fun SettingRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    subtitle: String?,
    onClick: () -> Unit,
    trailing: @Composable () -> Unit,
) {
    val p = P
    Row(
        Modifier
            .padding(horizontal = 16.dp, vertical = 5.dp)
            .fillMaxWidth()
            .card(p)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = p.accent, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(title, color = p.text, fontSize = 16.sp)
            subtitle?.let { Text(it, color = p.textSecondary, style = MaterialTheme.typography.bodySmall) }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) { trailing() }
    }
}

/** Nombre de un idioma en su propio idioma (así se encuentra aunque no se entienda el resto). */
@Composable
private fun languageName(code: String): String = when (code) {
    io.github.devmathiux.surco.Lang.ES -> "Español"
    io.github.devmathiux.surco.Lang.EN -> "English"
    else -> stringResource(R.string.language_system)
}

@Composable
private fun LanguageDialog(current: String, onPick: (String) -> Unit, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = { Text(stringResource(R.string.language), color = P.text) },
        text = {
            Column {
                io.github.devmathiux.surco.Lang.choices.forEach { code ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable { onPick(code) }.padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        androidx.compose.material3.RadioButton(
                            selected = code == current,
                            onClick = { onPick(code) },
                            colors = androidx.compose.material3.RadioButtonDefaults.colors(selectedColor = P.accent, unselectedColor = P.textSecondary),
                        )
                        Text(languageName(code), color = P.text)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun AccentDialog(onPick: (Color) -> Unit, onClose: () -> Unit) {
    var custom by remember { mutableStateOf(false) }
    if (custom) {
        ColorPickerDialog(P.accent, onPick = onPick, onClose = { custom = false })
        return
    }
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = { Text(stringResource(R.string.accent_color), color = P.text) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                (Accents + listOf(null)).chunked(6).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        row.forEach { c ->
                            if (c == null) {
                                // Último: abre la paleta para elegir cualquiera.
                                Box(
                                    Modifier
                                        .size(34.dp)
                                        .clip(CircleShape)
                                        .background(Brush.sweepGradient(Rainbow))
                                        .clickable { custom = true },
                                    contentAlignment = Alignment.Center,
                                ) { Icon(Icons.Filled.Add, stringResource(R.string.custom_color), tint = Color.White, modifier = Modifier.size(20.dp)) }
                            } else {
                                Box(
                                    Modifier
                                        .size(34.dp)
                                        .clip(CircleShape)
                                        .background(c)
                                        .border(if (c == P.accent) 3.dp else 0.dp, P.text, CircleShape)
                                        .clickable { onPick(c) },
                                )
                            }
                        }
                    }
                }
                Text(stringResource(R.string.accent_hint), color = P.textSecondary, style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

private val Rainbow = listOf(
    Color(0xFFFF0000), Color(0xFFFFFF00), Color(0xFF00FF00), Color(0xFF00FFFF),
    Color(0xFF0000FF), Color(0xFFFF00FF), Color(0xFFFF0000),
)

/**
 * Paleta: un cuadrado de saturación (horizontal) y brillo (vertical) y una
 * barra de tono, como el editor de color de la PC.
 */
@Composable
private fun ColorPickerDialog(initial: Color, onPick: (Color) -> Unit, onClose: () -> Unit) {
    val start = remember {
        val hsv = FloatArray(3)
        android.graphics.Color.colorToHSV(initial.toArgb(), hsv)
        hsv
    }
    var hue by remember { mutableFloatStateOf(start[0]) }
    var sat by remember { mutableFloatStateOf(start[1]) }
    var value by remember { mutableFloatStateOf(start[2]) }
    val color = Color.hsv(hue, sat, value)
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = P.panel,
        title = { Text(stringResource(R.string.custom_color), color = P.text) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                val hueColor = Color.hsv(hue, 1f, 1f)
                Canvas(
                    Modifier
                        .fillMaxWidth()
                        .height(180.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .pointerInput(Unit) {
                            awaitEachGesture {
                                val down = awaitFirstDown()
                                fun at(o: Offset) {
                                    sat = (o.x / size.width).coerceIn(0f, 1f)
                                    value = 1f - (o.y / size.height).coerceIn(0f, 1f)
                                }
                                at(down.position)
                                drag(down.id) { at(it.position) }
                            }
                        },
                ) {
                    drawRect(Brush.horizontalGradient(listOf(Color.White, hueColor)))
                    drawRect(Brush.verticalGradient(listOf(Color.Transparent, Color.Black)))
                    val c = Offset(sat * size.width, (1f - value) * size.height)
                    drawCircle(Color.White, 10.dp.toPx(), c, style = Stroke(3.dp.toPx()))
                }
                Canvas(
                    Modifier
                        .fillMaxWidth()
                        .height(26.dp)
                        .clip(RoundedCornerShape(13.dp))
                        .pointerInput(Unit) {
                            awaitEachGesture {
                                val down = awaitFirstDown()
                                hue = (down.position.x / size.width).coerceIn(0f, 1f) * 360f
                                drag(down.id) { hue = (it.position.x / size.width).coerceIn(0f, 1f) * 360f }
                            }
                        },
                ) {
                    drawRect(Brush.horizontalGradient(Rainbow))
                    val x = hue / 360f * size.width
                    drawCircle(Color.White, size.height / 2 - 2.dp.toPx(), Offset(x.coerceIn(size.height / 2, size.width - size.height / 2), size.height / 2), style = Stroke(3.dp.toPx()))
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(36.dp).clip(CircleShape).background(color))
                    Spacer(Modifier.width(12.dp))
                    Text("#%06X".format(color.toArgb() and 0xFFFFFF), color = P.text)
                }
            }
        },
        confirmButton = { TextButton(onClick = { onPick(color) }) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun AccountSection(vm: SurcoViewModel) {
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var confirmDelete by remember { mutableStateOf(false) }
    val p = P
    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedTextColor = p.text,
        unfocusedTextColor = p.text,
        focusedBorderColor = p.accent,
        unfocusedBorderColor = p.border,
        focusedLabelColor = p.accent,
        unfocusedLabelColor = p.textSecondary,
        cursorColor = p.accent,
        focusedLeadingIconColor = p.textSecondary,
        unfocusedLeadingIconColor = p.textSecondary,
    )
    Column(Modifier.padding(horizontal = 16.dp).fillMaxWidth().card(p).padding(16.dp)) {
        val signedIn = vm.accountEmail
        val sentTo = vm.codeSentTo
        when {
            signedIn != null -> {
                Text(stringResource(R.string.signed_in_as, signedIn), color = p.text)
                Text(stringResource(if (vm.syncing) R.string.syncing else R.string.synced), color = p.textSecondary, style = MaterialTheme.typography.bodySmall)
                Spacer(Modifier.height(12.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    PillButton(stringResource(R.string.sync_now), onClick = { vm.syncNow() }, enabled = !vm.syncing)
                    OutlinePill(stringResource(R.string.sign_out), onClick = { vm.signOut() })
                }
                TextButton(onClick = { confirmDelete = true }, enabled = !vm.accountBusy) {
                    Text(stringResource(R.string.delete_account), color = MaterialTheme.colorScheme.error)
                }
            }
            sentTo != null -> {
                Text(stringResource(R.string.code_sent, sentTo), color = p.textSecondary)
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    code, { code = it.filter(Char::isDigit).take(8) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.code)) },
                    colors = fieldColors,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { vm.verifyCode(code) }),
                )
                Spacer(Modifier.height(12.dp))
                PillButton(stringResource(R.string.sign_in), onClick = { vm.verifyCode(code) }, enabled = code.length >= 6, busy = vm.accountBusy, modifier = Modifier.fillMaxWidth())
                TextButton(onClick = { code = ""; vm.changeEmail() }) { Text(stringResource(R.string.change_email), color = p.accent) }
            }
            else -> {
                Row(verticalAlignment = Alignment.Top) {
                    Icon(Icons.Filled.Info, null, tint = p.textSecondary, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                    Text(stringResource(R.string.account_intro), color = p.textSecondary, style = MaterialTheme.typography.bodyMedium)
                }
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    email, { email = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.email)) },
                    leadingIcon = { Icon(Icons.Filled.Email, null) },
                    colors = fieldColors,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { vm.sendCode(email) }),
                )
                Spacer(Modifier.height(12.dp))
                PillButton(
                    stringResource(R.string.send_code),
                    onClick = { vm.sendCode(email) },
                    enabled = email.contains('@'),
                    busy = vm.accountBusy,
                    icon = Icons.AutoMirrored.Filled.Send,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            containerColor = p.panel,
            text = { Text(stringResource(R.string.delete_account_confirm), color = p.text) },
            confirmButton = {
                TextButton(onClick = { confirmDelete = false; vm.deleteAccount() }) {
                    Text(stringResource(R.string.delete_account), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** Cuenta de Google (opcional) para los videos con restricción de edad. */
@Composable
private fun YoutubeSection() {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val p = P
    var signedIn by remember { mutableStateOf(ctx.core.youtubeSignedIn()) }
    val login = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult(),
    ) { signedIn = ctx.core.youtubeSignedIn() }
    Column(Modifier.padding(horizontal = 16.dp).fillMaxWidth().card(p).padding(16.dp)) {
        if (signedIn) {
            Text(stringResource(R.string.youtube_connected), color = p.text)
        } else {
            Text(stringResource(R.string.youtube_intro), color = p.textSecondary, style = MaterialTheme.typography.bodyMedium)
        }
        Spacer(Modifier.height(8.dp))
        Text(stringResource(R.string.youtube_warning), color = p.textSecondary, style = MaterialTheme.typography.bodySmall)
        Spacer(Modifier.height(12.dp))
        if (signedIn) {
            OutlinePill(stringResource(R.string.youtube_disconnect), onClick = {
                io.github.devmathiux.surco.YoutubeSession.clear(ctx)
                ctx.core.setYoutubeSession(null)
                signedIn = false
            })
        } else {
            PillButton(
                stringResource(R.string.youtube_sign_in),
                onClick = { login.launch(android.content.Intent(ctx, io.github.devmathiux.surco.YoutubeLoginActivity::class.java)) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
