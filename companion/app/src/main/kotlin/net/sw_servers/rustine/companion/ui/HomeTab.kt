package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Rider
import net.sw_servers.rustine.companion.User
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr
import net.sw_servers.rustine.companion.trn

/** How long what the rider is told of shows before it counts as seen. */
private const val SEEN_AFTER_MS = 2500L

/** The first page: who asks to follow, who rides now, what the rider is told of. */
@Composable
fun HomeTab(model: AppModel, user: User) {
    Text(
        tr("home.hello", "name" to user.displayName),
        style = MaterialTheme.typography.headlineSmall,
        fontWeight = FontWeight.Bold,
    )
    UpdateCard(model)
    val requests = model.circle.requests
    if (requests.isNotEmpty()) {
        Requests(model, requests)
    }
    if (model.server.meetups && model.server.social) {
        Meetups(model)
    }
    if (model.server.ridingNow) {
        Section(t("home.riding")) {
            val riding = model.riding
            when {
                riding == null -> Waiting()
                riding.isEmpty() -> Quiet(t("home.nobody_riding"))
                else -> Sheet {
                    for (now in riding) {
                        RiderRow(now.rider, now.line, onClick = { model.open(Page.OfRider(now.rider.username)) })
                    }
                }
            }
        }
    }
    if (model.server.social) {
        Section(t("home.notices")) {
            val notices = model.notices.notices
            if (notices.isEmpty()) {
                Quiet(t("home.no_notices"))
            } else {
                Sheet {
                    for (notice in notices) {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clip(MaterialTheme.shapes.small)
                                .clickable { model.open(Page.OfRider(notice.rider.username)) }
                                .padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            // A dot before what was not seen yet.
                            val dot = if (notice.seen) null else MaterialTheme.colorScheme.primary
                            Box(Modifier.size(8.dp).clip(CircleShape).drawBehind { dot?.let { drawRect(it) } })
                            Text(notice.line, fontWeight = if (notice.seen) FontWeight.Normal else FontWeight.Bold)
                        }
                    }
                }
            }
        }
        // Shown, they are seen: the server mails no more of them.
        LaunchedEffect(model.notices.unseen) {
            if (model.notices.unseen > 0) {
                delay(SEEN_AFTER_MS)
                model.noticesSeen()
            }
        }
    }
}

/** Those who ask to follow the rider: yes, following them back or not, or no. */
@Composable
fun Requests(model: AppModel, requests: List<Rider>) {
    var back by rememberSaveable { mutableStateOf(true) }
    Section(trn("home.requests", requests.size)) {
        Sheet {
            for (rider in requests) {
                RiderRow(rider, onClick = { model.open(Page.OfRider(rider.username)) }) {
                    TextButton({ model.letFollow(rider.username, on = false) }) { Text(t("home.decline")) }
                    Button({ model.letFollow(rider.username, on = true, back = back && model.server.followBack) }) {
                        Text(t("home.accept"))
                    }
                }
            }
            if (model.server.followBack) {
                Row(
                    Modifier.fillMaxWidth().clickable { back = !back },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Switch(back, { back = it })
                    Text(t("home.follow_back"))
                }
            }
        }
    }
}
