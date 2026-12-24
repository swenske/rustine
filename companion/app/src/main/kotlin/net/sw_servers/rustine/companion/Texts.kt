package net.sw_servers.rustine.companion

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonPrimitive

/**
 * The app's texts, in the language in use: the catalogues of
 * `crates/companion/locales/`, which the library hands whole. A screen
 * reads them with [t], [tr] and [trn], and is drawn again when the
 * language changes (the account's, once signed in).
 */
@Serializable
data class Catalogue(
    val lang: String = "en",
    /** Whether nothing takes the singular, as one thing does (French). */
    @SerialName("none_is_one") val noneIsOne: Boolean = false,
    val texts: Map<String, JsonElement> = emptyMap(),
)

object Texts {
    var catalogue by mutableStateOf(Catalogue())
        private set

    /** Reads the texts again: at the start, and when the language changed. */
    fun load() {
        catalogue = json.decodeFromJsonElement(askNow("texts"))
    }

    /** Reads them again if the app now speaks [lang]. */
    fun speak(lang: String?) {
        if (lang != null && lang != catalogue.lang) load()
    }
}

/** Puts the values in a text; a name the values lack is left as written. */
private fun fill(text: String, values: Array<out Pair<String, Any>>): String =
    values.fold(text) { filled, (name, value) -> filled.replace("{$name}", value.toString()) }

/** A text that takes no value. A key the catalogues lack shows as itself. */
fun t(key: String): String = when (val text = Texts.catalogue.texts[key]) {
    is JsonPrimitive -> text.content
    is JsonObject -> text["other"]?.jsonPrimitive?.content ?: key
    else -> key
}

/** A text with its values: `tr("home.hello", "name" to name)`. */
fun tr(key: String, vararg values: Pair<String, Any>): String = fill(t(key), values)

/** A text about [n] things, in the form the language gives that number. */
fun trn(key: String, n: Int, vararg values: Pair<String, Any>): String {
    val catalogue = Texts.catalogue
    val form = when (val text = catalogue.texts[key]) {
        is JsonObject -> {
            val one = n == 1 || (n == 0 && catalogue.noneIsOne)
            text[if (one) "one" else "other"]?.jsonPrimitive?.content ?: key
        }
        is JsonPrimitive -> text.content
        else -> key
    }
    return fill(form, arrayOf("n" to n, *values))
}
