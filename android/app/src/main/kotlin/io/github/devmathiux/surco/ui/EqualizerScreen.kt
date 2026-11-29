package io.github.devmathiux.surco.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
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
        items(BANDS.indices.toList()) { i ->
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(bandLabel(BANDS[i]), Modifier.width(56.dp), color = p.textSecondary, fontSize = 14.sp)
                Slider(
                    value = eq.gains[i],
                    onValueChange = { v ->
                        val g = eq.gains.toMutableList().also { it[i] = Math.round(v * 2) / 2f }
                        vm.setEq(eq.copy(enabled = true, gains = g), save = false)
                    },
                    onValueChangeFinished = { vm.setEq(vm.eq) },
                    valueRange = -MAX_GAIN..MAX_GAIN,
                    modifier = Modifier.weight(1f),
                    enabled = true,
                    colors = SliderDefaults.colors(
                        thumbColor = if (eq.enabled) p.accent else p.textSecondary,
                        activeTrackColor = if (eq.enabled) p.accent else p.textSecondary,
                        inactiveTrackColor = p.raised,
                    ),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    "%+.1f".format(eq.gains[i]).replace("+0.0", "0"),
                    Modifier.width(44.dp),
                    color = p.text,
                    fontSize = 14.sp,
                    textAlign = TextAlign.End,
                )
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

private fun bandLabel(hz: Float) = if (hz >= 1000) "${(hz / 1000).toInt()} kHz" else "${hz.toInt()} Hz"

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
