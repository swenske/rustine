package net.sw_servers.rustine.companion

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.util.Base64
import android.util.Log
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

/** What a notification says, opened and worded by the library. */
@Serializable
data class PushSaid(val channel: String, val title: String, val text: String, val id: Int = 0)

/**
 * Notifications pushed to the phone. Android's push service (Google's,
 * which the phone already has: the app carries none of Google's code,
 * and talks to it with Android's own intents) gives the phone an address
 * for the rider's server, and hands the app what that server sends,
 * encrypted for this phone: the library opens and words it, and Android
 * shows it.
 */
object Push {
    private const val SERVICES = "com.google.android.gms"
    private const val REGISTER = "com.google.android.c2dm.intent.REGISTER"
    const val REGISTRATION = "com.google.android.c2dm.intent.REGISTRATION"
    const val RECEIVE = "com.google.android.c2dm.intent.RECEIVE"

    /** Where the push service takes messages for an address it gave. */
    private const val ADDRESS = "https://fcm.googleapis.com/fcm/send/"
    private const val ANSWER_WITHIN_MS = 20_000L

    /** The kinds of notifications, each a channel the rider sets in Android. */
    private val CHANNELS = listOf("follows", "bravos", "firsts", "riding", "meetups")

    /** The answer the push service owes the last asking. */
    @Volatile
    private var waiting: CompletableDeferred<Result<String>>? = null

    /** Whether the phone has a push service at all. */
    fun available(context: Context): Boolean = try {
        context.packageManager.getPackageInfo(SERVICES, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    /**
     * Asks the push service for this phone's address for the server whose
     * key is [key], under [name], the same every time: the address the
     * server sends this phone's notifications to.
     */
    suspend fun register(context: Context, key: String, name: String): String {
        val answer = CompletableDeferred<Result<String>>()
        waiting = answer
        val asked = Intent(REGISTER).setPackage(SERVICES)
            // Who asks, as the service checks it.
            .putExtra("app", PendingIntent.getBroadcast(context, 0, Intent(), PendingIntent.FLAG_IMMUTABLE))
            .putExtra("sender", key)
            .putExtra("subscription", key)
            .putExtra("X-subscription", key)
            .putExtra("subtype", "wp:$name")
            .putExtra("X-subtype", "wp:$name")
            .putExtra("scope", "GCM")
        context.startService(asked) ?: throw IllegalStateException("no push service")
        val token = withTimeout(ANSWER_WITHIN_MS) { answer.await() }.getOrThrow()
        return ADDRESS + token
    }

    /** The push service answered an asking. */
    fun registered(intent: Intent) {
        val token = intent.getStringExtra("registration_id")
        val answer = when {
            // A token may come after a mark of who asked: the token is what follows.
            token != null -> Result.success(token.substringAfter("|:", token))
            else -> Result.failure(IllegalStateException(intent.getStringExtra("error") ?: "no answer"))
        }
        waiting?.complete(answer)
        waiting = null
    }

    /** The channels, named in the rider's language: made again when it changes. */
    fun channels(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        for (channel in CHANNELS) {
            manager.createNotificationChannel(
                NotificationChannel(channel, named(channel), NotificationManager.IMPORTANCE_DEFAULT),
            )
        }
    }

    /** A channel's name, as Android's settings list it. */
    private fun named(channel: String): String = when (channel) {
        "follows" -> t("push.channel_follows")
        "bravos" -> t("push.channel_bravos")
        "firsts" -> t("push.channel_firsts")
        "meetups" -> t("push.channel_meetups")
        else -> t("push.channel_riding")
    }

    /** A notification handed over by the push service: opened, worded, shown. */
    fun received(context: Context, raw: ByteArray) {
        val opened = try {
            askNow("push_open") { put("body", Base64.encodeToString(raw, Base64.NO_WRAP)) }
        } catch (failed: Failed) {
            Log.w("rustine-companion", "a notification not opened: ${failed.failure.kind}")
            return
        }
        if (opened is JsonNull) return
        val said = json.decodeFromJsonElement<PushSaid>(opened)
        if (said.channel !in CHANNELS) return
        channels(context)
        val open = PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notification = Notification.Builder(context, said.channel)
            .setSmallIcon(R.drawable.ic_stat_rustine)
            .setColor(context.getColor(R.color.accent))
            .setContentTitle(said.title)
            .setContentText(said.text)
            .setStyle(Notification.BigTextStyle().bigText(said.text))
            .setAutoCancel(true)
            .setContentIntent(open)
            .build()
        // Shown only where the rider lets Android show them.
        context.getSystemService(NotificationManager::class.java).notify(said.id, notification)
    }
}

/** What the push service says to the app: an address asked for, or a notification. */
class PushReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            Push.REGISTRATION -> Push.registered(intent)
            Push.RECEIVE -> {
                val raw = intent.getByteArrayExtra("rawData") ?: return
                // Opened off the thread that draws: the receiver waits for it.
                val pending = goAsync()
                Thread {
                    try {
                        Push.received(context.applicationContext, raw)
                    } finally {
                        pending.finish()
                    }
                }.start()
            }
        }
    }
}
