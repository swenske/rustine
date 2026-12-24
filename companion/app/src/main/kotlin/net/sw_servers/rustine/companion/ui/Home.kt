package net.sw_servers.rustine.companion.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Tab
import net.sw_servers.rustine.companion.t

/**
 * Signed in: the rider's pages, a tab each, and what opens over them (a
 * ride, a rider, what there is to achieve), which the gesture back
 * closes. A pull down reads the page again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Home(model: AppModel) {
    val user = model.user ?: return
    val page = model.page
    BackHandler(page != null) { model.close() }
    // What came of something asked of the game: said over the page, which
    // does not move under the finger.
    val said = remember { SnackbarHostState() }
    LaunchedEffect(Unit) {
        // Read once, then said for as long as a word is: reading it must
        // not take the word away.
        snapshotFlow { model.remoteDone }.filterNotNull().collect { done ->
            model.remoteDoneRead()
            launch { said.showSnackbar(remoteSaid(done)) }
        }
    }
    BackHandler(page == null && model.tab != Tab.Home) { model.show(Tab.Home) }
    Scaffold(
        snackbarHost = { SnackbarHost(said) },
        topBar = {
            TopAppBar(
                title = {
                    val title = when (page) {
                        is Page.OfRide -> page.ride.title
                        is Page.OfRider -> model.card?.name.orEmpty()
                        Page.Achieved -> t("me.achievements")
                        Page.NewMeetup -> t("meetups.new")
                        Page.Notices -> t("about.notices")
                        null -> when (model.tab) {
                            Tab.Home -> null
                            Tab.Rides -> t("tabs.rides")
                            Tab.People -> t("tabs.people")
                            Tab.Remote -> t("remote.title")
                            Tab.Me -> t("tabs.me")
                        }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (title == null) Patch(32.dp)
                        Text(
                            title ?: t("app.name"),
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                },
                navigationIcon = {
                    if (page != null) {
                        IconButton({ model.close() }) { Icon(Icons.Back, t("common.back")) }
                    }
                },
            )
        },
        bottomBar = {
            if (page == null) {
                NavigationBar {
                    Stop(model, Tab.Home, Icons.Home, t("tabs.home"), model.notices.unseen)
                    Stop(model, Tab.Rides, Icons.Rides, t("tabs.rides"))
                    if (model.server.social) {
                        Stop(model, Tab.People, Icons.People, t("tabs.people"), model.circle.requests.size)
                    }
                    if (model.server.remote) {
                        Stop(model, Tab.Remote, Icons.Remote, t("tabs.remote"))
                    }
                    Stop(model, Tab.Me, Icons.Me, t("tabs.me"))
                }
            }
        },
    ) { inner ->
        // A long text scrolls by itself, a line at a time.
        if (page == Page.Notices) {
            NoticesPage(Modifier.padding(inner))
            return@Scaffold
        }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = { model.refresh(pulled = true) },
            modifier = Modifier.padding(inner).fillMaxSize(),
        ) {
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                when (page) {
                    is Page.OfRide -> RidePage(model, page.ride)
                    is Page.OfRider -> RiderPage(model)
                    Page.Achieved -> AchievedPage(model)
                    Page.NewMeetup -> NewMeetupPage(model)
                    Page.Notices -> Unit
                    null -> when (model.tab) {
                        Tab.Home -> HomeTab(model, user)
                        Tab.Rides -> RidesTab(model)
                        Tab.People -> PeopleTab(model)
                        Tab.Remote -> RemoteTab(model)
                        Tab.Me -> MeTab(model, user)
                    }
                }
                model.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        }
    }
}

/** A tab of the bar at the bottom, with how many things wait there. */
@Composable
private fun RowScope.Stop(
    model: AppModel,
    tab: Tab,
    icon: ImageVector,
    label: String,
    waiting: Int = 0,
) {
    NavigationBarItem(
        selected = model.tab == tab,
        onClick = { model.show(tab) },
        icon = {
            BadgedBox(badge = { if (waiting > 0) Badge { Text(waiting.toString()) } }) {
                Icon(icon, null)
            }
        },
        label = { Text(label, maxLines = 1) },
        // The tab shown in ink on the accent's tint, the others quieter.
        colors = NavigationBarItemDefaults.colors(
            selectedIconColor = MaterialTheme.colorScheme.onSurface,
            selectedTextColor = MaterialTheme.colorScheme.onSurface,
            indicatorColor = MaterialTheme.colorScheme.primaryContainer,
            unselectedIconColor = MaterialTheme.colorScheme.onSurfaceVariant,
            unselectedTextColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ),
    )
}

/** A page whose answer has not come yet. */
@Composable
fun Waiting() {
    CircularProgressIndicator(Modifier.padding(24.dp))
}
