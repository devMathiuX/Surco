package io.github.devmathiux.surco

import android.app.Application
import io.github.devmathiux.surco.core.Core

/** Arranca el núcleo en Rust una sola vez por proceso. */
class SurcoApp : Application() {
    /** Biblioteca, Spotify, búsqueda y audio de YouTube (crates/mobile). */
    val core: Core by lazy { Core(filesDir.resolve("data").absolutePath) }
}

/** Atajo para llegar al núcleo desde cualquier `Context`. */
val android.content.Context.core: Core
    get() = (applicationContext as SurcoApp).core
