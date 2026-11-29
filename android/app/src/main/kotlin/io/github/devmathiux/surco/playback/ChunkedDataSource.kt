package io.github.devmathiux.surco.playback

import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener

/**
 * Baja el audio en pedidos `Range` de a [CHUNK] bytes, como la versión de
 * PC (crates/provider/src/http_stream.rs): YouTube limita la velocidad de
 * las descargas con un rango abierto. Para ExoPlayer es un solo archivo.
 */
@OptIn(UnstableApi::class)
class ChunkedDataSource(private val upstream: DataSource) : DataSource {

    class Factory(private val upstream: DataSource.Factory) : DataSource.Factory {
        override fun createDataSource(): DataSource = ChunkedDataSource(upstream.createDataSource())
    }

    private var spec: DataSpec? = null
    private var position = 0L
    /** Byte siguiente al último que hay que leer, o [C.LENGTH_UNSET]. */
    private var end = C.LENGTH_UNSET.toLong()
    private var chunkLeft = 0L

    override fun addTransferListener(transferListener: TransferListener) =
        upstream.addTransferListener(transferListener)

    override fun open(dataSpec: DataSpec): Long {
        spec = dataSpec
        position = dataSpec.position
        end = if (dataSpec.length != C.LENGTH_UNSET.toLong()) dataSpec.position + dataSpec.length else C.LENGTH_UNSET.toLong()
        openChunk()
        return if (end == C.LENGTH_UNSET.toLong()) C.LENGTH_UNSET.toLong() else end - position
    }

    private fun openChunk() {
        val base = spec ?: return
        var length = CHUNK
        if (end != C.LENGTH_UNSET.toLong()) length = minOf(length, end - position)
        chunkLeft = upstream.open(base.buildUpon().setPosition(position).setLength(length).build())
            .takeIf { it != C.LENGTH_UNSET.toLong() } ?: length
        // El largo total viene en "Content-Range: bytes 0-524287/3456789".
        if (end == C.LENGTH_UNSET.toLong()) {
            totalFromHeaders()?.let { end = it }
        }
    }

    private fun totalFromHeaders(): Long? = upstream.responseHeaders.entries
        .firstOrNull { it.key.equals("Content-Range", ignoreCase = true) }
        ?.value?.firstOrNull()
        ?.substringAfterLast('/')
        ?.toLongOrNull()

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        // Dos vueltas como máximo: si el bloque recién abierto tampoco trae
        // nada, el archivo terminó (o el servidor no da más).
        repeat(2) {
            if (end != C.LENGTH_UNSET.toLong() && position >= end) return C.RESULT_END_OF_INPUT
            if (chunkLeft <= 0L) {
                upstream.close()
                openChunk()
            }
            val n = upstream.read(buffer, offset, length)
            if (n != C.RESULT_END_OF_INPUT) {
                position += n
                chunkLeft -= n
                return n
            }
            // Sin largo total conocido, un bloque que termina es el final.
            if (end == C.LENGTH_UNSET.toLong()) return C.RESULT_END_OF_INPUT
            chunkLeft = 0L
        }
        return C.RESULT_END_OF_INPUT
    }

    override fun getUri(): Uri? = upstream.uri

    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

    override fun close() {
        spec = null
        upstream.close()
    }

    companion object {
        /** 1 MiB: unos 60 s de audio a 128 kb/s. */
        const val CHUNK = 1024L * 1024L
    }
}
