package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// The game's colours (crates/server/web/theme.css): warm paper, dark ink,
// a coral accent.
val Paper = Color(0xFFFBF5EA)
val Ink = Color(0xFF2B2D42)
val Accent = Color(0xFFE76F51)
val Muted = Color(0xFF8D867A)
val Sky = Color(0xFFF2DCB3)
val Panel = Color(0xFFF3EAD9)
val Green = Color(0xFF2A9D8F)
val Night = Color(0xFF1D1F30)

private val Day = lightColorScheme(
    primary = Accent,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFF8D5CA),
    onPrimaryContainer = Ink,
    secondary = Green,
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFF8D5CA),
    onSecondaryContainer = Ink,
    tertiary = Green,
    onTertiary = Color.White,
    background = Paper,
    onBackground = Ink,
    surface = Paper,
    onSurface = Ink,
    surfaceVariant = Panel,
    onSurfaceVariant = Color(0xFF6B655B),
    surfaceTint = Accent,
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Paper,
    surfaceContainer = Panel,
    surfaceContainerHigh = Color(0xFFEDE2CE),
    surfaceContainerHighest = Color(0xFFE7DAC3),
    outline = Muted,
    outlineVariant = Color(0xFFDDD2BD),
    error = Color(0xFFB3261E),
    onError = Color.White,
)

private val Dusk = darkColorScheme(
    primary = Accent,
    onPrimary = Color.White,
    primaryContainer = Color(0xFF7A3524),
    onPrimaryContainer = Paper,
    secondary = Color(0xFF58C2B4),
    onSecondary = Night,
    secondaryContainer = Color(0xFF7A3524),
    onSecondaryContainer = Paper,
    tertiary = Color(0xFF58C2B4),
    onTertiary = Night,
    background = Night,
    onBackground = Paper,
    surface = Night,
    onSurface = Paper,
    surfaceVariant = Ink,
    onSurfaceVariant = Color(0xFFC9C2B5),
    surfaceTint = Accent,
    surfaceContainerLowest = Color(0xFF171827),
    surfaceContainerLow = Color(0xFF232538),
    surfaceContainer = Ink,
    surfaceContainerHigh = Color(0xFF34364E),
    surfaceContainerHighest = Color(0xFF3E4059),
    outline = Color(0xFF9A948A),
    outlineVariant = Color(0xFF45475F),
    error = Color(0xFFF2B8B5),
    onError = Color(0xFF601410),
)

private val Rounded = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

/** The app's look: the website's by day, the same inks at night. */
@Composable
fun RustineTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) Dusk else Day,
        shapes = Rounded,
        content = content,
    )
}
