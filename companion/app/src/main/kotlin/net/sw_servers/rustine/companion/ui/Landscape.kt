package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** A hill of the website's picture: its ridge, in a box 1600 wide and 400 high. */
private fun DrawScope.hill(color: Color, vararg ridge: Pair<Int, Int>) {
    val path = Path()
    path.moveTo(0f, size.height)
    for ((x, y) in ridge) {
        path.lineTo(x / 1600f * size.width, y / 400f * size.height)
    }
    path.lineTo(size.width, size.height)
    path.close()
    drawPath(path, color)
}

/**
 * The sky and the hills of the website (`crates/server/web/hero.svg`),
 * behind the screens that lead into the app; at night, the same hills
 * under a dark sky.
 */
@Composable
fun Landscape(content: @Composable BoxScope.() -> Unit) {
    val night = isSystemInDarkTheme()
    Box(
        Modifier
            .fillMaxSize()
            .drawBehind { drawRect(if (night) Color(0xFF14253A) else Sky) },
    ) {
        Canvas(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(220.dp),
        ) {
            hill(Color(0xFFC9CFA4), 0 to 170, 250 to 60, 520 to 150, 800 to 80, 1090 to 160, 1370 to 70, 1600 to 130)
            hill(Color(0xFF93B48B), 0 to 200, 310 to 70, 620 to 190, 930 to 85, 1250 to 200, 1600 to 115)
            hill(Color(0xFF2A9D8F), 0 to 285, 400 to 190, 800 to 275, 1200 to 195, 1600 to 265)
            hill(Color(0xFF264653), 0 to 360, 1600 to 305)
            if (night) drawRect(Color(0x73000814))
        }
        content()
    }
}

/** Rustine's patch (`assets/icon/rustine.svg`): the orange edge, the rubber, a wheel. */
@Composable
fun Patch(size: Dp, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        val unit = this.size.width / 256f
        drawRoundRect(
            Accent,
            topLeft = Offset(12 * unit, 12 * unit),
            size = Size(232 * unit, 232 * unit),
            cornerRadius = CornerRadius(58 * unit),
        )
        drawRoundRect(
            Ink,
            topLeft = Offset(50 * unit, 50 * unit),
            size = Size(156 * unit, 156 * unit),
            cornerRadius = CornerRadius(36 * unit),
        )
        drawCircle(Paper, radius = 45 * unit, style = Stroke(15 * unit))
        drawCircle(Paper, radius = 10 * unit)
    }
}
