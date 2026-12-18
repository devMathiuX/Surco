package io.github.devmathiux.surco.ui

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalHapticFeedback
import sh.calvin.reorderable.ReorderableCollectionItemScope
import sh.calvin.reorderable.ReorderableLazyListState
import sh.calvin.reorderable.rememberReorderableLazyListState

/**
 * Ordenar una lista arrastrando (como en el iPhone): se deja presionada una
 * fila y se mueve. Mientras se arrastra el orden nuevo se ve al instante en
 * [order]; al soltar se aplica de una vez, con un solo movimiento
 * (`commit(desde, hasta)`, las dos posiciones de la lista original), y se
 * espera a que la lista de origen cambie para volver a usarla.
 *
 * Cada fila arrastrable usa la clave [key] de su posición original.
 */
@Stable
class Reorder internal constructor() {
    /** El orden mientras se arrastra (posiciones de la lista original). */
    private var pending by mutableStateOf<List<Int>?>(null)
    internal var dragging by mutableStateOf(false)
    internal var size = 0
    lateinit var lazy: ReorderableLazyListState
        internal set
    internal var onCommit: (Int, Int) -> Unit = { _, _ -> }
    internal var onStart: () -> Unit = {}

    /** Empezó a arrastrarse una fila. */
    fun started() {
        dragging = true
        onStart()
    }

    /** Se soltó la fila de la posición original [original]. */
    fun stopped(original: Int) = drop(original, onCommit)

    /** Las posiciones originales en el orden que se muestra. */
    fun order(): List<Int> = pending?.takeIf { it.size == size } ?: List(size) { it }

    internal fun move(fromKey: Any?, toKey: Any?) {
        val from = original(fromKey) ?: return
        val to = original(toKey) ?: return
        val list = order().toMutableList()
        val a = list.indexOf(from)
        val b = list.indexOf(to)
        if (a < 0 || b < 0) return
        list.add(b, list.removeAt(a))
        pending = list
    }

    internal fun drop(original: Int, commit: (Int, Int) -> Unit) {
        dragging = false
        val to = order().indexOf(original)
        if (to >= 0 && to != original) commit(original, to) else pending = null
    }

    internal fun reset() {
        if (!dragging) pending = null
    }

    companion object {
        fun key(original: Int): String = "drag-$original"
        private fun original(key: Any?): Int? = (key as? String)?.removePrefix("drag-")?.toIntOrNull()
    }
}

/**
 * [source] es la lista de origen (la cola o la playlist): cuando cambia, el
 * orden provisorio se descarta. `size` es su largo.
 */
@Composable
fun rememberReorder(list: LazyListState, source: Any, size: Int, commit: (from: Int, to: Int) -> Unit): Reorder {
    val r = remember { Reorder() }
    r.size = size
    val haptics = LocalHapticFeedback.current
    r.lazy = rememberReorderableLazyListState(list) { from, to ->
        if (r.dragging) r.move(from.key, to.key)
    }
    LaunchedEffect(source) { r.reset() }
    val latest by rememberUpdatedState(commit)
    r.onCommit = { from, to -> latest(from, to) }
    r.onStart = { haptics.performHapticFeedback(HapticFeedbackType.LongPress) }
    return r
}

/** La fila entera se arrastra después de dejarla presionada. */
fun ReorderableCollectionItemScope.dragOnLongPress(r: Reorder, original: Int): Modifier =
    Modifier.longPressDraggableHandle(onDragStarted = { r.started() }, onDragStopped = { r.stopped(original) })

/** La manija: se arrastra apenas se la toca. */
fun ReorderableCollectionItemScope.dragHandle(r: Reorder, original: Int): Modifier =
    Modifier.draggableHandle(onDragStarted = { r.started() }, onDragStopped = { r.stopped(original) })
