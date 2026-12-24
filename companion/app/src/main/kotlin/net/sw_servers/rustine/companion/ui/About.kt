package net.sw_servers.rustine.companion.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Updating
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr

/** The notices, in the package where a release packed them. */
private const val NOTICES = "THIRD-PARTY-NOTICES.txt"

/**
 * A newer app is out: what is new in a few words, and the way to it.
 * Nothing where the build's releases have none.
 */
@Composable
fun UpdateCard(model: AppModel) {
    val update = model.update ?: return
    Sheet {
        Text(tr("update.available", "version" to update.version), fontWeight = FontWeight.Bold)
        if (update.notes.isNotBlank()) {
            Text(update.notes, style = MaterialTheme.typography.bodySmall)
        }
        when (val updating = model.updating) {
            is Updating.Downloading -> {
                Text(tr("update.downloading", "percent" to updating.percent))
                LinearProgressIndicator({ updating.percent / 100f }, Modifier.fillMaxWidth())
            }
            Updating.Handed -> Text(t("update.confirm"))
            else -> {
                if (updating is Updating.Said) {
                    Text(updating.text, color = MaterialTheme.colorScheme.error)
                }
                val megabytes = (update.size + 524_288) / 1_048_576
                Button({ model.installUpdate() }, Modifier.fillMaxWidth()) {
                    Text(tr("update.install", "mb" to megabytes))
                }
            }
        }
    }
}

/**
 * What the app is: free software, where its source is, and what it is
 * made of where the package says (a release's does).
 */
@Composable
fun About(model: AppModel) {
    val context = LocalContext.current
    val listed = remember { context.assets.list("")?.contains(NOTICES) == true }
    Section(t("about.title")) {
        Sheet {
            Text(tr("me.version", "version" to model.started.version), fontWeight = FontWeight.Bold)
            Text(t("about.free"), style = MaterialTheme.typography.bodySmall)
        }
        model.started.source?.let { source ->
            Sheet(onClick = {
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(source)))
            }) { Way(t("about.source")) }
        }
        if (listed) {
            Sheet(onClick = { model.open(Page.Notices) }) { Way(t("about.notices")) }
        }
    }
}

/** A line that leads somewhere. */
@Composable
private fun Way(label: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(label, Modifier.weight(1f))
        Icon(Icons.Next, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/**
 * What the app is made of and under which licences, as the release's
 * notices say it: a long text, a line drawn only once it shows.
 */
@Composable
fun NoticesPage(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val lines by produceState<List<String>?>(null) {
        value = withContext(Dispatchers.IO) {
            runCatching { context.assets.open(NOTICES).bufferedReader().use { it.readLines() } }
                .getOrDefault(emptyList())
        }
    }
    val read = lines
    if (read == null) {
        Waiting()
    } else {
        LazyColumn(modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp)) {
            items(read) { line ->
                // A rule of the text, as wide as it was typed, is one of
                // the page's.
                if (line.length > 8 && line.all { it == '=' || it == '-' }) {
                    HorizontalDivider(Modifier.padding(vertical = 6.dp))
                } else {
                    Text(line, fontFamily = FontFamily.Monospace, fontSize = 11.sp, lineHeight = 14.sp)
                }
            }
        }
    }
}
