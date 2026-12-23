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
 * Baja un archivo entero a disco en pedidos `Range` de a
 * [ChunkedDataSource.CHUNK] bytes, como cuando suena: YouTube limita la
 * velocidad de los pedidos con el rango abierto.
 */
class AudioDownloader(private val http: Call.Factory) {

    /**
     * Escribe `url` en [into] (lo pisa) y devuelve el largo. Solo termina
     * bien si llegaron todos los bytes que anunció el servidor.
     */
    fun download(
        url: String,
        userAgent: String?,
        into: File,
        cancelled: () -> Boolean = { false },
        progress: (Float) -> Unit = {},
    ): Long {
        RandomAccessFile(into, "rw").use { out ->
            out.setLength(0)
            var position = 0L
            var total = -1L
            while (total < 0 || position < total) {
                if (cancelled()) throw DownloadCancelled()
                val last = position + ChunkedDataSource.CHUNK - 1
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
                        if (total >= 0 && size != total) throw IOException("el archivo cambió durante la descarga")
                        total = size
                    } else {
                        // Ignoró el rango: manda el archivo entero desde el principio.
                        position = 0
                        out.seek(0)
                        total = body.contentLength()
                    }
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
                }
                if (position == before) throw IOException("la descarga se cortó en $position de $total")
            }
            if (position == 0L || position != total) throw IOException("la descarga quedó incompleta: $position de $total")
            return total
        }
    }
}
