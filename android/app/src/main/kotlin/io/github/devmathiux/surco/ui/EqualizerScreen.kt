package io.github.devmathiux.surco.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.devmathiux.surco.R
import io.github.devmathiux.surco.playback.BANDS
import io.github.devmathiux.surco.playback.EqPreset
import io.github.devmathiux.surco.playback.MAX_GAIN

/** Ecualizador de 10 bandas (el mismo de la PC, el ajuste se sincroniza). */
@Composable
internal fun EqualizerScreen(vm: SurcoViewModel) {
    val eq = vm.eq
    val p = P
    val preset = EqPreset.matching(eq.gains)
    LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
        item {
            Header(stringResource(R.string.equalizer), onBack = { vm.back() }) {
                Switch(
                    checked = eq.enabled,
                    onCheckedChange = { vm.setEq(eq.copy(enabled = it)) },
                    modifier = Modifier.padding(end = 12.dp),
                    colors = SwitchDefaults.colors(
                        checkedTrackColor = p.accent,
                        checkedThumbColor = p.onAccent,
                        uncheckedTrackColor = p.raised,
                        uncheckedThumbColor = p.textSecondary,
                        uncheckedBorderColor = p.border,
                    ),
                )
            }
        }
        item {
            LazyRow(contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(EqPreset.entries) { pr ->
                    FilterChip(stringResource(presetName(pr)), preset == pr) {
                        vm.setEq(eq.copy(enabled = true, gains = pr.gains))
                    }
                }
            }
        }
        item {
            // Barras verticales, como en el iPhone.
            Row(
                Modifier
                    .padding(horizontal = 16.dp, vertical = 8.dp)
                    .fillMaxWidth()
                    .card(p)
                    .padding(vertical = 16.dp, horizontal = 4.dp)
                    .alpha(if (eq.enabled) 1f else 0.5f),
            ) {
                BANDS.indices.forEach { i ->
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            "%+.0f".format(eq.gains[i]).replace("+0", "0").replace("-0", "0"),
                            color = p.textSecondary,
                            fontSize = 11.sp,
                            maxLines = 1,
                        )
                        Spacer(Modifier.height(8.dp))
                        BandSlider(
                            value = eq.gains[i],
                            onChange = { v ->
                                val g = eq.gains.toMutableList().also { it[i] = Math.round(v * 2) / 2f }
                                vm.setEq(vm.eq.copy(enabled = true, gains = g), save = false)
                            },
                            onDone = { vm.setEq(vm.eq) },
                            modifier = Modifier.fillMaxWidth().height(240.dp),
                        )
                        Spacer(Modifier.height(8.dp))
                        Text(bandLabel(BANDS[i]), color = p.textSecondary, fontSize = 11.sp, maxLines = 1)
                    }
                }
            }
        }
        item {
            Text(
                stringResource(R.string.equalizer_hint),
                Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
                color = p.textSecondary,
                fontSize = 13.sp,
            )
        }
    }
}

private fun bandLabel(hz: Float) = if (hz >= 1000) "${(hz / 1000).toInt()}k" else "${hz.toInt()}"

/**
 * Barra vertical de una banda (-12 a +12 dB): una línea fina, una marca en
 * 0 dB, el tramo desde 0 en el color de acento y la perilla. Se arrastra o
 * se toca; [onDone] cuando se suelta (ahí se guarda).
 */
@Composable
private fun BandSlider(value: Float, onChange: (Float) -> Unit, onDone: () -> Unit, modifier: Modifier = Modifier) {
    val p = P
    val change by rememberUpdatedState(onChange)
    val done by rememberUpdatedState(onDone)
    fun gainAt(y: Float, h: Float): Float {
        val t = 1f - (y / h).coerceIn(0f, 1f)
        return t * 2 * MAX_GAIN - MAX_GAIN
    }
    Canvas(
        modifier
            .pointerInput(Unit) {
                detectTapGestures { change(gainAt(it.y, size.height.toFloat())); done() }
            }
            .pointerInput(Unit) {
                detectVerticalDragGestures(
                    onDragStart = { change(gainAt(it.y, size.height.toFloat())) },
                    onDragEnd = { done() },
                    onDragCancel = { done() },
                ) { c, _ -> change(gainAt(c.position.y, size.height.toFloat())) }
            },
    ) {
        val knob = 10.dp.toPx()
        val top = knob
        val h = size.height - knob * 2
        val x = size.width / 2
        val mid = top + h / 2
        val y = top + h * (1f - (value + MAX_GAIN) / (2 * MAX_GAIN))
        drawLine(p.raised, Offset(x, top), Offset(x, top + h), 4.dp.toPx(), StrokeCap.Round)
        drawLine(p.border, Offset(x - 7.dp.toPx(), mid), Offset(x + 7.dp.toPx(), mid), 1.dp.toPx())
        drawLine(p.accent, Offset(x, mid), Offset(x, y), 4.dp.toPx(), StrokeCap.Round)
        if (p.glow) drawCircle(p.accent.copy(alpha = 0.3f), knob * 1.5f, Offset(x, y))
        drawCircle(p.accent, knob, Offset(x, y))
    }
}

private fun presetName(p: EqPreset) = when (p) {
    EqPreset.Flat -> R.string.eq_flat
    EqPreset.Bass -> R.string.eq_bass
    EqPreset.Treble -> R.string.eq_treble
    EqPreset.Vocal -> R.string.eq_vocal
    EqPreset.Rock -> R.string.eq_rock
    EqPreset.Pop -> R.string.eq_pop
    EqPreset.Electronic -> R.string.eq_electronic
    EqPreset.Acoustic -> R.string.eq_acoustic
}
