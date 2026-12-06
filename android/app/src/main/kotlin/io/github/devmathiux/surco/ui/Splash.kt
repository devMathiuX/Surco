package io.github.devmathiux.surco.ui

import io.github.devmathiux.surco.R
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay

/**
 * Entrada de la app: el logo de Surco aparece creciendo, sale el
 * nombre y todo se desvanece sobre la pantalla de inicio. [onDone] avisa
 * cuando terminó, para sacarlo de la composición.
 */
@Composable
fun Splash(onDone: () -> Unit) {
    val p = P
    val disc = remember { Animatable(0f) }
    val name = remember { Animatable(0f) }
    val cover = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        coroutineScope {
            listOf(
                async { disc.animateTo(1f, tween(DISC_MS, easing = FastOutSlowInEasing)) },
                async {
                    delay(NAME_DELAY_MS)
                    name.animateTo(1f, tween(NAME_MS, easing = FastOutSlowInEasing))
                },
            ).awaitAll()
        }
        delay(HOLD_MS)
        cover.animateTo(0f, tween(FADE_MS))
        onDone()
    }
    Box(
        Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = cover.value }
            .background(p.background),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Image(
                painterResource(R.drawable.logo),
                contentDescription = null,
                modifier = Modifier
                    .size(140.dp)
                    .graphicsLayer {
                        val s = 0.55f + 0.45f * disc.value
                        scaleX = s
                        scaleY = s
                        alpha = disc.value
                    },
            )
            Spacer(Modifier.height(22.dp))
            Text(
                "Surco",
                Modifier.graphicsLayer {
                    alpha = name.value
                    translationY = (1f - name.value) * 16.dp.toPx()
                },
                color = p.text,
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 1.sp,
            )
        }
    }
}

private const val DISC_MS = 700
private const val NAME_DELAY_MS = 450L
private const val NAME_MS = 500
private const val HOLD_MS = 350L
private const val FADE_MS = 350
