package io.github.devmathiux.surco.playback

import okhttp3.Call
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile

/** El servidor contestó con un error (403: la URL venció o YouTube la cortó). */
class HttpStatusException(val code: Int) : IOException("HTTP $code")

/** Se dejó de querer esta descarga (se quitó la playlist, por ejemplo). */
class DownloadCancelled : IOException("descarga cancelada")

/**
 * Baja un audio entero a [into] (lo pisa).
 *
 * YouTube a veces contesta solo el primer pedido de cada audio y a los
 * siguientes les da 403. Por eso se piden [CHUNK] bytes de una, que alcanzan
 * para una canción entera, como en el iPhone (crates/mobile/src/audio.rs).
 * Si igual corta, [run] se puede llamar de nuevo con otra URL y sigue desde
 * donde quedó.
 */
class AudioDownloader(private val into: File) {
    private var position = 0L
    private var total = -1L

    /** Baja lo que falta y devuelve el largo. Solo termina bien si llegó todo. */
    fun run(
        http: Call.Factory,
        url: String,
        userAgent: String?,
        cancelled: () -> Boolean = { false },
        progress: (Float) -> Unit = {},
    ): Long {
        RandomAccessFile(into, "rw").use { out ->
            while (total < 0 || position < total) {
                if (cancelled()) throw DownloadCancelled()
                val last = position + CHUNK - 1
                val request = Request.Builder().url(url)
                    .header("Range", "bytes=$position-${if (total > 0) minOf(last, total - 1) else last}")
                    .apply { userAgent?.let { header("User-Agent", it) } }
                    .build()
                val before = position
                http.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw HttpStatusException(response.code)
                    val body = response.body ?: throw IOException("respuesta vacía")
                    if (response.code == 206) {
                        val size = response.header("Content-Range")?.substringAfterLast('/')?.toLongOrNull()
                            ?: throw IOException("respuesta sin largo total")
                        if (total >= 0 && size != total) {
                            // La URL nueva es de otro archivo: lo bajado no sirve.
                            position = 0
                            total = -1
                            return@use
                        }
                        total = size
                    } else {
                        // Ignoró el rango: manda el archivo entero desde el principio.
                        position = 0
                        total = body.contentLength()
                    }
                    out.seek(position)
                    val buffer = ByteArray(64 * 1024)
                    val input = body.byteStream()
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        if (cancelled()) throw DownloadCancelled()
                        out.write(buffer, 0, n)
                        position += n
                        if (total > 0) progress((position.toFloat() / total).coerceIn(0f, 1f))
                    }
                    if (total < 0) total = position
                    if (position == before) throw IOException("la descarga se cortó en $position de $total")
                }
            }
            if (position == 0L || position != total) throw IOException("la descarga quedó incompleta: $position de $total")
            out.setLength(total)
            return total
        }
    }

    companion object {
        /** 10 MiB, como yt-dlp: unos 10 minutos a 128 kb/s. */
        const val CHUNK = 10L * 1024 * 1024
    }
}
