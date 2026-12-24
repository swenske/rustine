package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Page
import net.sw_servers.rustine.companion.Ride
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr
import net.sw_servers.rustine.companion.trn

/** The rider's rides, the latest first: each opens on what it adds up to. */
@Composable
fun RidesTab(model: AppModel) {
    val rides = model.rides
    when {
        rides == null -> Waiting()
        rides.isEmpty() -> Quiet(t("rides.none"))
        else -> {
            for (ride in rides) {
                Sheet(onClick = { model.open(Page.OfRide(ride)) }) {
                    Text(ride.title, fontWeight = FontWeight.Bold)
                    Text(
                        ride.brief,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (ride.bravos > 0) {
                        Text(trn("rides.bravos", ride.bravos), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            if (model.moreRides) {
                OutlinedButton({ model.olderRides() }, Modifier.fillMaxWidth()) { Text(t("rides.older")) }
            }
        }
    }
}

/** A ride: when and how it was ridden, what it adds up to, who cheered. */
@Composable
fun RidePage(model: AppModel, ride: Ride) {
    Text(ride.headline, color = MaterialTheme.colorScheme.onSurfaceVariant)
    ride.route?.let { Text(it, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (pair in ride.figures.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (figure in pair) {
                    Sheet(Modifier.weight(1f)) {
                        Text(
                            figure.name,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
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
    ride.session?.let { session ->
        Sheet {
            Text(session.line, fontWeight = FontWeight.Bold)
            session.erg?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
    if (ride.bravos > 0) {
        val who = model.rideBravos?.who.orEmpty()
        Text(
            if (who.isEmpty()) {
                trn("rides.bravos", ride.bravos)
            } else {
                tr("rides.bravos_who", "who" to who.joinToString(", "))
            },
        )
    }
}
