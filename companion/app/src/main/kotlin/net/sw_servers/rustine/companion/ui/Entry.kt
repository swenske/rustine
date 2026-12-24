package net.sw_servers.rustine.companion.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Reached
import net.sw_servers.rustine.companion.t
import net.sw_servers.rustine.companion.tr
import net.sw_servers.rustine.companion.trn

/**
 * A screen on the way into the app: the patch and the app's name over the
 * website's hills, then a sheet of paper with what the screen asks.
 */
@Composable
private fun Entry(model: AppModel, title: String?, content: @Composable ColumnScope.() -> Unit) {
    Landscape {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Patch(72.dp)
            Spacer(Modifier.height(8.dp))
            Text(
                t("app.name"),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.onBackground,
            )
            Spacer(Modifier.height(20.dp))
            Surface(
                Modifier.widthIn(max = 480.dp).fillMaxWidth(),
                shape = MaterialTheme.shapes.large,
                color = MaterialTheme.colorScheme.surface,
                shadowElevation = 6.dp,
            ) {
                Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (title != null) {
                        Text(title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    }
                    content()
                    model.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                }
            }
            // A newer app, which a server may ask for before it lets in.
            if (model.update != null) {
                Spacer(Modifier.height(16.dp))
                Column(Modifier.widthIn(max = 480.dp)) { UpdateCard(model) }
            }
        }
    }
}

/** The button a screen is for; a turning wheel while the server is asked. */
@Composable
private fun Go(label: String, enabled: Boolean, busy: Boolean, onClick: () -> Unit) {
    Button(onClick, Modifier.fillMaxWidth(), enabled = enabled && !busy) {
        if (busy) {
            CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
        } else {
            Text(label, fontWeight = FontWeight.Bold)
        }
    }
}

/** The app opens: who is signed in is asked; said where the server is silent. */
@Composable
fun Opening(model: AppModel) {
    Entry(model, null) {
        if (model.error == null) {
            CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
        } else {
            Go(t("common.retry"), enabled = true, busy = model.busy) { model.start() }
        }
    }
}

/** The choice of a server: the directory's, or an address typed. */
@Composable
fun Servers(model: AppModel) {
    var address by rememberSaveable { mutableStateOf("") }
    Entry(model, t("server.title")) {
        Text(t("server.intro"))
        model.directory?.let { listed ->
            Text(
                trn("server.listed", listed.size),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            for (instance in listed) {
                Surface(
                    Modifier
                        .fillMaxWidth()
                        .clickable(enabled = !model.busy) { model.choose(instance.url) },
                    shape = MaterialTheme.shapes.medium,
                    color = MaterialTheme.colorScheme.surfaceContainer,
                ) {
                    Column(Modifier.padding(14.dp)) {
                        Text(instance.name, fontWeight = FontWeight.Bold)
                        Text(
                            "@${instance.handle}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        if (instance.description.isNotBlank()) {
                            Text(instance.description, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
            HorizontalDivider()
        }
        val go = { if (address.isNotBlank()) model.choose(address) }
        OutlinedTextField(
            address,
            { address = it },
            Modifier.fillMaxWidth(),
            label = { Text(t(if (model.directory != null) "server.other" else "server.address")) },
            placeholder = { Text("rustine.example.org") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None,
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.Uri,
                imeAction = ImeAction.Go,
            ),
            keyboardActions = KeyboardActions(onGo = { go() }),
        )
        Go(t("server.go"), enabled = address.isNotBlank(), busy = model.busy, onClick = go)
    }
}

/** A server that did not prove who it should be: the player's to decide. */
@Composable
fun Warned(model: AppModel, server: Reached) {
    val warning = server.warning ?: return
    AlertDialog(
        onDismissRequest = { model.leaveWarned() },
        title = { Text(warning.title) },
        text = { Text(warning.text) },
        confirmButton = { Button({ model.leaveWarned() }) { Text(warning.leave) } },
        dismissButton = { TextButton({ model.trustAnyway() }) { Text(warning.goOn) } },
    )
}

/** The password, on the server reached. */
@Composable
fun SignIn(model: AppModel) {
    val server = model.reached ?: return
    var username by rememberSaveable { mutableStateOf(model.started.username.orEmpty()) }
    // Never saved with the screen's state: typed again after the app was let go.
    var password by remember { mutableStateOf("") }
    var shown by remember { mutableStateOf(false) }
    val open = LocalUriHandler.current
    val ready = username.isNotBlank() && password.isNotEmpty() && server.tooOld == null
    val go = { if (ready) model.signIn(username, password) }
    Entry(model, t("sign_in.title")) {
        Column {
            Text(server.name, fontWeight = FontWeight.Bold)
            Text(
                server.url,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        server.line?.let {
            val official = server.standing == "official" || server.standing == "listed"
            Text(
                it,
                style = MaterialTheme.typography.bodySmall,
                color = if (official) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (server.unencrypted) {
            Text(t("sign_in.unencrypted"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
        }
        server.tooOld?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        OutlinedTextField(
            username,
            { username = it },
            Modifier.fillMaxWidth().semantics { contentType = ContentType.Username },
            label = { Text(t("sign_in.username")) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None,
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.Ascii,
                imeAction = ImeAction.Next,
            ),
        )
        OutlinedTextField(
            password,
            { password = it },
            Modifier.fillMaxWidth().semantics { contentType = ContentType.Password },
            label = { Text(t("sign_in.password")) },
            singleLine = true,
            visualTransformation = if (shown) VisualTransformation.None else PasswordVisualTransformation(),
            trailingIcon = {
                TextButton({ shown = !shown }) {
                    Text(t(if (shown) "sign_in.hide" else "sign_in.show"))
                }
            },
            keyboardOptions = KeyboardOptions(
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.Password,
                imeAction = ImeAction.Go,
            ),
            keyboardActions = KeyboardActions(onGo = { go() }),
        )
        Go(t("sign_in.go"), enabled = ready, busy = model.busy, onClick = go)
        if (server.registration == "approval") {
            TextButton({ open.openUri("${server.url}/inscription") }, Modifier.fillMaxWidth()) {
                Text(t("sign_in.no_account"), textAlign = TextAlign.Center)
            }
        }
        TextButton({ model.changeServer() }, Modifier.fillMaxWidth(), enabled = !model.busy) {
            Text(t("sign_in.change_server"))
        }
    }
}

/** The second factor: an app's code or a recovery code, or a security key in a browser. */
@Composable
fun SecondFactor(model: AppModel) {
    var code by remember { mutableStateOf("") }
    var trust by rememberSaveable { mutableStateOf(true) }
    val open = LocalUriHandler.current
    val approval = model.approval
    // The page a security key approves the sign-in on, opened once.
    LaunchedEffect(approval?.url) {
        approval?.let { open.openUri(it.url) }
    }
    val go = { if (code.isNotBlank()) model.giveCode(code, trust) }
    Entry(model, t("second.title")) {
        OutlinedTextField(
            code,
            { code = it },
            Modifier.fillMaxWidth().semantics { contentType = ContentType.SmsOtpCode },
            label = { Text(t("second.code")) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None,
                autoCorrectEnabled = false,
                keyboardType = KeyboardType.Ascii,
                imeAction = ImeAction.Go,
            ),
            keyboardActions = KeyboardActions(onGo = { go() }),
        )
        Row(
            Modifier.fillMaxWidth().clickable { trust = !trust },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Checkbox(trust, { trust = it })
            Text(t("second.trust"))
        }
        Go(t("second.go"), enabled = code.isNotBlank(), busy = model.busy, onClick = go)
        if ("passkey" in model.methods) {
            OutlinedButton({ model.useKey(trust) }, Modifier.fillMaxWidth(), enabled = !model.busy) {
                Text(t("second.use_key"))
            }
        }
        approval?.let {
            Text(tr("second.key_waiting", "code" to it.code), fontWeight = FontWeight.Bold)
        }
        Text(
            t("second.lost"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        TextButton({ model.backToPassword() }, Modifier.fillMaxWidth(), enabled = !model.busy) {
            Text(t("second.back"))
        }
    }
}
