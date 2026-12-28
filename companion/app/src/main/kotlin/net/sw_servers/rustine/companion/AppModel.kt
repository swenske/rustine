package net.sw_servers.rustine.companion

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import android.app.Application
import android.os.SystemClock
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.io.File

/** How long before a newer app is asked for again, milliseconds. */
private const val UPDATE_EVERY_MS = 10 * 60_000L

/** Which screen is up. */
enum class Screen {
    /** The app opens: who is signed in is asked. */
    Opening,

    /** The choice of a server. */
    Server,
    SignIn,

    /** A second factor is wanted. */
    Second,

    /** Signed in. */
    Home,
}

/** The pages of who is signed in. */
enum class Tab { Home, Rides, People, Remote, Me }

/** A page opened over the tabs, which the gesture back closes. */
sealed interface Page {
    data class OfRide(val ride: Ride) : Page
    data class OfRider(val username: String) : Page
    data object Achieved : Page

    /** A ride with friends to plan. */
    data object NewMeetup : Page

    /** What the app is made of, and under which licences. */
    data object Notices : Page
}

/**
 * What the app holds whatever screen shows it: who is signed in and
 * where, and the way there. It asks the library ([ask]) and the screens
 * draw what it says.
 */
class AppModel(app: Application) : AndroidViewModel(app) {
    var screen by mutableStateOf(Screen.Opening)
        private set

    /** Something is asked of the server: the screens wait. */
    var busy by mutableStateOf(false)
        private set

    /** What went wrong last, worded for the player. */
    var error by mutableStateOf<String?>(null)
        private set

    var started by mutableStateOf(Started())
        private set

    /** The directory's servers; none before it was read. */
    var directory by mutableStateOf<List<Instance>?>(null)
        private set

    /** The server to sign in to. */
    var reached by mutableStateOf<Reached?>(null)
        private set

    /** A server that did not prove who it should be, until the player decided. */
    var warned by mutableStateOf<Reached?>(null)
        private set

    var user by mutableStateOf<User?>(null)
        private set

    /** The second factors the account takes. */
    var methods by mutableStateOf<List<String>>(emptyList())
        private set

    /** The page a security key approves the sign-in on, once asked for. */
    var approval by mutableStateOf<Approval?>(null)
        private set

    private var looking: Job? = null

    /** What the server signed in to offers. */
    var server by mutableStateOf(Server())
        private set

    var tab by mutableStateOf(Tab.Home)
        private set

    /** The page opened over the tabs, if one is. */
    var page by mutableStateOf<Page?>(null)
        private set

    /** Who of those followed rides now; nothing before it was asked. */
    var riding by mutableStateOf<List<Riding>?>(null)
        private set

    var notices by mutableStateOf(Notices())
        private set

    var circle by mutableStateOf(Circle())
        private set

    /** The rider's rides, the latest first; none before they were asked for. */
    var rides by mutableStateOf<List<Ride>?>(null)
        private set

    /** Whether older rides may be asked for. */
    var moreRides by mutableStateOf(false)
        private set

    /** Who gave the ride opened a bravo. */
    var rideBravos by mutableStateOf<Bravos?>(null)
        private set

    var feed by mutableStateOf<List<FeedRide>?>(null)
        private set

    /** What a search of riders found; nothing before one was made. */
    var found by mutableStateOf<List<Found>?>(null)
        private set

    /** The card of the rider opened. */
    var card by mutableStateOf<Rider?>(null)
        private set

    var achievements by mutableStateOf<Achievements?>(null)
        private set

    /** A page is being read again, at the rider's pull. */
    var refreshing by mutableStateOf(false)
        private set

    private var searching: Job? = null

    /** The rides with friends the rider hosts or is asked along to. */
    var meetups by mutableStateOf<List<Meetup>?>(null)
        private set

    /** The roads one may be on. */
    var roads by mutableStateOf<List<Road>>(emptyList())
        private set

    /** What the remote shows, while its tab is up. */
    var remote by mutableStateOf(RemoteSeen())
        private set

    /** What came of the last thing asked of the game, until it is read. */
    var remoteDone by mutableStateOf<String?>(null)
        private set

    private var listening: Job? = null

    /** The remote's line being let go: another opens only after. */
    private var closing: Job? = null

    /** Whether this phone is told of what happens, and of what. */
    var push by mutableStateOf(PushState())
        private set

    var pushKinds by mutableStateOf(PushKinds())
        private set

    /** A newer app, where the build's releases have one. */
    var update by mutableStateOf<Update?>(null)
        private set

    /** How installing it goes. */
    var updating by mutableStateOf<Updating>(Updating.No)
        private set

    init {
        start()
    }

    /** When a newer app was last asked for, on the phone's own clock. */
    private var askedAt: Long? = null

    /**
     * The app shows, opened or come back to: whether a newer one is out
     * is asked, now and then. Asking when it starts is not enough:
     * Android keeps an app alive behind the others for days.
     */
    fun shown() {
        if (update != null || updating is Updating.Downloading || updating is Updating.Handed) return
        val now = SystemClock.elapsedRealtime()
        if (askedAt?.let { now - it < UPDATE_EVERY_MS } == true) return
        askedAt = now
        load { update = ask<Update?>("update_check") }
    }

    /**
     * The rider takes the newer app: downloaded and checked by the
     * library, then handed to Android, which asks them and installs it.
     * Where Android does not let this app install apps yet, its page for
     * that first.
     */
    fun installUpdate() {
        val offered = update ?: return
        if (updating is Updating.Downloading || updating is Updating.Handed) return
        val context = getApplication<Application>()
        if (!Installer.allowed(context)) {
            Installer.askLeave(context)
            updating = Updating.Said(t("update.sources"))
            return
        }
        updating = Updating.Downloading(0)
        viewModelScope.launch {
            val progress = launch {
                while (true) {
                    delay(300)
                    val received = ask<Received>("update_progress").received
                    if (offered.size > 0) {
                        updating = Updating.Downloading((received * 100 / offered.size).toInt().coerceIn(0, 100))
                    }
                }
            }
            try {
                val fetched = ask<Fetched>("update_fetch")
                progress.cancel()
                updating = Updating.Handed
                withContext(Dispatchers.IO) {
                    Installer.hand(context, File(fetched.path)) { outcome ->
                        updating = when (outcome) {
                            // Their no is no fault: the offer stays as it was.
                            Installer.Outcome.Aborted -> Updating.No
                            Installer.Outcome.Conflict -> Updating.Said(t("update.conflict"))
                            Installer.Outcome.Failed -> Updating.Said(t("update.refused"))
                        }
                    }
                }
            } catch (failed: Failed) {
                progress.cancel()
                updating = Updating.Said(failed.message ?: t("update.refused"))
            } catch (_: Exception) {
                progress.cancel()
                updating = Updating.Said(t("update.refused"))
            }
        }
    }

    /** Runs [work] unless something runs already; what fails is said. */
    private fun run(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                work()
            } catch (failed: Failed) {
                took(failed)
            } finally {
                busy = false
            }
        }
    }

    private suspend fun took(failed: Failed) {
        error = failed.message
        when {
            failed.sessionOver -> {
                user = null
                forget()
                toSignIn()
            }
            failed.expired -> {
                approval = null
                screen = Screen.SignIn
            }
        }
    }

    /** The app opens: on who is signed in, else on the way to sign in. */
    fun start() = run {
        started = ask("start")
        if (started.signedIn) {
            entered(ask<Me>("me"))
        } else {
            toSignIn()
        }
    }

    private fun entered(me: Me) {
        user = me.user
        server = me.server
        Texts.speak(me.lang)
        tab = Tab.Home
        page = null
        screen = Screen.Home
        refresh()
        resubscribe()
    }

    /**
     * The phone subscribed before asks its address again when the app
     * opens: the push service may have changed it.
     */
    private fun resubscribe() = load {
        push = ask("push_state")
        if (push.on && push.key != null) {
            try {
                subscribe()
            } catch (_: Exception) {
                // The next time the app opens.
            }
        }
    }

    private suspend fun subscribe() {
        val context = getApplication<Application>()
        val begun = ask<PushBegun>("push_begin")
        val address = Push.register(context, begun.key, begun.name)
        push = ask("push_subscribe") { put("endpoint", address) }
        Push.channels(context)
        pushKinds = ask("push_settings")
    }

    /** The rider says yes to notifications on this phone. */
    fun pushOn() = load {
        try {
            subscribe()
        } catch (failed: Failed) {
            throw failed
        } catch (refused: Push.Refused) {
            error = tr("push.refused", "why" to refused.why)
        } catch (_: Push.Silent) {
            error = t("push.silent")
        } catch (e: Exception) {
            error = tr("push.failed", "why" to (e.message ?: e.javaClass.simpleName))
        }
    }

    /** Or no. */
    fun pushOff() = load { push = ask("push_unsubscribe") }

    /** A kind of notification, on or off, for every phone of the account. */
    fun pushKind(kind: String, on: Boolean) = load {
        pushKinds = ask("push_set") { put(kind, on) }
    }

    /** Something the screens have to say that no request failed with. */
    fun say(text: String) {
        error = text
    }

    /** Asks without making the screens wait; what fails is said. */
    private fun load(work: suspend () -> Unit): Job = viewModelScope.launch {
        try {
            work()
        } catch (failed: Failed) {
            took(failed)
        }
    }

    /** Nothing of who was signed in stays for who signs in next. */
    private fun forget() {
        riding = null
        notices = Notices()
        circle = Circle()
        rides = null
        meetups = null
        feed = null
        found = null
        card = null
        achievements = null
        page = null
        push = PushState()
        hangUp()
    }

    /** Reads the tab shown again, and what every tab counts. */
    fun refresh(pulled: Boolean = false) {
        if (pulled) refreshing = true
        load {
            try {
                if (server.social) {
                    notices = ask("notices")
                    circle = ask("circle")
                }
                when (tab) {
                    Tab.Home -> {
                        if (server.meetups) meetups = ask("meetups")
                        riding = ask("riding")
                    }
                    Tab.Rides -> readRides()
                    Tab.People -> feed = ask("feed")
                    Tab.Me -> if (server.achievements) achievements = ask("achievements")
                    Tab.Remote -> {}
                }
            } finally {
                refreshing = false
            }
        }
    }

    fun show(tab: Tab) {
        this.tab = tab
        error = null
        refresh()
        if (tab != Tab.Remote) hangUp()
    }

    /**
     * The remote is shown: its line to the server opens, and what it says
     * is read for as long as the tab is up and the app in front.
     */
    fun listen() {
        if (listening?.isActive == true || tab != Tab.Remote || user == null) return
        val before = closing
        listening = load {
            before?.join()
            took(ask<RemoteSeen>("remote_open"))
            while (true) {
                // A line that is not open says nothing: no hurry to ask again.
                if (remote.link == "off" || remote.link == "unsupported" || remote.link == "refused") {
                    delay(REMOTE_IDLE_MS)
                }
                took(ask<RemoteSeen>("remote_next") { put("wait_ms", REMOTE_WAIT_MS) })
            }
        }
    }

    /** The remote is shown no more: its line is let go. */
    fun hangUp() {
        val job = listening ?: return
        listening = null
        job.cancel()
        remote = RemoteSeen()
        closing = viewModelScope.launch {
            try {
                tell("remote_close")
            } catch (_: Failed) {
            }
        }
    }

    private fun took(seen: RemoteSeen) {
        remote = seen
        seen.done?.let { remoteDone = it }
    }

    fun remoteDoneRead() {
        remoteDone = null
    }

    /** Asks the game for something: `camera`, `emote`, `shift`, `skip`, `photo`, `end`. */
    fun command(what: String, fill: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit = {}) = load {
        tell("remote_send") {
            put("command", kotlinx.serialization.json.buildJsonObject {
                put("do", what)
                fill()
            })
        }
    }

    fun open(page: Page) {
        this.page = page
        error = null
        when (page) {
            is Page.OfRide -> {
                rideBravos = null
                if (page.ride.bravos > 0) load { rideBravos = ask("ride_bravos") { put("id", page.ride.id) } }
            }
            is Page.OfRider -> {
                card = null
                load { card = ask("rider") { put("username", page.username) } }
            }
            Page.Achieved -> if (achievements == null) load { achievements = ask("achievements") }
            Page.NewMeetup -> load {
                roads = ask("meetup_roads")
                circle = ask("circle")
            }
            Page.Notices -> Unit
        }
    }

    /** The rider plans a ride with friends. */
    fun proposeMeetup(title: String, road: Road, startsAt: Long, together: Boolean, guests: List<String>) = load {
        val made = ask<Meetup>("meetup_new") {
            put("title", title)
            put("room", road.room)
            road.route?.let { put("route", it) }
            put("starts_at", startsAt)
            put("together", together)
            put("guests", kotlinx.serialization.json.JsonArray(guests.map { kotlinx.serialization.json.JsonPrimitive(it) }))
        }
        meetups = (meetups.orEmpty() + made).sortedBy { it.startsAt }
        page = null
    }

    /** They say whether they come to one. */
    fun answerMeetup(id: Long, yes: Boolean) = load {
        val said = ask<Meetup>("meetup_answer") {
            put("id", id)
            put("yes", yes)
        }
        meetups = meetups?.map { if (it.id == id) said else it }
    }

    /** They call one of their own off. */
    fun callOffMeetup(id: Long) = load {
        tell("meetup_call_off") { put("id", id) }
        meetups = meetups?.filter { it.id != id }
    }

    fun close() {
        page = null
    }

    private suspend fun readRides() {
        val read = ask<List<Ride>>("rides")
        rides = read
        moreRides = read.size >= PAGE
    }

    /** The rides before the oldest shown. */
    fun olderRides() = load {
        val shown = rides.orEmpty()
        val before = shown.lastOrNull()?.startedAt ?: return@load
        val read = ask<List<Ride>>("rides") { put("before", before) }
        rides = shown + read
        moreRides = read.size >= PAGE
    }

    /** The rider saw what they were told of. */
    fun noticesSeen() = load {
        if (notices.unseen > 0) notices = ask("notices_seen")
    }

    /** Gives a ride of the feed a bravo, or takes it back. */
    fun bravo(ride: FeedRide) = load {
        val bravos = ask<Bravos>("bravo") {
            put("id", ride.id)
            put("on", !ride.bravos.given)
        }
        feed = feed?.map { if (it.id == ride.id) it.copy(bravos = bravos) else it }
    }

    /** Riders by name, a moment after the last letter typed. */
    fun search(typed: String) {
        searching?.cancel()
        if (typed.trim().length < SEARCH_MIN_CHARS) {
            found = null
            return
        }
        searching = load {
            delay(SEARCH_AFTER_MS)
            found = ask("search") { put("q", typed) }
        }
    }

    /** Asks to follow a rider, or follows them no more. */
    fun follow(username: String, on: Boolean) = load {
        circle = ask("follow") {
            put("username", username)
            put("on", on)
        }
        found = found?.map {
            if (it.rider.username != username) it else it.copy(relation = relationWith(username))
        }
    }

    private fun relationWith(username: String) = when {
        circle.following.any { it.username == username } -> "following"
        circle.asked.any { it.username == username } -> "asked"
        else -> "none"
    }

    /** Says yes to a rider who asked to follow, following them back or not; or no. */
    fun letFollow(username: String, on: Boolean, back: Boolean = false) = load {
        circle = ask("let_follow") {
            put("username", username)
            put("on", on)
            put("back", back)
        }
        notices = ask("notices")
    }

    /** To the sign-in of the server remembered, else to the choice of one. */
    private suspend fun toSignIn() {
        val server = reached?.url ?: started.server
        if (server == null) {
            toServers()
            return
        }
        try {
            took(ask<Reached>("reach") { put("server", server) })
        } catch (failed: Failed) {
            // Not reached: another may be chosen, or this one again.
            toServers()
            error = failed.message
        }
    }

    private suspend fun toServers() {
        screen = Screen.Server
        if (started.directory && directory == null) {
            // The address can still be typed where the directory is silent.
            directory = try {
                ask<List<Instance>>("directory")
            } catch (failed: Failed) {
                error = failed.message
                null
            }
        }
    }

    private fun took(server: Reached) {
        if (server.warning != null) {
            warned = server
        } else {
            reached = server
            screen = Screen.SignIn
        }
    }

    /** A server typed or picked. */
    fun choose(server: String) = run { took(ask<Reached>("reach") { put("server", server.trim()) }) }

    /** The player goes on with a server that did not prove who it should be. */
    fun trustAnyway() = run {
        tell("trust_anyway")
        reached = warned?.copy(warning = null)
        warned = null
        screen = Screen.SignIn
    }

    fun leaveWarned() {
        warned = null
    }

    fun changeServer() = run {
        reached = null
        toServers()
    }

    fun signIn(username: String, password: String) = run {
        took(ask<SignedIn>("sign_in") {
            put("username", username)
            put("password", password)
        })
    }

    private fun took(signedIn: SignedIn) {
        when (signedIn.step) {
            "in" -> {
                approval = null
                signedIn.user?.let { entered(Me(it, signedIn.lang ?: Texts.catalogue.lang, signedIn.server)) }
            }
            "code" -> {
                methods = signedIn.methods
                approval = null
                screen = Screen.Second
            }
        }
    }

    fun giveCode(code: String, remember: Boolean) = run {
        took(ask<SignedIn>("code") {
            put("code", code)
            put("remember", remember)
        })
    }

    /** A security key instead: its page, then a look every two seconds. */
    fun useKey(remember: Boolean) = run {
        approval = ask<Approval>("browser") { put("remember", remember) }
        looking?.cancel()
        looking = viewModelScope.launch {
            while (approval != null && screen == Screen.Second) {
                delay(LOOK_EVERY_MS)
                try {
                    took(ask<SignedIn>("wait"))
                } catch (failed: Failed) {
                    took(failed)
                }
            }
        }
    }

    /** Gives the second factor up: the password again. */
    fun backToPassword() = run {
        approval = null
        tell("leave")
        screen = Screen.SignIn
    }

    fun signOut() = run {
        tell("sign_out")
        user = null
        forget()
        toSignIn()
    }

    fun dismissError() {
        error = null
    }

    private companion object {
        const val LOOK_EVERY_MS = 2000L

        /** As many rides as the library reads at once (`ask.rs`). */
        const val PAGE = 30

        /** As few letters as a search takes (`rustine_net::social`). */
        const val SEARCH_MIN_CHARS = 2
        const val SEARCH_AFTER_MS = 350L

        /** How long a look at the remote's line waits for it to say something. */
        const val REMOTE_WAIT_MS = 1000L
        const val REMOTE_IDLE_MS = 2000L
    }
}
