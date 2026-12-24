package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Meetup
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Rider
import net.sw_servers.rustine.companion.Road
import net.sw_servers.rustine.companion.Texts
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr
import net.sw_servers.rustine.companion.trn
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

/** The app's language, for dates as its rider reads them. */
private fun locale(): Locale = Locale.forLanguageTag(Texts.catalogue.lang)

/** When something starts, on the phone's clock: the day in words, then the hour. */
private fun whenSaid(startsAt: Long): String {
    val at = Instant.ofEpochSecond(startsAt).atZone(ZoneId.systemDefault())
    val day = DateTimeFormatter.ofPattern("EEEE d MMMM", locale()).format(at)
    val hour = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale()).format(at)
    return "$day · $hour"
}

/** The rides with friends to come, and the way to plan one. */
@Composable
fun Meetups(model: AppModel) {
    Section(t("meetups.title")) {
        val meetups = model.meetups
        when {
            meetups == null -> Waiting()
            meetups.isEmpty() -> Quiet(t("meetups.none"))
            else -> for (meetup in meetups) MeetupCard(model, meetup)
        }
        OutlinedButton({ model.open(Page.NewMeetup) }, Modifier.fillMaxWidth()) { Text(t("meetups.new")) }
    }
}

/** One of them: what, when, where, who, and what the rider says of it. */
@Composable
private fun MeetupCard(model: AppModel, meetup: Meetup) {
    var calling by remember { mutableStateOf(false) }
    Sheet {
        Text(meetup.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
        Text(whenSaid(meetup.startsAt), fontWeight = FontWeight.Bold)
        Text(meetup.where)
        val about = listOfNotNull(
            if (meetup.yours) t("meetups.yours") else tr("meetups.hosted_by", "name" to meetup.host.name),
            trn("meetups.coming", meetup.coming),
            if (meetup.together) t("meetups.together") else null,
        )
        Text(
            about.joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (meetup.open) {
            Text(t("meetups.open"), color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.Bold)
        }
        if (meetup.yours) {
            TextButton({ calling = true }) { Text(t("meetups.call_off")) }
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Said(t(if (meetup.answer == "yes") "meetups.said_yes" else "meetups.yes"), meetup.answer == "yes") {
                    model.answerMeetup(meetup.id, yes = true)
                }
                Said(t(if (meetup.answer == "no") "meetups.said_no" else "meetups.no"), meetup.answer == "no") {
                    model.answerMeetup(meetup.id, yes = false)
                }
            }
        }
    }
    if (calling) {
        AlertDialog(
            onDismissRequest = { calling = false },
            title = { Text(tr("meetups.call_off_ask", "title" to meetup.title)) },
            confirmButton = {
                Button({
                    calling = false
                    model.callOffMeetup(meetup.id)
                }) { Text(t("meetups.call_off")) }
            },
            dismissButton = { TextButton({ calling = false }) { Text(t("meetups.keep")) } },
        )
    }
}

/** An answer to give: the one given stands out. */
@Composable
private fun Said(label: String, given: Boolean, onClick: () -> Unit) {
    if (given) {
        Button(onClick) { Text(label) }
    } else {
        FilledTonalButton(onClick) { Text(label) }
    }
}

/** A ride with friends to plan: its name, its road, its day and hour, who is asked along. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NewMeetupPage(model: AppModel) {
    var title by rememberSaveable { mutableStateOf("") }
    var road by remember { mutableStateOf<Road?>(null) }
    var choosing by remember { mutableStateOf(false) }
    var together by rememberSaveable { mutableStateOf(false) }
    var asked by remember { mutableStateOf(setOf<String>()) }
    // Tomorrow at six in the evening, until said otherwise.
    var day by remember { mutableStateOf(LocalDate.now().plusDays(1)) }
    var hour by remember { mutableStateOf(LocalTime.of(18, 0)) }
    var pickingDay by remember { mutableStateOf(false) }
    var pickingHour by remember { mutableStateOf(false) }
    val startsAt = LocalDateTime.of(day, hour).atZone(ZoneId.systemDefault()).toEpochSecond()
    val chosen = road ?: model.roads.firstOrNull()

    OutlinedTextField(
        title,
        { title = it.take(80) },
        Modifier.fillMaxWidth(),
        label = { Text(t("meetups.name")) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
    )
    Section(t("meetups.road")) {
        Box {
            OutlinedButton({ choosing = true }, Modifier.fillMaxWidth()) { Text(chosen?.name.orEmpty()) }
            DropdownMenu(choosing, { choosing = false }) {
                for (one in model.roads) {
                    DropdownMenuItem(
                        text = { Text(one.name) },
                        onClick = {
                            road = one
                            choosing = false
                        },
                    )
                }
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        OutlinedButton({ pickingDay = true }, Modifier.weight(1f)) {
            Text(DateTimeFormatter.ofPattern("EEE d MMM", locale()).format(day))
        }
        OutlinedButton({ pickingHour = true }, Modifier.weight(1f)) {
            Text(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale()).format(hour))
        }
    }
    Sheet {
        Toggle(t("meetups.together"), together) { together = it }
        Text(
            t("meetups.together_hint"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
    Section(t("meetups.guests")) {
        // Whoever follows the rider, or is followed by them.
        val friends: List<Rider> = (model.circle.following + model.circle.followers).distinctBy { it.username }
        if (friends.isEmpty()) {
            Quiet(t("meetups.no_friends"))
        } else {
            Sheet {
                for (friend in friends) {
                    val name = friend.username
                    Row(
                        Modifier.fillMaxWidth().clickable { asked = if (name in asked) asked - name else asked + name },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(name in asked, { on -> asked = if (on) asked + name else asked - name })
                        Text(listOfNotNull(friend.name, friend.flag).joinToString(" "))
                    }
                }
            }
        }
    }
    val ready = title.isNotBlank() && chosen != null && asked.isNotEmpty() &&
        startsAt > System.currentTimeMillis() / 1000
    Button(
        { chosen?.let { model.proposeMeetup(title.trim(), it, startsAt, together, asked.toList()) } },
        Modifier.fillMaxWidth(),
        enabled = ready,
    ) { Text(t("meetups.propose"), fontWeight = FontWeight.Bold) }

    if (pickingDay) {
        val state = rememberDatePickerState(
            initialSelectedDateMillis = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
        )
        DatePickerDialog(
            onDismissRequest = { pickingDay = false },
            confirmButton = {
                TextButton({
                    state.selectedDateMillis?.let {
                        day = Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()
                    }
                    pickingDay = false
                }) { Text(t("meetups.day")) }
            },
            dismissButton = { TextButton({ pickingDay = false }) { Text(t("common.cancel")) } },
        ) { DatePicker(state) }
    }
    if (pickingHour) {
        val state = rememberTimePickerState(hour.hour, hour.minute, is24Hour = true)
        AlertDialog(
            onDismissRequest = { pickingHour = false },
            text = { TimePicker(state) },
            confirmButton = {
                TextButton({
                    hour = LocalTime.of(state.hour, state.minute)
                    pickingHour = false
                }) { Text(t("meetups.hour")) }
            },
            dismissButton = { TextButton({ pickingHour = false }) { Text(t("common.cancel")) } },
        )
    }
}
