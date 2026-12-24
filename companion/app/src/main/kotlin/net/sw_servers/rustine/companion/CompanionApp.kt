package net.sw_servers.rustine.companion

import android.app.Application
import android.os.Build
import android.provider.Settings
import java.util.Locale

/** The app, before any of its screens: the library is told where it runs. */
class CompanionApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Core.start(
            filesDir.absolutePath,
            cacheDir.absolutePath,
            Locale.getDefault().toLanguageTag(),
            deviceName(),
        )
        // The texts, before any screen is drawn: what holds them is made
        // here, on the thread that draws (made on another while a screen
        // was being drawn, that screen could not read it).
        Texts.load()
    }

    /**
     * The name the phone's owner gave it, else its maker's and its model's:
     * how the account's trusted devices list it.
     */
    private fun deviceName(): String {
        val given = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)
        if (!given.isNullOrBlank()) return given.trim()
        val model = Build.MODEL.orEmpty()
        val maker = Build.MANUFACTURER.orEmpty()
        return if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model".trim()
    }
}
