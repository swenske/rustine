package net.sw_servers.rustine.companion.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * The app's few icons, drawn here as lines of one width (24 by 24, round
 * ends), so that they go together and no library of icons comes with
 * the app.
 */
object Icons {
    private fun icon(name: String, draw: PathBuilder.() -> Unit): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            path(
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
                pathBuilder = draw,
            )
        }.build()

    private fun PathBuilder.circle(x: Float, y: Float, r: Float) {
        moveTo(x - r, y)
        arcToRelative(r, r, 0f, true, true, 2 * r, 0f)
        arcToRelative(r, r, 0f, true, true, -2 * r, 0f)
    }

    /** A house. */
    val Home = icon("home") {
        moveTo(3.5f, 11.5f)
        lineTo(12f, 4f)
        lineTo(20.5f, 11.5f)
        moveTo(6f, 9.5f)
        verticalLineTo(20f)
        horizontalLineTo(18f)
        verticalLineTo(9.5f)
        moveTo(10f, 20f)
        verticalLineTo(14.5f)
        horizontalLineTo(14f)
        verticalLineTo(20f)
    }

    /** A bicycle. */
    val Rides = icon("rides") {
        circle(6f, 16f, 3.5f)
        circle(18f, 16f, 3.5f)
        moveTo(6f, 16f)
        lineTo(9.5f, 9.5f)
        horizontalLineTo(15.5f)
        lineTo(18f, 16f)
        moveTo(9.5f, 9.5f)
        lineTo(12.5f, 16f)
        lineTo(15.5f, 9.5f)
        lineTo(14.6f, 7f)
        horizontalLineTo(16.8f)
        moveTo(8.3f, 7.6f)
        horizontalLineTo(10.6f)
    }

    /** Two riders. */
    val People = icon("people") {
        circle(9f, 8f, 3f)
        moveTo(3f, 19f)
        curveTo(3f, 15.6f, 5.8f, 14f, 9f, 14f)
        curveTo(12.2f, 14f, 15f, 15.6f, 15f, 19f)
        circle(17f, 9f, 2.4f)
        moveTo(17f, 14f)
        curveTo(19.5f, 14.2f, 21f, 15.8f, 21f, 19f)
    }

    /** A rider. */
    val Me = icon("me") {
        circle(12f, 8f, 3.5f)
        moveTo(5f, 20f)
        curveTo(5f, 16.2f, 8f, 14.2f, 12f, 14.2f)
        curveTo(16f, 14.2f, 19f, 16.2f, 19f, 20f)
    }

    /** An arrow back. */
    val Back = icon("back") {
        moveTo(19f, 12f)
        horizontalLineTo(5f)
        moveTo(11f, 6f)
        lineTo(5f, 12f)
        lineTo(11f, 18f)
    }

    /** A magnifying glass. */
    val Search = icon("search") {
        circle(11f, 11f, 6f)
        moveTo(20f, 20f)
        lineTo(15.5f, 15.5f)
    }

    /** A medal on its ribbon. */
    val Medal = icon("medal") {
        circle(12f, 15f, 5f)
        moveTo(8.5f, 3f)
        lineTo(10.5f, 10.2f)
        moveTo(15.5f, 3f)
        lineTo(13.5f, 10.2f)
        moveTo(8.5f, 3f)
        horizontalLineTo(15.5f)
    }

    /** A remote: its body, a round button, four small ones. */
    val Remote = icon("remote") {
        moveTo(8f, 3f)
        horizontalLineToRelative(8f)
        arcToRelative(2f, 2f, 0f, false, true, 2f, 2f)
        verticalLineToRelative(14f)
        arcToRelative(2f, 2f, 0f, false, true, -2f, 2f)
        horizontalLineToRelative(-8f)
        arcToRelative(2f, 2f, 0f, false, true, -2f, -2f)
        verticalLineToRelative(-14f)
        arcToRelative(2f, 2f, 0f, false, true, 2f, -2f)
        close()
        circle(12f, 8.5f, 2.2f)
        for (y in listOf(14.2f, 17.4f)) {
            for (x in listOf(10.2f, 13.8f)) {
                moveTo(x, y)
                lineToRelative(0.01f, 0f)
            }
        }
    }

    /** An arrow to what comes next. */
    val Next = icon("next") {
        moveTo(9f, 6f)
        lineTo(15f, 12f)
        lineTo(9f, 18f)
    }
}
