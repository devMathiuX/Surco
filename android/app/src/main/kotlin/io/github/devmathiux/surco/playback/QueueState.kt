package io.github.devmathiux.surco.playback

import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * La cola guardada en disco, para seguir donde quedó al volver a abrir la
 * app (como la PC): canciones, cuál sonaba, en qué segundo, aleatorio y
 * repetir.
 */
data class QueueState(
    val items: List<MediaItem>,
    val index: Int,
    val positionMs: Long,
    val shuffle: Boolean,
    val repeat: Int,
) {
    companion object {
        private const val FILE = "cola.json"
        /** Más que esto no se guarda (la radio puede agrandar mucho la cola). */
        private const val MAX_ITEMS = 500

        fun capture(player: Player): QueueState? {
            if (player.mediaItemCount == 0) return null
            val current = player.currentMediaItemIndex.coerceAtLeast(0)
            // Si la cola es muy larga, se guarda una ventana alrededor de la actual.
            val from = (current - MAX_ITEMS / 2).coerceAtLeast(0)
            val to = minOf(player.mediaItemCount, from + MAX_ITEMS)
            return QueueState(
                items = (from until to).map { player.getMediaItemAt(it) },
                index = current - from,
                positionMs = player.currentPosition.coerceAtLeast(0),
                shuffle = player.shuffleModeEnabled,
                repeat = player.repeatMode,
            )
        }

        fun load(dir: File): QueueState? = runCatching {
            val json = JSONObject(File(dir, FILE).readText())
            val list = json.getJSONArray("items")
            val items = (0 until list.length()).mapNotNull { i ->
                val o = list.getJSONObject(i)
                val uri = o.optString("uri").takeIf { it.isNotEmpty() }?.let(Uri::parse) ?: return@mapNotNull null
                savedMediaItem(
                    id = o.getString("id"),
                    uri = uri,
                    title = o.optString("title"),
                    artist = o.optString("artist").takeIf { it.isNotEmpty() },
                    album = o.optString("album").takeIf { it.isNotEmpty() },
                    artwork = o.optString("artwork").takeIf { it.isNotEmpty() }?.let(Uri::parse),
                )
            }
            if (items.isEmpty()) return null
            QueueState(
                items = items,
                index = json.optInt("index").coerceIn(0, items.size - 1),
                positionMs = json.optLong("position").coerceAtLeast(0),
                shuffle = json.optBoolean("shuffle"),
                repeat = json.optInt("repeat", Player.REPEAT_MODE_OFF),
            )
        }.getOrNull()

        fun clear(dir: File) {
            File(dir, FILE).delete()
        }
    }

    fun save(dir: File) {
        val list = JSONArray()
        for (item in items) {
            val uri = item.localConfiguration?.uri ?: item.requestMetadata.mediaUri ?: continue
            val m = item.mediaMetadata
            list.put(
                JSONObject()
                    .put("id", item.mediaId)
                    .put("uri", uri.toString())
                    .put("title", m.title?.toString().orEmpty())
                    .put("artist", m.artist?.toString().orEmpty())
                    .put("album", m.albumTitle?.toString().orEmpty())
                    .put("artwork", m.artworkUri?.toString().orEmpty()),
            )
        }
        val json = JSONObject()
            .put("items", list)
            .put("index", index)
            .put("position", positionMs)
            .put("shuffle", shuffle)
            .put("repeat", repeat)
        // Escritura atómica: si el sistema mata la app a mitad, queda la anterior.
        val tmp = File(dir, "$FILE.tmp")
        tmp.writeText(json.toString())
        tmp.renameTo(File(dir, FILE))
    }
}
