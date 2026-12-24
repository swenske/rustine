package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.delay
import kotlinx.serialization.json.put
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.RemoteRide
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr

/** How long a first press on "next step" waits for its second. */
private const val CONFIRM_WITHIN_MS = 3000L

/** What came of something asked of the game, in words. */
fun remoteSaid(done: String): String = when (done) {
    "photo_kept" -> t("remote.photo_kept")
    "photo_failed" -> t("remote.photo_failed")
    else -> t("remote.ended")
}

/**
 * The phone as the remote of the ride on in the rider's game: what its
 * HUD shows, and what the Ride's pad would ask (a gear, a camera, a
 * sign, the next step of a session, a picture, the end of the ride). Its
 * line to the server lives while the tab is up and the app in front; the
 * screen stays on while a ride shows.
 */
@Composable
fun RemoteTab(model: AppModel) {
    LifecycleResumeEffect(Unit) {
        model.listen()
        onPauseOrDispose { model.hangUp() }
    }
    val seen = model.remote
    val view = LocalView.current
    DisposableEffect(seen.riding) {
        view.keepScreenOn = seen.riding
        onDispose { view.keepScreenOn = false }
    }
    val ride = seen.ride
    when {
        seen.link == "unsupported" -> Quiet(t("remote.unsupported"))
        seen.link == "connecting" -> {
            Waiting()
            Quiet(t("remote.connecting"))
        }
        ride == null -> {
            Text(t("remote.none"), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
            Quiet(t("remote.none_hint"))
        }
        else -> Riding(model, ride)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Riding(model: AppModel, ride: RemoteRide) {
    var ending by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            ride.route,
            Modifier.weight(1f).alignByBaseline(),
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
        )
        Text(ride.time, Modifier.alignByBaseline(), style = MaterialTheme.typography.titleMedium)
    }
    Figures(ride.figures)
    ride.gear?.let { gear ->
        Section(t("remote.gear")) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Shifter("−", t("remote.easier"), Modifier.weight(1f)) { model.command("shift") { put("by", -1) } }
                Text(gear, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                Shifter("+", t("remote.harder"), Modifier.weight(1f)) { model.command("shift") { put("by", 1) } }
            }
        }
    }
    ride.step?.let { step ->
        Sheet {
            Text(step.session, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(listOf(step.step, step.target).filter { it.isNotBlank() }.joinToString(" · "), fontWeight = FontWeight.Bold)
            Text(step.left, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            step.next?.let {
                Text(tr("remote.next", "step" to it), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Skip(model)
        }
    }
    Section(t("remote.cameras")) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (camera in ride.cameras) {
                FilterChip(
                    selected = camera.on,
                    onClick = { model.command("camera") { put("view", camera.key) } },
                    label = { Text(camera.name) },
                )
            }
        }
    }
    Section(t("remote.signs")) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (sign in ride.signs) {
                FilledTonalButton({ model.command("emote") { put("emote", sign.key) } }) {
                    Text(sign.glyph, fontSize = 22.sp)
                }
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        FilledTonalButton({ model.command("photo") }, Modifier.weight(1f)) { Text("📷 ${t("remote.photo")}") }
        OutlinedButton(
            { ending = true },
            Modifier.weight(1f),
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
        ) { Text(t("remote.end"), textAlign = TextAlign.Center) }
    }
    if (ending) {
        AlertDialog(
            onDismissRequest = { ending = false },
            title = { Text(t("remote.end_ask")) },
            text = { Text(t("remote.end_text")) },
            confirmButton = {
                Button({
                    ending = false
                    model.command("end")
                }) { Text(t("remote.end")) }
            },
            dismissButton = { TextButton({ ending = false }) { Text(t("common.cancel")) } },
        )
    }
}

/** A gear easier or harder: a button large enough for a hand on the bars. */
@Composable
private fun Shifter(sign: String, said: String, modifier: Modifier, onClick: () -> Unit) {
    FilledTonalButton(onClick, modifier.height(64.dp).semantics { contentDescription = said }) {
        Text(sign, fontSize = 28.sp, fontWeight = FontWeight.Bold)
    }
}

/** On to the session's next step: a second press within a moment, as in the game. */
@Composable
private fun Skip(model: AppModel) {
    var armed by remember { mutableStateOf(false) }
    LaunchedEffect(armed) {
        if (armed) {
            delay(CONFIRM_WITHIN_MS)
            armed = false
        }
    }
    if (armed) {
        Button({
            armed = false
            model.command("skip")
        }, Modifier.fillMaxWidth()) { Text(t("remote.skip_confirm"), textAlign = TextAlign.Center) }
    } else {
        OutlinedButton({ armed = true }, Modifier.fillMaxWidth()) { Text(t("remote.skip")) }
    }
}
