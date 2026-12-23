package io.github.devmathiux.surco

import android.app.Application
import android.net.Uri
import coil.ImageLoader
import coil.ImageLoaderFactory
import coil.map.Mapper
import io.github.devmathiux.surco.core.Core
import io.github.devmathiux.surco.playback.Downloads
import java.io.File

/** Arranca el núcleo en Rust una sola vez por proceso. */
class SurcoApp : Application(), ImageLoaderFactory {
    override fun onCreate() {
        super.onCreate()
        Downloads.init(this)
    }

    /** Las portadas de lo descargado salen del disco, así se ven sin conexión. */
    override fun newImageLoader(): ImageLoader = ImageLoader.Builder(this)
        .components { add(Mapper<Uri, File> { uri, _ -> Downloads.cover(uri) }) }
        .build()

    /** Biblioteca, Spotify, búsqueda y audio de YouTube (crates/mobile). */
    val core: Core by lazy {
        Core(filesDir.resolve("data").absolutePath).also {
            // Cuenta de Google para videos +18 (opcional).
            it.setYoutubeBridge(AndroidYoutubeBridge(this))
            YoutubeSession.load(this)?.let { cookies -> it.setYoutubeSession(cookies) }
        }
    }
}

/** Atajo para llegar al núcleo desde cualquier `Context`. */
val android.content.Context.core: Core
    get() = (applicationContext as SurcoApp).core
