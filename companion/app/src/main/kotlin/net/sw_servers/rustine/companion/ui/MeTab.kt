package net.sw_servers.rustine.companion.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Push
import net.sw_servers.rustine.companion.User
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr

/** The rider's own page: their card, what they achieved, and the way out. */
@Composable
fun MeTab(model: AppModel, user: User) {
    var leaving by remember { mutableStateOf(false) }
    Sheet {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Avatar(user.username, user.displayName, 72.dp, user.avatar, pictured = user.avatar != null)
            Column {
                Text(user.displayName, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                val handle = model.server.handle
                Text(
                    if (handle != null) "@${user.username}@$handle" else "@${user.username}",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                model.server.name?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                user.region?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
        }
    }
    if (model.server.achievements) {
        Sheet(onClick = { model.open(Page.Achieved) }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Icon(Icons.Medal, null, tint = MaterialTheme.colorScheme.primary)
                Column(Modifier.weight(1f)) {
                    Text(t("me.achievements"), fontWeight = FontWeight.Bold)
                    model.achievements?.let {
                        Text(
                            tr("me.achieved", "got" to it.got, "of" to it.of),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                Icon(Icons.Next, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
    Notifications(model)
    OutlinedButton({ leaving = true }, Modifier.fillMaxWidth(), enabled = !model.busy) {
        Text(t("me.sign_out"))
    }
    Text(
        tr("me.version", "version" to model.started.version),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    if (leaving) {
        AlertDialog(
            onDismissRequest = { leaving = false },
            title = { Text(t("me.sign_out_ask")) },
            confirmButton = {
                Button({
                    leaving = false
                    model.signOut()
                }) { Text(t("me.sign_out")) }
            },
            dismissButton = { TextButton({ leaving = false }) { Text(t("common.cancel")) } },
        )
    }
}

/**
 * Notifications on this phone, where the rider's server pushes any: yes
 * or no, which is what subscribes the phone, then of what, a kind at a
 * time. Android asks its own leave to show them the first time.
 */
@Composable
private fun Notifications(model: AppModel) {
    if (model.push.key == null) return
    val context = LocalContext.current
    val asking = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        if (allowed) model.pushOn() else model.say(t("push.denied"))
    }
    Section(t("push.title")) {
        if (!Push.available(context)) {
            Quiet(t("push.no_services"))
            return@Section
        }
        Sheet {
            Toggle(t("push.on"), model.push.on) { on ->
                when {
                    !on -> model.pushOff()
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                        context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) !=
                        PackageManager.PERMISSION_GRANTED -> asking.launch(Manifest.permission.POST_NOTIFICATIONS)
                    else -> model.pushOn()
                }
            }
            Text(
                t("push.hint"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (model.push.on) {
                val kinds = model.pushKinds
                Toggle(t("push.kind_follows"), kinds.follows) { model.pushKind("follows", it) }
                Toggle(t("push.kind_bravos"), kinds.bravos) { model.pushKind("bravos", it) }
                Toggle(t("push.kind_firsts"), kinds.firsts) { model.pushKind("firsts", it) }
                Toggle(t("push.kind_riding"), kinds.riding) { model.pushKind("riding", it) }
                if (model.server.meetups) {
                    Toggle(t("push.kind_meetups"), kinds.meetups) { model.pushKind("meetups", it) }
                }
            }
        }
    }
}

/** A line with its switch. */
@Composable
fun Toggle(label: String, on: Boolean, change: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable { change(!on) },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(label, Modifier.weight(1f))
        Switch(on, change)
    }
}

/** What there is to achieve: what the rider reached first, then what is left. */
@Composable
fun AchievedPage(model: AppModel) {
    val all = model.achievements ?: run {
        Waiting()
        return
    }
    Text(tr("me.achieved", "got" to all.got, "of" to all.of), color = MaterialTheme.colorScheme.onSurfaceVariant)
    val (reached, left) = all.achievements.partition { it.tier > 0 }
    for (group in listOf(reached, left)) {
        if (group.isEmpty()) continue
        Sheet {
            for (one in group) {
                Badge(
                    one.metal ?: "locked",
                    one.name,
                    listOfNotNull(one.standing, one.progress).joinToString(" · ").ifEmpty { null },
                    one.takes,
                )
            }
        }
    }
}

/** What a badge is cast in: bronze to the legendary's colours, grey before it is reached. */
private fun cast(metal: String): Brush = when (metal) {
    "bronze" -> Brush.linearGradient(listOf(Color(0xFFC98A52), Color(0xFF8F5526)))
    "silver" -> Brush.linearGradient(listOf(Color(0xFFD9DEE4), Color(0xFF8E97A3)))
    "gold" -> Brush.linearGradient(listOf(Color(0xFFF5CF57), Color(0xFFB98511)))
    "platinum" -> Brush.linearGradient(listOf(Color(0xFFDDF3F5), Color(0xFF6FA7B4)))
    "legendary" -> Brush.sweepGradient(
        listOf(
            Color(0xFFE76F51), Color(0xFFF5CF57), Color(0xFF2A9D8F),
            Color(0xFF4C7DD9), Color(0xFF9B5DE5), Color(0xFFE76F51),
        ),
    )
    else -> Brush.linearGradient(listOf(Color(0xFFCFC8BA), Color(0xFFB4AC9D)))
}

/** One thing achieved, or to achieve: its badge's metal, its name, where the rider stands. */
@Composable
fun Badge(metal: String, name: String, standing: String?, takes: String? = null) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(cast(metal)), contentAlignment = Alignment.Center) {
            Icon(Icons.Medal, null, Modifier.size(22.dp), tint = if (metal == "locked") Color(0xFF8D867A) else Color(0xFF2B2D42))
        }
        Column(Modifier.weight(1f)) {
            Text(name, fontWeight = FontWeight.Bold)
            takes?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            standing?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
