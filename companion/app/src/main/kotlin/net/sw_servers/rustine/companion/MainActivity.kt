package net.sw_servers.rustine.companion

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.viewmodel.compose.viewModel
import net.sw_servers.rustine.companion.ui.App
import net.sw_servers.rustine.companion.ui.RustineTheme

/** The app's one window: its screens are Compose's (`ui/`). */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            RustineTheme {
                App(viewModel())
            }
        }
    }
}
