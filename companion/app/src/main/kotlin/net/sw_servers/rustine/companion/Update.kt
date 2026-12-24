package net.sw_servers.rustine.companion

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import java.io.File

/**
 * Hands Android a newer app, downloaded and checked by the library
 * (`update.rs`, against the release's signed manifest): Android installs
 * it over this one once the rider says yes, and only if it is signed with
 * the same key.
 */
object Installer {
    private const val SAID = "net.sw_servers.rustine.companion.INSTALLED"

    /** What came of an update handed to Android. */
    enum class Outcome {
        /** The rider said no. */
        Aborted,

        /** Another key signed the app installed, or it is newer. */
        Conflict,
        Failed,
    }

    private var listening = false
    private var heard: (Outcome) -> Unit = {}

    /** Whether Android lets this app install apps. */
    fun allowed(context: Context): Boolean = context.packageManager.canRequestPackageInstalls()

    /** Android's page where the rider allows it. */
    fun askLeave(context: Context) {
        context.startActivity(
            Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    /**
     * Hands [file] to Android, which asks the rider: [said] hears what
     * came of it where it was not installed (installed, the app is
     * closed and the new one takes its place). Throws where Android does
     * not take it.
     */
    fun hand(context: Context, file: File, said: (Outcome) -> Unit) {
        val app = context.applicationContext
        listen(app)
        heard = said
        val installer = app.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(app.packageName)
        params.setSize(file.length())
        val id = installer.createSession(params)
        try {
            installer.openSession(id).use { session ->
                session.openWrite("rustine-companion.apk", 0, file.length()).use { out ->
                    file.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                // Mutable: the system writes what came of it into the intent.
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                val told = Intent(SAID).setPackage(app.packageName)
                session.commit(PendingIntent.getBroadcast(app, id, told, flags).intentSender)
            }
        } catch (e: Exception) {
            runCatching { installer.abandonSession(id) }
            throw e
        }
    }

    private fun listen(app: Context) {
        if (listening) return
        listening = true
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                    PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                        // The system's window that asks the rider.
                        val ask = if (Build.VERSION.SDK_INT >= 33) {
                            intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                        } else {
                            @Suppress("DEPRECATION")
                            intent.getParcelableExtra(Intent.EXTRA_INTENT)
                        }
                        ask?.let { context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    }
                    PackageInstaller.STATUS_SUCCESS -> Unit
                    PackageInstaller.STATUS_FAILURE_ABORTED -> heard(Outcome.Aborted)
                    PackageInstaller.STATUS_FAILURE_CONFLICT -> heard(Outcome.Conflict)
                    else -> heard(Outcome.Failed)
                }
            }
        }
        val filter = IntentFilter(SAID)
        if (Build.VERSION.SDK_INT >= 33) {
            app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("UnspecifiedRegisterReceiverFlag")
            app.registerReceiver(receiver, filter)
        }
    }
}
