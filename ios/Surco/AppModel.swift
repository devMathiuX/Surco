import Foundation
import Observation
import SwiftUI

/// Estado de la app: el núcleo de Rust (en la carpeta privada de datos),
/// el reproductor, la biblioteca y los ajustes.
@MainActor
@Observable
final class AppModel {
    let core: Core?
    let player: Player?
    let startupError: String?
    private(set) var playlists: [PlaylistSummary] = []
    private(set) var home: Home?
    private(set) var palette = ThemePalette.all[0]
    private(set) var autoplay = true
    private(set) var eq = EqSettings()
    /// Volumen parejo entre canciones (apagado de entrada).
    private(set) var normalize = false
    /// Segundos de transición entre canciones (0 = sin transición).
    private(set) var crossfade = 0
    /// Canción a la que se le está eligiendo otro video.
    var changeVideoFor: QueueItem?
    /// Cambia cuando cambia una playlist o las favoritas (para releer).
    private(set) var libraryVersion = 0
    var importing = false
    // Cuenta y sincronización (el mismo Supabase que la PC y Android).
    private(set) var accountEmail: String?
    private(set) var codeSentTo: String?
    private(set) var accountBusy = false
    private(set) var syncing = false
    /// Cuenta de Google para los videos con restricción de edad (opcional).
    private(set) var youtubeConnected = false
    @ObservationIgnored private var syncLoop: Task<Void, Never>?
    /// Aviso corto abajo de la pantalla.
    var notice: String?
    /// Playlist que llegó por un link de Surco y hay que abrir en Biblioteca.
    var openRequest: String?

    /// Para las capturas del CI: qué pantalla abrir y con qué datos.
    let env = ProcessInfo.processInfo.environment

    init() {
        let dir = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("data", isDirectory: true)
        do {
            let core = try Core(dataDir: dir.path)
            core.setYoutubeBridge(bridge: IosYoutubeBridge())
            if let cookies = YoutubeSession.load() {
                _ = core.setYoutubeSession(cookies: cookies)
            }
            self.core = core
            player = Player(core: core)
            startupError = nil
        } catch {
            core = nil
            player = nil
            startupError = "\(error)"
        }
        if let lang = env["SURCO_LANG"] ?? setting("language"), lang == "es" || lang == "en" {
            Lang.current = lang
        }
        if let theme = env["SURCO_THEME"] { try? core?.setSetting(key: "theme", value: theme) }
        loadSettings()
        // Prueba de audio del CI con transición.
        if let c = env["SURCO_CROSSFADE"].flatMap(Double.init) { player?.crossfade = c }
        reload()
        accountEmail = core?.accountEmail()
        youtubeConnected = core?.youtubeSignedIn() ?? false
    }

    // MARK: Cuenta de Google (videos +18)

    func youtubeSignedIn(_ cookies: String) {
        YoutubeSession.save(cookies)
        youtubeConnected = core?.setYoutubeSession(cookies: cookies) ?? false
    }

    func youtubeSignOut() {
        YoutubeSession.clear()
        _ = core?.setYoutubeSession(cookies: nil)
        youtubeConnected = false
    }

    // MARK: Biblioteca

    func reload() {
        playlists = (try? core?.playlists()) ?? []
        home = try? core?.home()
        libraryVersion += 1
    }

    /// Playlists propias (y favoritas), para "Agregar a…".
    var ownPlaylists: [PlaylistSummary] { (try? core?.ownPlaylists()) ?? [] }

    var imported: [PlaylistSummary] {
        playlists.filter { $0.source != "propia" && $0.id != "favoritos" }
    }

    var mine: [PlaylistSummary] {
        playlists.filter { $0.source == "propia" && $0.id != "favoritos" }
    }

    var favorites: PlaylistSummary? { playlists.first { $0.id == "favoritos" } }

    /// Todas menos favoritas, en el orden guardado (el que se arrastra).
    var ordered: [PlaylistSummary] { playlists.filter { $0.id != "favoritos" } }

    /// Mueve playlists arrastrándolas (favoritas queda primera). Se guarda y
    /// se sincroniza con la cuenta, igual que en la PC.
    func movePlaylists(from: IndexSet, to: Int) {
        var rest = ordered
        rest.move(fromOffsets: from, toOffset: to)
        let ids = (favorites.map { [$0.id] } ?? []) + rest.map(\.id)
        try? core?.setPlaylistOrder(ids: ids)
        reload()
    }

    /// Link de una playlist compartida de Surco esperando que se elija
    /// seguirla o guardar una copia (ver `ContentView`).
    var pendingShare: String?

    /// Eligió qué hacer con el link: `follow` la sigue (se actualiza sola),
    /// si no queda una copia propia. Después se abre.
    func openShared(_ link: String, follow: Bool) async {
        guard let core else { return }
        importing = true
        defer { importing = false }
        do {
            let result = try await core.openShared(link: link, follow: follow)
            reload()
            notice = trf("imported", result.playlist.name, Int(result.playlist.trackCount))
            openRequest = result.playlist.id
        } catch {
            notice = message(error, context: tr("import_failed"))
        }
    }

    /// Una playlist que se sigue pasa a ser copia propia (se puede editar).
    func keepCopy(_ id: String) {
        try? core?.keepCopy(id: id)
        reload()
        notice = tr("kept_copy")
    }

    /// Al abrir la app: trae lo nuevo de las playlists que se siguen.
    func refreshFollowed() async {
        guard let core, let r = try? await core.refreshFollowed() else { return }
        if r.changed { reload() }
        if !r.gone.isEmpty {
            notice = trf("followed_gone", r.gone.joined(separator: "», «"))
        }
    }

    /// Importa una playlist de Spotify o de YouTube por su link.
    func importPlaylist(_ link: String) async -> PlaylistSummary? {
        guard let core, !link.isEmpty else { return nil }
        // Link de Surco: primero se elige seguirla o copiarla.
        if core.isSharedLink(link: link) {
            pendingShare = link
            return nil
        }
        importing = true
        defer { importing = false }
        do {
            let result = try await core.importSpotify(link: link)
            reload()
            notice = result.warnings.first
                ?? trf("imported", result.playlist.name, Int(result.playlist.trackCount))
            return result.playlist
        } catch {
            notice = message(error, context: tr("import_failed"))
            return nil
        }
    }

    /// Sube la playlist y devuelve su link para compartir (pide cuenta).
    func sharePlaylist(_ id: String) async -> URL? {
        guard let core else { return nil }
        guard accountEmail != nil else {
            notice = tr("share_needs_account")
            return nil
        }
        do {
            return URL(string: try await core.sharePlaylist(id: id))
        } catch {
            notice = message(error, context: tr("share_failed"))
            return nil
        }
    }

    /// Abrió un link de playlist compartida (surco://p/…): la suma y la abre.
    func openLink(_ url: URL) async {
        guard let core, core.isSharedLink(link: url.absoluteString) else { return }
        pendingShare = url.absoluteString
    }

    func delete(_ id: String) {
        try? core?.deletePlaylist(id: id)
        reload()
    }

    func createPlaylist(_ name: String) -> PlaylistSummary? {
        let p = try? core?.createPlaylist(name: name)
        reload()
        return p
    }

    func rename(_ id: String, to name: String) {
        try? core?.renamePlaylist(id: id, name: name)
        reload()
    }

    func isFavorite(_ song: Song) -> Bool {
        (try? core?.isFavorite(song: song)) ?? false
    }

    func toggleFavorite(_ song: Song) {
        _ = try? core?.toggleFavorite(song: song, name: tr("favorites"))
        reload()
    }

    func add(_ song: Song, to playlist: PlaylistSummary) {
        let added = (try? core?.addToPlaylist(id: playlist.id, song: song)) ?? false
        notice = trf(added ? "added_to" : "already_in", playlist.name)
        reload()
    }

    /// Agrega un video (una recomendada) a una playlist. `false` si ya estaba.
    @discardableResult
    func addVideo(_ video: Video, to playlist: PlaylistDetail) -> Bool {
        let added = (try? core?.addVideoToPlaylist(id: playlist.id, video: video)) ?? false
        let name = playlist.id == "favoritos" ? tr("favorites") : playlist.name
        notice = trf(added ? "added_to" : "already_in", name)
        reload()
        return added
    }

    /// IDs de las playlists que ya tienen la canción ("Ya está" en "Agregar a").
    func playlistsWith(_ song: Song) -> Set<String> {
        Set((try? core?.playlistsWithSong(song: song)) ?? [])
    }

    /// Saca la canción que suena de la playlist de donde sale (desde el
    /// reproductor, que no sabe la posición). Sigue sonando.
    func removeSong(_ song: Song, from id: String) {
        do {
            if let d = try core?.removeSongFromPlaylist(id: id, song: song) {
                notice = trf("removed_from", d.id == "favoritos" ? tr("favorites") : d.name)
            }
        } catch {
            notice = message(error)
        }
        reload()
    }

    func remove(at index: Int, from id: String) -> PlaylistDetail? {
        let d = try? core?.removeFromPlaylist(id: id, index: UInt32(index))
        reload()
        return d
    }

    /// Ordena la playlist (queda guardada así).
    func sort(_ id: String, by order: SortOrder) -> PlaylistDetail? {
        let d = try? core?.sortPlaylist(id: id, by: order)
        reload()
        return d
    }

    /// Mueve una canción dentro de la playlist.
    func move(in id: String, from: Int, to: Int) -> PlaylistDetail? {
        guard from != to, from >= 0, to >= 0 else { return nil }
        let d = try? core?.moveInPlaylist(id: id, from: UInt32(from), to: UInt32(to))
        reload()
        return d
    }

    // MARK: Cambiar el video

    /// Los videos posibles para una canción (busca más si tenía pocos).
    func videoOptions(_ song: Song) async throws -> Resolved {
        guard let core else { throw CancellationError() }
        return try await core.videoOptions(song: song)
    }

    /// Búsqueda de entrada para elegir el video a mano (título y artistas).
    func manualQuery(_ song: Song) -> String {
        core?.manualQuery(song: song) ?? song.title
    }

    /// Busca a mano el video de una canción (palabras o link de YouTube).
    func findVideos(_ song: Song, query: String) async throws -> [Video] {
        guard let core else { throw CancellationError() }
        return try await core.findVideos(song: song, query: query)
    }

    /// El usuario eligió un video (de la lista, de su búsqueda o de un
    /// link): queda guardado y, si suena, sigue con ese video.
    func useVideo(_ song: Song, video: Video) {
        do {
            _ = try core?.useVideo(song: song, video: video)
            player?.changeVideo(for: song, to: video.id)
            notice = tr("change_video_done")
            reload()
        } catch {
            notice = message(error)
        }
    }

    /// Elige otro video para la canción: queda guardado y, si suena, sigue
    /// con ese video desde el mismo segundo.
    func chooseVideo(_ song: Song, video: String) {
        do {
            _ = try core?.chooseVideo(song: song, youtubeId: video)
            player?.changeVideo(for: song, to: video)
            notice = tr("change_video_done")
            reload()
        } catch {
            notice = message(error)
        }
    }

    // MARK: Ajustes

    func setting(_ key: String) -> String? {
        (try? core?.setting(key: key)) ?? nil
    }

    private func loadSettings() {
        autoplay = setting("autoplay") != "0"
        if let saved = EqSettings.parse(setting("equalizer")) {
            eq = saved
            Eq.set(saved)
        }
        player?.radio = autoplay
        normalize = setting("normalize") == "1"
        crossfade = Int(setting("crossfade") ?? "") ?? 0
        player?.normalize = normalize
        player?.crossfade = Double(crossfade)
        palette = ThemePalette.named(
            setting("theme"), background: setting("theme_background"), accent: setting("theme_accent")
        )
    }

    func setTheme(_ id: String) {
        try? core?.setSetting(key: "theme", value: id)
        loadSettings()
    }

    /// Color de acento propio: pasa al tema personalizado con el fondo actual.
    func setAccent(_ color: Color) {
        try? core?.setSetting(key: "theme_background", value: palette.background.hexString)
        try? core?.setSetting(key: "theme_accent", value: color.hexString)
        try? core?.setSetting(key: "theme", value: "custom")
        loadSettings()
    }

    /// Idioma de la app ("es" o "en"); el mismo ajuste que la PC.
    func setLanguage(_ code: String) {
        guard code != Lang.current else { return }
        Lang.current = code
        try? core?.setSetting(key: "language", value: code)
    }

    func toggleAutoplay() {
        autoplay.toggle()
        player?.radio = autoplay
        try? core?.setSetting(key: "autoplay", value: autoplay ? "1" : "0")
    }

    func toggleNormalize() {
        normalize.toggle()
        player?.normalize = normalize
        try? core?.setSetting(key: "normalize", value: normalize ? "1" : "0")
    }

    /// Segundos que se ofrecen para la transición.
    static let crossfades = [0, 3, 6, 10]

    func setCrossfade(_ seconds: Int) {
        crossfade = seconds
        player?.crossfade = Double(seconds)
        try? core?.setSetting(key: "crossfade", value: String(seconds))
    }

    func setEq(_ settings: EqSettings) {
        eq = settings
        Eq.set(settings)
        try? core?.setSetting(key: "equalizer", value: settings.format())
        player?.refreshEq()
    }

    // MARK: Cuenta

    /// Mientras la app está abierta: manda lo que cambió cada 15 s y trae lo
    /// de la nube cada 5 min (como la PC y Android).
    func startSyncLoop() {
        guard syncLoop == nil else { return }
        syncLoop = Task { [weak self] in
            var sincePull = 0.0
            await self?.syncNow(quiet: true)
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                sincePull += 15
                guard let self, self.accountEmail != nil else { continue }
                if (self.core?.hasPendingChanges() ?? false) || sincePull >= 300 {
                    sincePull = 0
                    await self.syncNow(quiet: true)
                }
            }
        }
    }

    func stopSyncLoop() {
        syncLoop?.cancel()
        syncLoop = nil
    }

    /// `quiet`: la sincronización de fondo. Sin internet no avisa nada (ya
    /// se intenta de nuevo sola); los avisos quedan para cuando la pide el
    /// usuario.
    func syncNow(quiet: Bool = false) async {
        guard let core, accountEmail != nil, !syncing else { return }
        syncing = true
        defer { syncing = false }
        do {
            let r = try await core.syncNow()
            if !r.changed.isEmpty {
                if r.changed.contains("settings") { loadSettings() }
                reload()
            }
        } catch SurcoError.SignedOut(let m) {
            accountEmail = nil
            notice = m
        } catch {
            let text = message(error)
            if quiet && [tr("error_offline"), tr("error_timeout")].contains(text) { return }
            notice = text
        }
    }

    func sendCode(_ email: String) async {
        guard let core, !accountBusy else { return }
        accountBusy = true
        defer { accountBusy = false }
        do {
            let clean = email.trimmingCharacters(in: .whitespaces)
            try await core.sendCode(email: clean)
            codeSentTo = clean
        } catch {
            notice = message(error)
        }
    }

    func verifyCode(_ code: String) async {
        // El código sirve una sola vez: un segundo toque daba 403.
        guard let core, let email = codeSentTo, !accountBusy else { return }
        accountBusy = true
        defer { accountBusy = false }
        do {
            accountEmail = try await core.verifyCode(email: email, code: code)
            codeSentTo = nil
            await syncNow()
        } catch {
            notice = message(error)
        }
    }

    func changeEmail() { codeSentTo = nil }

    func signOut() async {
        try? await core?.signOut()
        accountEmail = nil
    }

    func deleteAccount() async {
        guard let core else { return }
        accountBusy = true
        defer { accountBusy = false }
        do {
            try await core.deleteAccount()
            accountEmail = nil
        } catch {
            notice = message(error)
        }
    }

    func version() -> String { core?.version() ?? "" }
}
