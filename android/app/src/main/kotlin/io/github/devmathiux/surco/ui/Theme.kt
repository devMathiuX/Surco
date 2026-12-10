package io.github.devmathiux.surco.ui

import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.LayerBackdrop

/**
 * Los temas de la PC (crates/app/src/theme.rs), con los mismos IDs: el
 * ajuste `theme` viaja con la cuenta y en el teléfono se ve el mismo.
 */
data class Palette(
    val id: String,
    val dark: Boolean,
    val radius: Dp,
    val background: Color,
    val panel: Color,
    val surface: Color,
    val raised: Color,
    val border: Color,
    val text: Color,
    val textSecondary: Color,
    val accent: Color,
    val onAccent: Color,
    /** Fondo de Vidrio y Brillo (en la PC es una imagen; acá un degradé). */
    val backdrop: Brush? = null,
    /** Sin portadas ni degradés (Minimal). */
    val plain: Boolean = false,
)

/** Esquinas de tarjetas y portadas: más redondeadas que los bordes finos. */
val Palette.corner: Dp
    get() = if (radius == 0.dp) 0.dp else minOf(radius * 2, 18.dp)

/** Brillo del color de acento alrededor de botones y portadas (temas oscuros). */
val Palette.glow: Boolean
    get() = dark && !plain && id != "brutal"

/** Segundo color de los degradés (la barra de progreso): acento hacia turquesa. */
val Palette.accent2: Color
    get() = if (plain) accent else lerp(accent, Color(0xFF5EEAD4), 0.65f)

/** Vidrio y Brillo: tarjetas de vidrio sobre el fondo (ver `Modifier.glass`). */
val Palette.glassy: Boolean
    get() = id == "glass" || id == "glow"

/**
 * Fondo de tarjetas: un poco más claro que el panel. En Vidrio y Brillo es
 * un velo apenas claro sobre el vidrio, para que pase la luz del fondo.
 */
val Palette.card: Color
    get() = when {
        glassy -> Color.White.copy(alpha = 0.04f)
        dark -> lerp(background, Color.White, 0.045f)
        else -> lerp(background, Color.Black, 0.03f)
    }

/**
 * El fondo de la app grabado como capa, para que las tarjetas de vidrio lo
 * desenfoquen y lo refracten. `null` fuera de Vidrio y Brillo.
 */
val LocalGlass = staticCompositionLocalOf<LayerBackdrop?> { null }

private fun rgba(r: Float, g: Float, b: Float, a: Float) = Color(r, g, b, a)

val Palettes: List<Palette> = listOf(
    Palette(
        "dark", true, 6.dp, Color(0xFF0D1016), Color(0xFF131722), Color(0xFF10131A), Color(0xFF1A2030),
        Color(0xFF232A37), Color(0xFFE8EBF1), Color(0xFF8B94A5), Color(0xFF4C7EF3), Color.White,
    ),
    Palette(
        "green", true, 6.dp, Color(0xFF121212), Color(0xFF121212), Color(0xFF000000), Color(0xFF282828),
        Color(0xFF333333), Color.White, Color(0xFFB3B3B3), Color(0xFF1DB954), Color.Black,
    ),
    Palette(
        "light", false, 6.dp, Color(0xFFFAFAFA), Color(0xFFFAFAFA), Color(0xFFF0F0F0), Color(0xFFE2E2E2),
        Color(0xFFD4D4D4), Color(0xFF1A1A1A), Color(0xFF6B6B6B), Color(0xFF3D63DD), Color.White,
    ),
    Palette(
        "light-pink", false, 6.dp, Color(0xFFFFF7FA), Color(0xFFFFF7FA), Color(0xFFFCECF3), Color(0xFFF6D7E5),
        Color(0xFFEBC6D6), Color(0xFF2A1520), Color(0xFF8A6675), Color(0xFFD6337A), Color.White,
    ),
    Palette(
        "glass", true, 12.dp, Color(0xFF111827), rgba(0.09f, 0.10f, 0.17f, 0.97f), rgba(1f, 1f, 1f, 0.07f),
        rgba(1f, 1f, 1f, 0.15f), rgba(1f, 1f, 1f, 0.16f), Color(0xFFF4F6FB), rgba(0.90f, 0.93f, 1f, 0.66f),
        Color(0xFF9DB2FF), Color(0xFF0E1020),
        backdrop = Brush.linearGradient(listOf(Color(0xFF1E2A5A), Color(0xFF3B2160), Color(0xFF0F3B4F))),
    ),
    Palette(
        "brutal", true, 0.dp, Color(0xFF101010), Color(0xFF151515), Color(0xFF151515), Color(0xFF1E1E1E),
        Color(0xFF3A3A3A), Color.White, Color(0xFFA3A3A3), Color(0xFFB4F233), Color.Black,
    ),
    Palette(
        "glow", true, 10.dp, Color(0xFF09090F), Color(0xFF13131C), rgba(1f, 1f, 1f, 0.03f), rgba(1f, 1f, 1f, 0.08f),
        rgba(1f, 1f, 1f, 0.08f), Color(0xFFECECF4), Color(0xFF8B8BA3), Color(0xFF8B7CF6), Color(0xFF0B0B12),
        backdrop = Brush.radialGradient(listOf(Color(0xFF16112A), Color(0xFF09090F))),
    ),
    Palette(
        "minimal", true, 0.dp, Color(0xFF111111), Color(0xFF1A1A1A), Color(0xFF161616), Color(0xFF262626),
        Color(0xFF2A2A2A), Color(0xFFE6E6E6), Color(0xFF8C8C8C), Color(0xFFE6E6E6), Color(0xFF111111),
        plain = true,
    ),
)

/** El tema guardado; uno desconocido (o "custom") arranca del oscuro. */
fun palette(id: String?, customBackground: String? = null, customAccent: String? = null): Palette {
    val base = Palettes.firstOrNull { it.id == id } ?: Palettes.first()
    if (id != "custom") return base
    val bg = parseHex(customBackground) ?: base.background
    val accent = parseHex(customAccent) ?: base.accent
    val dark = luminance(bg) < 0.5f
    val on = if (luminance(accent) < 0.5f) Color.White else Color.Black
    return if (dark) {
        base.copy(id = "custom", background = bg, panel = bg, accent = accent, onAccent = on)
    } else {
        Palettes.first { it.id == "light" }.copy(id = "custom", background = bg, panel = bg, accent = accent, onAccent = on)
    }
}

/** "#RRGGBB" o "RRGGBB". */
private fun parseHex(s: String?): Color? {
    val hex = s?.trim()?.removePrefix("#") ?: return null
    if (hex.length != 6) return null
    return hex.toLongOrNull(16)?.let { Color(0xFF000000 or it) }
}

private fun luminance(c: Color) = 0.299f * c.red + 0.587f * c.green + 0.114f * c.blue

val LocalPalette = staticCompositionLocalOf { Palettes.first() }

/** Atajo: `P.accent` dentro de un composable. */
val P: Palette
    @Composable get() = LocalPalette.current

@Composable
fun SurcoTheme(p: Palette, content: @Composable () -> Unit) {
    val scheme = if (p.dark) {
        darkColorScheme(
            primary = p.accent, onPrimary = p.onAccent, secondary = p.accent, onSecondary = p.onAccent,
            background = p.background, onBackground = p.text, surface = p.panel, onSurface = p.text,
            surfaceVariant = p.raised, onSurfaceVariant = p.textSecondary, surfaceContainer = p.panel,
            surfaceContainerHigh = p.raised, surfaceContainerHighest = p.raised, outline = p.border,
            secondaryContainer = p.raised, onSecondaryContainer = p.text,
        )
    } else {
        lightColorScheme(
            primary = p.accent, onPrimary = p.onAccent, secondary = p.accent, onSecondary = p.onAccent,
            background = p.background, onBackground = p.text, surface = p.panel, onSurface = p.text,
            surfaceVariant = p.raised, onSurfaceVariant = p.textSecondary, surfaceContainer = p.panel,
            surfaceContainerHigh = p.raised, surfaceContainerHighest = p.raised, outline = p.border,
            secondaryContainer = p.raised, onSecondaryContainer = p.text,
        )
    }
    CompositionLocalProvider(LocalPalette provides p) {
        MaterialTheme(colorScheme = scheme) {
            // Texto e íconos sin color propio toman el del tema (si no, quedan
            // negros: no hay un Surface de fondo que lo defina).
            CompositionLocalProvider(LocalContentColor provides p.text, content = content)
        }
    }
}
