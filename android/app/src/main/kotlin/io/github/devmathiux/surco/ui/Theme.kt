package io.github.devmathiux.surco.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** Colores del tema Oscuro de la PC (crates/app/src/theme.rs). */
object SurcoColors {
    val background = Color(0xFF0D1016)
    val panel = Color(0xFF131722)
    val surface = Color(0xFF10131A)
    val raised = Color(0xFF1A2030)
    val border = Color(0xFF232A37)
    val text = Color(0xFFE8EBF1)
    val textSecondary = Color(0xFF8B94A5)
    val accent = Color(0xFF4C7EF3)
    val onAccent = Color(0xFFFFFFFF)
    val danger = Color(0xFFE06C75)
}

@Composable
fun SurcoTheme(content: @Composable () -> Unit) {
    val scheme = darkColorScheme(
        primary = SurcoColors.accent,
        onPrimary = SurcoColors.onAccent,
        secondary = SurcoColors.accent,
        background = SurcoColors.background,
        onBackground = SurcoColors.text,
        surface = SurcoColors.panel,
        onSurface = SurcoColors.text,
        surfaceVariant = SurcoColors.raised,
        onSurfaceVariant = SurcoColors.textSecondary,
        surfaceContainer = SurcoColors.panel,
        surfaceContainerHigh = SurcoColors.raised,
        outline = SurcoColors.border,
        error = SurcoColors.danger,
    )
    MaterialTheme(colorScheme = scheme, content = content)
}
