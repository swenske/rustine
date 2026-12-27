package net.sw_servers.rustine.companion

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.RemoteException
import android.util.Base64
import android.util.Log
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.util.concurrent.atomic.AtomicInteger

/** What a notification says, opened and worded by the library. */
@Serializable
data class PushSaid(val channel: String, val title: String, val text: String, val id: Int = 0)

/**
 * Notifications pushed to the phone. Android's push service (Google's,
 * which the phone already has: the app carries none of Google's code,
 * and talks to it with Android's own messages) gives the phone an address
 * for the rider's server, and hands the app what that server sends,
 * encrypted for this phone: the library opens and words it, and Android
 * shows it.
 */
object Push {
    private const val SERVICES = "com.google.android.gms"
    private const val REGISTER = "com.google.android.c2dm.intent.REGISTER"
    const val RECEIVE = "com.google.android.c2dm.intent.RECEIVE"

    /** What a message to the services asks: an address. */
    private const val REGISTER_ME = 1

    /** Where the push service takes messages for an address it gave. */
    private const val ADDRESS = "https://fcm.googleapis.com/fcm/send/"
    private const val ANSWER_WITHIN_MS = 20_000L

    /** The kinds of notifications, each a channel the rider sets in Android. */
    private val CHANNELS = listOf("follows", "bravos", "firsts", "riding", "meetups")

    /** The askings' number, which an answer carries back. */
    private val asked = AtomicInteger(0)

    /** The push service said no: why, in its own word (`SERVICE_NOT_AVAILABLE`…). */
    class Refused(val why: String) : Exception(why)

    /** It said nothing at all. */
    class Silent : Exception("no answer")

    /** Whether the phone has a push service at all. */
    fun available(context: Context): Boolean = try {
        context.packageManager.getPackageInfo(SERVICES, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    /**
     * Asks the push service for this phone's address for the server whose
     * key is [key], under [name] (the library's, one a subscription): the
     * address the server sends this phone's notifications to. [Refused]
     * where the service says no, [Silent] where it says nothing.
     *
     * Asked as Google's own libraries ask: bound to the services, a
     * message there and one back. The same asking sent as an intent, the
     * way of before, gets no answer from the Google Play services of a
     * phone (26.49, seen on 2026-12-27; an emulator's 25.26 answered it).
     */
    suspend fun register(context: Context, key: String, name: String): String {
        val app = context.applicationContext
        val number = asked.incrementAndGet()
        val answer = CompletableDeferred<Result<String>>()
        val back = Messenger(
            Handler(Looper.getMainLooper()) { message ->
                if (message.arg1 == number) answer.complete(answered(message.data))
                true
            },
        )
        val asking = Bundle().apply {
            putBoolean("oneWay", false)
            putString("pkg", app.packageName)
            putBundle(
                "data",
                Bundle().apply {
                    putString("sender", key)
                    putString("subscription", key)
                    putString("X-subscription", key)
                    putString("subtype", "wp:$name")
                    putString("X-subtype", "wp:$name")
                    putString("scope", "GCM")
                },
            )
        }
        val connection = object : ServiceConnection {
            override fun onServiceConnected(component: ComponentName, binder: IBinder) {
                val message = Message.obtain().apply {
                    what = REGISTER_ME
                    arg1 = number
                    replyTo = back
                    data = asking
                }
                try {
                    Messenger(binder).send(message)
                } catch (e: RemoteException) {
                    answer.complete(Result.failure(Silent()))
                }
            }

            override fun onServiceDisconnected(component: ComponentName) {
                answer.complete(Result.failure(Silent()))
            }
        }
        val door = Intent(REGISTER).setPackage(SERVICES)
        try {
            if (!app.bindService(door, connection, Context.BIND_AUTO_CREATE)) throw Silent()
            val token = withTimeoutOrNull(ANSWER_WITHIN_MS) { answer.await() } ?: throw Silent()
            return ADDRESS + token.getOrThrow()
        } finally {
            runCatching { app.unbindService(connection) }
        }
    }

    /** What the services answered: an address, or why not. */
    private fun answered(said: Bundle): Result<String> {
        val data = said.getBundle("data")
        val token = data?.getString("registration_id")
        if (token != null) return Result.success(token)
        val why = data?.getString("error") ?: if (said.getBoolean("unsupported")) "unsupported" else "no answer"
        Log.w("rustine-companion", "push: the services refused: $why")
        return Result.failure(Refused(why))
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

/** A notification, as the push service hands it to the app. */
class PushReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Push.RECEIVE) return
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
