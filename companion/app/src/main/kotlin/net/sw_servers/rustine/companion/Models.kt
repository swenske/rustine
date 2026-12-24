package net.sw_servers.rustine.companion

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// What the library answers (`crates/companion/src/ask.rs`), and the
// server's own types as it hands them on (`crates/net`): only what the
// app reads of them.

/** Where the app opens. */
@Serializable
data class Started(
    val server: String? = null,
    val username: String? = null,
    @SerialName("signed_in") val signedIn: Boolean = false,
    val lang: String = "en",
    /** Whether there is a directory to choose a server from. */
    val directory: Boolean = false,
    val version: String = "",
    /** Where the source of exactly this version is. */
    val source: String? = null,
)

/** A server of the directory. */
@Serializable
data class Instance(
    val handle: String,
    val name: String,
    val url: String,
    val description: String = "",
)

/** A server that did not prove who it should be: the player's to decide. */
@Serializable
data class Warning(
    val title: String,
    val text: String,
    @SerialName("go_on") val goOn: String,
    val leave: String,
)

/** A server reached: who it is, and what the app makes of it. */
@Serializable
data class Reached(
    val url: String,
    val name: String,
    val handle: String? = null,
    val version: String = "",
    val standing: String = "",
    /** What to say of its standing, where there is something to say. */
    val line: String? = null,
    val warning: Warning? = null,
    val registration: String = "closed",
    val unencrypted: Boolean = false,
    /** Why this app is too old for it, where it is. */
    @SerialName("too_old") val tooOld: String? = null,
)

/** A rider's account, as its owner sees it. */
@Serializable
data class User(
    val username: String,
    @SerialName("display_name") val displayName: String,
    @SerialName("is_admin") val isAdmin: Boolean = false,
    val country: String? = null,
    val region: String? = null,
    val avatar: Long? = null,
    val lang: String? = null,
)

/** What the server signed in to offers. */
@Serializable
data class Server(
    val url: String? = null,
    val name: String? = null,
    val handle: String? = null,
    /** Riders follow each other and give bravos there. */
    val social: Boolean = false,
    @SerialName("riding_now") val ridingNow: Boolean = false,
    @SerialName("follow_back") val followBack: Boolean = false,
    val achievements: Boolean = false,
    /** It relays between the rider's game and this phone, its remote. */
    val remote: Boolean = false,
    /** Its riders agree on rides with friends beforehand. */
    val meetups: Boolean = false,
)

/** Where a sign-in stands: `in`, `code` (a second factor wanted) or `waiting`. */
@Serializable
data class SignedIn(
    val step: String,
    val user: User? = null,
    val lang: String? = null,
    val server: Server = Server(),
    val methods: List<String> = emptyList(),
)

@Serializable
data class Me(val user: User, val lang: String, val server: Server = Server())

/** A sign-in to approve with a security key, in a browser. */
@Serializable
data class Approval(val url: String, val code: String)

// What the pages show, worded by the library as the game words it
// (`crates/companion/src/views.rs`).

/** A rider, as a list shows them; on their card, with what they say of themselves. */
@Serializable
data class Rider(
    val username: String,
    val name: String,
    /** Their country's name, and its flag. */
    val from: String? = null,
    val flag: String? = null,
    val region: String? = null,
    @SerialName("strava_url") val stravaUrl: String? = null,
    val avatar: Long? = null,
    val achieved: List<Achieved> = emptyList(),
)

/** One thing a rider achieved, as their card shows it. */
@Serializable
data class Achieved(val key: String, val name: String, val metal: String = "locked", val standing: String? = null)

/** One thing a ride adds up to, or shows now: its name, a number, its unit. */
@Serializable
data class Figure(val name: String, val value: String, val unit: String = "", val key: String = "")

/** The session a ride followed, as the server judged it. */
@Serializable
data class SessionLines(val line: String, val erg: String? = null)

/** One of the rider's own rides. */
@Serializable
data class Ride(
    val id: Long,
    val title: String,
    val brief: String,
    val headline: String,
    val route: String? = null,
    val figures: List<Figure> = emptyList(),
    val session: SessionLines? = null,
    val bravos: Int = 0,
    @SerialName("started_at") val startedAt: Long = 0,
)

/** The bravos a ride was given. */
@Serializable
data class Bravos(
    val count: Int = 0,
    val said: String = "0",
    val given: Boolean = false,
    val who: List<String> = emptyList(),
)

/** A ride of someone followed. */
@Serializable
data class FeedRide(
    val id: Long,
    val rider: Rider,
    val title: String,
    val brief: String,
    val route: String? = null,
    val bravos: Bravos = Bravos(),
)

/** Who the rider follows and who follows them, and what waits for a yes. */
@Serializable
data class Circle(
    val following: List<Rider> = emptyList(),
    val asked: List<Rider> = emptyList(),
    val followers: List<Rider> = emptyList(),
    val requests: List<Rider> = emptyList(),
)

/** A rider a search found: `none`, `asked` or `following`. */
@Serializable
data class Found(
    val rider: Rider,
    val relation: String = "none",
    @SerialName("follows_you") val followsYou: Boolean = false,
)

/** One thing the rider is told of. */
@Serializable
data class Notice(
    val id: Long,
    val kind: String,
    val line: String,
    val rider: Rider,
    val seen: Boolean = false,
)

@Serializable
data class Notices(val unseen: Int = 0, val notices: List<Notice> = emptyList())

/** Someone followed who rides now, and where. */
@Serializable
data class Riding(val rider: Rider, val line: String)

/** One thing there is to achieve, as the rider stands. */
@Serializable
data class Achievement(
    val key: String,
    val name: String,
    val takes: String,
    val tier: Int = 0,
    val tiers: Int = 1,
    /** What its badge is cast in, once reached. */
    val metal: String? = null,
    val stars: Boolean = false,
    val standing: String? = null,
    val progress: String? = null,
)

@Serializable
data class Achievements(
    val got: Int = 0,
    val of: Int = 0,
    val achievements: List<Achievement> = emptyList(),
)

// The remote (`crates/companion/src/remote.rs`).

/** A camera of the game, and whether it is the one in use. */
@Serializable
data class Camera(val key: String, val name: String, val on: Boolean = false)

/** A sign to send those riding together. */
@Serializable
data class Sign(val key: String, val glyph: String)

/** The step of a session a ride is in, as the game's HUD words it. */
@Serializable
data class Step(
    val session: String = "",
    val step: String = "",
    val target: String = "",
    val left: String = "",
    val next: String? = null,
)

/** The ride on, as the remote shows it. */
@Serializable
data class RemoteRide(
    val route: String = "",
    val time: String = "",
    val figures: List<Figure> = emptyList(),
    val cameras: List<Camera> = emptyList(),
    val signs: List<Sign> = emptyList(),
    /** The gear, where the trainer has gears. */
    val gear: String? = null,
    val step: Step? = null,
)

/**
 * What the remote shows: where its line to the server stands (`off`,
 * `connecting`, `on`, `unsupported`, `refused`), the ride on if one is,
 * and what came of something asked, said once.
 */
@Serializable
data class RemoteSeen(
    val link: String = "off",
    val game: Boolean = false,
    val riding: Boolean = false,
    val ride: RemoteRide? = null,
    val done: String? = null,
)

// Notifications (`crates/companion/src/push.rs`).

/** The server's key where it pushes notifications, and whether this phone subscribed. */
@Serializable
data class PushState(val key: String? = null, val on: Boolean = false)

/** What Android's push service is to be asked with. */
@Serializable
data class PushBegun(val key: String, val name: String)

/** Of what the rider's phones are told, a kind at a time. */
@Serializable
data class PushKinds(
    val follows: Boolean = true,
    val bravos: Boolean = true,
    val firsts: Boolean = true,
    val riding: Boolean = true,
    val meetups: Boolean = true,
)

// Rides with friends (`rustine_net::meetups`, worded in `views.rs`).

/** A rider asked along, and what they said: `invited`, `yes` or `no`. */
@Serializable
data class Guest(
    val username: String,
    val name: String,
    val flag: String? = null,
    val answer: String = "invited",
)

/** A ride with friends, as its host and its guests see it. */
@Serializable
data class Meetup(
    val id: Long,
    val title: String,
    /** The road's name. */
    val where: String = "",
    @SerialName("starts_at") val startsAt: Long = 0,
    val host: Rider,
    val together: Boolean = false,
    /** Whether the rider hosts it; else what they said, as a guest. */
    val yours: Boolean = false,
    val answer: String? = null,
    val guests: List<Guest> = emptyList(),
    val coming: Int = 1,
    /** It is time to go there, for who goes. */
    val open: Boolean = false,
)

/** A road a meetup may be on: its room, its name, and none for the track. */
@Serializable
data class Road(val room: String, val name: String, val route: String? = null)

/** A newer app, as the build's releases announce it. */
@Serializable
data class Update(val version: String, val notes: String = "", val size: Long = 0)

/** Where a newer app was downloaded to, and how much of it has come. */
@Serializable
data class Fetched(val path: String)

@Serializable
data class Received(val received: Long = 0)

/** How installing a newer app goes. */
sealed interface Updating {
    data object No : Updating
    data class Downloading(val percent: Int) : Updating

    /** Android has it, and asks the rider. */
    data object Handed : Updating

    /** It did not go through: why, for the rider. */
    data class Said(val text: String) : Updating
}
