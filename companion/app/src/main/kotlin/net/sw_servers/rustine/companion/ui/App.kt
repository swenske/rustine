package net.sw_servers.rustine.companion.ui

import androidx.compose.runtime.Composable
import androidx.lifecycle.compose.LifecycleResumeEffect
import net.sw_servers.rustine.companion.AppModel
import net.sw_servers.rustine.companion.Screen

/** The app: the screen its model says is up. */
@Composable
fun App(model: AppModel) {
    LifecycleResumeEffect(Unit) {
        model.shown()
        onPauseOrDispose {}
    }
    when (model.screen) {
        Screen.Opening -> Opening(model)
        Screen.Server -> Servers(model)
        Screen.SignIn -> SignIn(model)
        Screen.Second -> SecondFactor(model)
        Screen.Home -> Home(model)
    }
    model.warned?.let { Warned(model, it) }
}
