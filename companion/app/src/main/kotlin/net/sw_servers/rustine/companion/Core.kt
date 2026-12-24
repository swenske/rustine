package net.sw_servers.rustine.companion

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put

/**
 * The app's library, in Rust (`crates/companion`): what the app asks a
 * server and remembers. Kotlin says two things to it: where the app's
 * folders are, once ([start]), then requests and their answers, in JSON
 * ([ask]), which block until the server answered.
 */
object Core {
    init {
        System.loadLibrary("rustine_companion")
    }

    @JvmStatic
    external fun start(files: String, cache: String, language: String, device: String)

    @JvmStatic
    external fun ask(request: String): String
}

/** A server's answers only grow: what this app does not know is let go. */
val json = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

/** Why nothing came of a request, worded for the player. */
@Serializable
data class Failure(val kind: String, val message: String, val code: String? = null)

class Failed(val failure: Failure) : Exception(failure.message) {
    /** The session is over: back to signing in. */
    val sessionOver get() = failure.kind == "session"

    /** A sign-in's second step came too late: the password again. */
    val expired get() = failure.kind == "expired"
}

/** Asks the library, on this thread: what it answered, or [Failed]. */
fun askNow(name: String, fill: JsonObjectBuilder.() -> Unit = {}): JsonElement {
    val request = buildJsonObject {
        put("ask", name)
        fill()
    }
    val answer = json.parseToJsonElement(Core.ask(request.toString())).jsonObject
    answer["error"]?.let { throw Failed(json.decodeFromJsonElement<Failure>(it)) }
    return answer.getValue("ok")
}

/** Asks the library off the thread that draws. */
suspend inline fun <reified T> ask(name: String, noinline fill: JsonObjectBuilder.() -> Unit = {}): T =
    withContext(Dispatchers.IO) { json.decodeFromJsonElement<T>(askNow(name, fill)) }

/** The same, for what answers nothing. */
suspend fun tell(name: String, fill: JsonObjectBuilder.() -> Unit = {}) {
    withContext(Dispatchers.IO) { askNow(name, fill) }
}
