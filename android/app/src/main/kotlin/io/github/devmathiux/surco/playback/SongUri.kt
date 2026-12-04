package io.github.devmathiux.surco.playback

import android.net.Uri
import androidx.core.net.toUri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.devmathiux.surco.core.Song

/**
 * Qué hay que reproducir, guardado en la URI del `MediaItem`:
 * - `surco://song?...`: una canción (de Spotify): el video se elige recién
 *   al cargarla, así una playlist larga no espera a resolverse entera.
 * - `surco://video?v=ID`: un video de YouTube concreto (del buscador).
 */
sealed interface Playable {
    /** `video`: el video ya elegido (del historial o de la caché), si se sabe. */
    data class FromSong(val song: Song, val playlistId: String?, val video: String? = null) : Playable
    data class FromVideo(val id: String, val title: String, val channel: String?) : Playable

    companion object {
        const val SCHEME = "surco"

        fun parse(uri: Uri): Playable? {
            if (uri.scheme != SCHEME) return null
            return when (uri.host) {
                "song" -> FromSong(
                    Song(
                        title = uri.getQueryParameter("t").orEmpty(),
                        artists = uri.getQueryParameters("a"),
                        album = uri.getQueryParameter("al"),
                        durationMs = uri.getQueryParameter("d")?.toULongOrNull() ?: 0u,
                        isrc = uri.getQueryParameter("i"),
                        spotifyId = uri.getQueryParameter("s"),
                    ),
                    uri.getQueryParameter("p"),
                    uri.getQueryParameter("v"),
                )
                "video" -> uri.getQueryParameter("v")?.let {
                    FromVideo(it, uri.getQueryParameter("t").orEmpty(), uri.getQueryParameter("c"))
                }
                else -> null
            }
        }
    }
}

/** La canción tal como se guarda en el historial. */
fun Playable.historySong(): Song = when (this) {
    is Playable.FromSong -> song
    is Playable.FromVideo -> Song(title, listOfNotNull(channel), null, 0u, null, null)
}

/**
 * `playlistId` queda en el historial (solo para playlists de verdad);
 * `list` distingue listas que no son playlists (inicio) en el ID.
 */
fun Song.toMediaItem(playlistId: String?, index: Int, video: String? = null, list: String? = null): MediaItem {
    val uri = Uri.Builder().scheme(Playable.SCHEME).authority("song")
        .appendQueryParameter("t", title)
        .apply { artists.forEach { appendQueryParameter("a", it) } }
        .apply { album?.let { appendQueryParameter("al", it) } }
        .appendQueryParameter("d", durationMs.toString())
        .apply { isrc?.let { appendQueryParameter("i", it) } }
        .apply { spotifyId?.let { appendQueryParameter("s", it) } }
        .apply { playlistId?.let { appendQueryParameter("p", it) } }
        .apply { video?.let { appendQueryParameter("v", it) } }
        .build()
    return mediaItem(
        id = "${playlistId ?: list ?: "cola"}#$index#${spotifyId ?: title}",
        uri = uri,
        title = title,
        artist = artists.joinToString(", "),
        album = album,
        artwork = video?.let(::thumbnail),
    )
}

fun videoMediaItem(id: String, title: String, channel: String?): MediaItem {
    val uri = Uri.Builder().scheme(Playable.SCHEME).authority("video")
        .appendQueryParameter("v", id)
        .appendQueryParameter("t", title)
        .apply { channel?.let { appendQueryParameter("c", it) } }
        .build()
    return mediaItem("video#$id", uri, title, channel, null, thumbnail(id))
}

/**
 * El mismo elemento con otro video (el usuario lo cambió): la canción se
 * vuelve a cargar con ese video y su miniatura.
 */
fun MediaItem.withVideo(video: String): MediaItem {
    val uri = (localConfiguration?.uri ?: requestMetadata.mediaUri) ?: return this
    if (uri.host != "song") return this
    val b = uri.buildUpon().clearQuery()
    for (name in uri.queryParameterNames) {
        if (name == "v") continue
        uri.getQueryParameters(name).forEach { b.appendQueryParameter(name, it) }
    }
    val newUri = b.appendQueryParameter("v", video).build()
    val meta = mediaMetadata.buildUpon().setArtworkUri(thumbnail(video)).build()
    return buildUpon()
        .setUri(newUri)
        .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(newUri).build())
        .setMediaMetadata(meta)
        .build()
}

/** Un elemento guardado para retomar la cola (ver `QueueState`). */
fun savedMediaItem(id: String, uri: Uri, title: String, artist: String?, album: String?, artwork: Uri?): MediaItem =
    mediaItem(id, uri, title, artist, album, artwork).buildUpon().setCustomCacheKey(id).build()

/** Miniatura de YouTube de un video. */
fun thumbnail(videoId: String): Uri = "https://i.ytimg.com/vi/$videoId/hqdefault.jpg".toUri()

private fun mediaItem(
    id: String,
    uri: Uri,
    title: String,
    artist: String?,
    album: String?,
    artwork: Uri?,
): MediaItem {
    val metadata = MediaMetadata.Builder()
        .setTitle(title)
        .setArtist(artist)
        .setAlbumTitle(album)
        .setArtworkUri(artwork)
        .setIsPlayable(true)
        .setIsBrowsable(false)
        .build()
    return MediaItem.Builder()
        .setMediaId(id)
        .setUri(uri)
        // La URI viaja del control (la interfaz) al servicio en requestMetadata:
        // Media3 no pasa la URI de reproducción entre procesos.
        .setRequestMetadata(MediaItem.RequestMetadata.Builder().setMediaUri(uri).build())
        .setMediaMetadata(metadata)
        .build()
}
