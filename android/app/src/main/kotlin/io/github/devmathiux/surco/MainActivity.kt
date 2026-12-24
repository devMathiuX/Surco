package io.github.devmathiux.surco

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.lifecycle.lifecycleScope
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import io.github.devmathiux.surco.ui.PlayerConnection
import io.github.devmathiux.surco.ui.Splash
import io.github.devmathiux.surco.ui.SurcoScreen
import io.github.devmathiux.surco.ui.SurcoTheme
import io.github.devmathiux.surco.ui.SurcoViewModel
import io.github.devmathiux.surco.playback.Downloads
import io.github.devmathiux.surco.playback.toMediaItem
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val vm: SurcoViewModel by viewModels()
    private val player = PlayerConnection()

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(Lang.wrap(newBase))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        askNotifications()
        val shared = sharedLink(intent)
        demo(intent)
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (!vm.back()) {
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                    isEnabled = true
                }
            }
        })
        setContent {
            // La animación de entrada solo al abrir la app, no al rotar la pantalla.
            var intro by rememberSaveable { mutableStateOf(savedInstanceState == null) }
            SurcoTheme(vm.palette) {
                Box(Modifier.fillMaxSize()) {
                    SurcoScreen(vm, player, shared)
                    if (intro) Splash(onDone = { intro = false })
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        sharedLink(intent)?.let {
            vm.show(io.github.devmathiux.surco.ui.Screen.Library)
            vm.import(it)
        }
    }

    override fun onStart() {
        super.onStart()
        lifecycleScope.launch { player.connect(this@MainActivity, lifecycleScope) }
    }

    override fun onResume() {
        super.onResume()
        vm.reload()
        vm.startSyncLoop()
    }

    override fun onPause() {
        vm.stopSyncLoop()
        super.onPause()
    }

    override fun onStop() {
        player.release()
        super.onStop()
    }

    /**
     * Link que llegó con "Compartir" desde Spotify u otra app, o un link de
     * playlist compartida de Surco (surco://p/…) abierto desde la página.
     */
    private fun sharedLink(intent: Intent?): String? {
        if (intent?.action == Intent.ACTION_VIEW && intent.data?.scheme == "surco") return intent.dataString
        if (intent?.action != Intent.ACTION_SEND) return null
        val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return null
        return Regex("https?://\\S+").find(text)?.value ?: text
    }

    /**
     * Solo en el APK de prueba (debug): extras para sacar capturas en el
     * emulador de CI sin tocar la pantalla (como las variables SURCO_* del
     * iPhone). `surco_theme`, `surco_import` (link) y `surco_screen`
     * (library | playlist = abre la primera playlist importada | player = la
     * pone a sonar y abre el reproductor grande con el menú ⋯ abierto |
     * queue = la pone a sonar y abre la cola | reorder = abre la playlist en
     * "mover canciones a mano"). `surco_audio` (URL) es lo que se descarga en
     * vez del audio de YouTube, que bloquea las redes de los emuladores.
     */
    private fun demo(intent: Intent?) {
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        val extras = intent?.extras ?: return
        extras.getString("surco_audio")?.let {
            Downloads.demoStream = io.github.devmathiux.surco.core.Stream(it, null, "audio/mp4", null, 0u, null, true)
        }
        extras.getString("surco_theme")?.let { vm.setTheme(it) }
        extras.getString("surco_import")?.let { vm.import(it) }
        when (extras.getString("surco_screen")) {
            "library" -> vm.show(io.github.devmathiux.surco.ui.Screen.Library)
            "playlist", "reorder" -> lifecycleScope.launch {
                vm.demoReorder = extras.getString("surco_screen") == "reorder"
                repeat(60) {
                    val first = vm.playlists.firstOrNull { it.id != SurcoViewModel.FAV_ID }
                    if (first != null && !vm.importing) {
                        vm.show(io.github.devmathiux.surco.ui.Screen.Playlist(first.id,
                            io.github.devmathiux.surco.ui.Screen.Library))
                        return@launch
                    }
                    kotlinx.coroutines.delay(1000)
                }
            }
            "player", "queue" -> lifecycleScope.launch {
                val queue = extras.getString("surco_screen") == "queue"
                repeat(60) {
                    val first = vm.playlists.firstOrNull { it.id != SurcoViewModel.FAV_ID }
                    if (first != null && !vm.importing) {
                        vm.show(io.github.devmathiux.surco.ui.Screen.Playlist(first.id,
                            io.github.devmathiux.surco.ui.Screen.Library))
                        repeat(20) {
                            val d = vm.openPlaylist
                            if (d != null && d.id == first.id) {
                                val items = d.songs.mapIndexed { i, s ->
                                    s.toMediaItem(d.id, i, d.videos.getOrNull(i))
                                }
                                player.play(items, 0, from = d.name, fromId = d.id.takeIf { d.editable })
                                vm.demoMenu = !queue
                                val big = io.github.devmathiux.surco.ui.Screen.Player(
                                    io.github.devmathiux.surco.ui.Screen.Library)
                                vm.show(if (queue) io.github.devmathiux.surco.ui.Screen.Queue(big.from) else big)
                                return@launch
                            }
                            kotlinx.coroutines.delay(500)
                        }
                        return@launch
                    }
                    kotlinx.coroutines.delay(1000)
                }
            }
        }
    }

    /** Android 13+ pide permiso para la notificación del reproductor. */
    private fun askNotifications() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
        }
    }
}
