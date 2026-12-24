package net.sw_servers.rustine.companion.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import net.sw_servers.rustine.companion.Failed
import net.sw_servers.rustine.companion.Figure
import net.sw_servers.rustine.companion.Rider
import net.sw_servers.rustine.companion.ask

/** A part of a page: its title, then what it holds. */
@Composable
fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onBackground,
        )
        content()
    }
}

/** A sheet of the page's own paper, a shade darker: a ride, a rider, a line. */
@Composable
fun Sheet(
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(
        (if (onClick != null) modifier.clip(MaterialTheme.shapes.large).clickable(onClick = onClick) else modifier)
            .fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainer,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp), content = content)
    }
}

/** What a page says where it has nothing to show. */
@Composable
fun Quiet(text: String) {
    Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** A rider's picture, or the first letter of their name on the accent. */
@Composable
fun Avatar(username: String, name: String, size: Dp, stamp: Long? = null, pictured: Boolean = false) {
    // Asked of the server only for who is known to have one (their card
    // says so): a list of riders asks for none.
    val picture by produceState<ImageBitmap?>(null, username, stamp, pictured) {
        value = if (!pictured) null else try {
            val path = ask<String?>("avatar") {
                put("username", username)
                stamp?.let { put("stamp", it) }
            }
            withContext(Dispatchers.IO) { path?.let { BitmapFactory.decodeFile(it) }?.asImageBitmap() }
        } catch (_: Failed) {
            null
        }
    }
    val shown = picture
    if (shown != null) {
        Image(shown, null, Modifier.size(size).clip(CircleShape), contentScale = ContentScale.Crop)
    } else {
        Box(
            Modifier.size(size).clip(CircleShape).background(MaterialTheme.colorScheme.primary),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                name.trim().take(1).uppercase(),
                color = MaterialTheme.colorScheme.onPrimary,
                fontSize = (size.value * 0.46f).sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

/** A rider in a list: who they are, where they are from, and what the list offers for them. */
@Composable
fun RiderRow(
    rider: Rider,
    line: String? = null,
    onClick: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    Row(
        (if (onClick != null) Modifier.clip(MaterialTheme.shapes.medium).clickable(onClick = onClick) else Modifier)
            .fillMaxWidth()
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Avatar(rider.username, rider.name, 40.dp)
        Column(Modifier.weight(1f)) {
            Text(
                listOfNotNull(rider.name, rider.flag).joinToString(" "),
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                line ?: "@${rider.username}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        actions()
    }
}

/** Figures two abreast: each its name, its number large, its unit. */
@Composable
fun Figures(figures: List<Figure>) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (pair in figures.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (figure in pair) {
                    Sheet(Modifier.weight(1f)) {
                        Text(
                            figure.name,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(
                                figure.value,
                                style = MaterialTheme.typography.headlineSmall,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.alignByBaseline(),
                            )
                            if (figure.unit.isNotEmpty()) {
                                Text(
                                    figure.unit,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.alignByBaseline(),
                                )
                            }
                        }
                    }
                }
                // A last figure alone keeps the width of the others.
                if (pair.size == 1) Column(Modifier.weight(1f)) {}
            }
        }
    }
}
