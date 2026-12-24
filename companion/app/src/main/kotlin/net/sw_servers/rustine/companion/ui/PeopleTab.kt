package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.FeedRide
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Rider
import net.sw_servers.rustine.companion.t

/** Strava's own pages of athletes: the only address of a rider's the app opens. */
private const val STRAVA = "https://www.strava.com/athletes/"

/** The riders of the server: the rides of those followed, who is followed, who follows. */
@Composable
fun PeopleTab(model: AppModel) {
    var part by rememberSaveable { mutableIntStateOf(0) }
    val parts = listOf(t("people.feed"), t("people.following"), t("people.followers"))
    SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
        parts.forEachIndexed { at, label ->
            SegmentedButton(
                selected = part == at,
                onClick = { part = at },
                shape = SegmentedButtonDefaults.itemShape(at, parts.size),
                icon = {},
            ) { Text(label, maxLines = 1) }
        }
    }
    when (part) {
        0 -> Feed(model)
        1 -> Following(model)
        else -> Followers(model)
    }
}

@Composable
private fun Feed(model: AppModel) {
    val feed = model.feed
    when {
        feed == null -> Waiting()
        feed.isEmpty() -> Quiet(t("people.no_feed"))
        else -> for (ride in feed) FeedCard(model, ride)
    }
}

/** A ride of someone followed, and the bravo to give it. */
@Composable
private fun FeedCard(model: AppModel, ride: FeedRide) {
    Sheet {
        RiderRow(ride.rider, onClick = { model.open(Page.OfRider(ride.rider.username)) })
        Text(ride.title, fontWeight = FontWeight.Bold)
        Text(ride.brief, style = MaterialTheme.typography.bodyMedium)
        ride.route?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        val label = if (ride.bravos.count > 0) "👏 ${t("people.bravo")} · ${ride.bravos.said}" else "👏 ${t("people.bravo")}"
        if (ride.bravos.given) {
            Button({ model.bravo(ride) }) { Text(label) }
        } else {
            FilledTonalButton({ model.bravo(ride) }) { Text(label) }
        }
    }
}

/** Who the rider follows, who they asked, and the search for others. */
@Composable
private fun Following(model: AppModel) {
    var typed by rememberSaveable { mutableStateOf("") }
    OutlinedTextField(
        typed,
        {
            typed = it
            model.search(it)
        },
        Modifier.fillMaxWidth(),
        label = { Text(t("people.search")) },
        leadingIcon = { Icon(Icons.Search, null) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None,
            autoCorrectEnabled = false,
            imeAction = ImeAction.Search,
        ),
    )
    val found = model.found
    if (found != null) {
        if (found.isEmpty()) {
            Quiet(t("people.none_found"))
        } else {
            Sheet {
                for (one in found) {
                    val name = one.rider.username
                    RiderRow(
                        one.rider,
                        line = if (one.followsYou) t("people.follows_you") else null,
                        onClick = { model.open(Page.OfRider(name)) },
                    ) { FollowButton(model, name, one.relation) }
                }
            }
        }
        return
    }
    val circle = model.circle
    if (circle.following.isEmpty() && circle.asked.isEmpty()) {
        Quiet(t("people.nobody_followed"))
    }
    if (circle.following.isNotEmpty()) {
        Sheet {
            for (rider in circle.following) {
                RiderRow(rider, onClick = { model.open(Page.OfRider(rider.username)) })
            }
        }
    }
    if (circle.asked.isNotEmpty()) {
        Section(t("people.waiting")) {
            Sheet {
                for (rider in circle.asked) {
                    RiderRow(rider, onClick = { model.open(Page.OfRider(rider.username)) }) {
                        TextButton({ model.follow(rider.username, on = false) }) { Text(t("common.cancel")) }
                    }
                }
            }
        }
    }
}

/** Where the rider stands with another, as a button: to follow, asked, followed. */
@Composable
fun FollowButton(model: AppModel, username: String, relation: String) {
    when (relation) {
        "following" -> OutlinedButton({ model.follow(username, on = false) }) { Text(t("people.unfollow")) }
        "asked" -> OutlinedButton({ model.follow(username, on = false) }) { Text(t("people.asked")) }
        else -> Button({ model.follow(username, on = true) }) { Text(t("people.follow")) }
    }
}

/** Who follows the rider, and who asks to. */
@Composable
private fun Followers(model: AppModel) {
    val circle = model.circle
    if (circle.requests.isNotEmpty()) {
        Requests(model, circle.requests)
    }
    if (circle.followers.isEmpty()) {
        if (circle.requests.isEmpty()) Quiet(t("people.no_followers"))
        return
    }
    Sheet {
        for (rider in circle.followers) {
            RiderRow(rider, onClick = { model.open(Page.OfRider(rider.username)) }) {
                TextButton({ model.letFollow(rider.username, on = false) }) { Text(t("people.remove")) }
            }
        }
    }
}

/** A rider's card: who they are, what they show of what they achieved, and whether to follow them. */
@Composable
fun RiderPage(model: AppModel) {
    val rider: Rider = model.card ?: run {
        Waiting()
        return
    }
    val open = LocalUriHandler.current
    Sheet {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Avatar(rider.username, rider.name, 72.dp, rider.avatar, pictured = rider.avatar != null)
            Column {
                Text(rider.name, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                Text("@${rider.username}", color = MaterialTheme.colorScheme.onSurfaceVariant)
                val from = listOfNotNull(rider.flag, rider.from, rider.region).joinToString(" · ")
                if (from.isNotEmpty()) Text(from, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
    if (rider.username != model.user?.username) {
        val circle = model.circle
        val relation = when {
            circle.following.any { it.username == rider.username } -> "following"
            circle.asked.any { it.username == rider.username } -> "asked"
            else -> "none"
        }
        FollowButton(model, rider.username, relation)
    }
    if (rider.achieved.isNotEmpty()) {
        Section(t("me.achievements")) {
            Sheet {
                for (one in rider.achieved) {
                    Badge(one.metal, one.name, one.standing)
                }
            }
        }
    }
    rider.stravaUrl?.takeIf { it.startsWith(STRAVA) }?.let { page ->
        OutlinedButton({ open.openUri(page) }, Modifier.fillMaxWidth()) { Text(t("rider.strava")) }
    }
}
