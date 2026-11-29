package io.github.devmathiux.surco.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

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
        backdrop = Brush.radialGradient(listOf(Color(0xFF2A1F5C), Color(0xFF09090F))),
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
        MaterialTheme(colorScheme = scheme, content = content)
    }
}
