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
    /// Cambia cuando cambia una playlist o las favoritas (para releer).
    private(set) var libraryVersion = 0
    var importing = false
    /// Aviso corto abajo de la pantalla.
    var notice: String?

    /// Para las capturas del CI: qué pantalla abrir y con qué datos.
    let env = ProcessInfo.processInfo.environment

    init() {
        let dir = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("data", isDirectory: true)
        do {
            let core = try Core(dataDir: dir.path)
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
        reload()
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

    /// Importa una playlist de Spotify o de YouTube por su link.
    func importPlaylist(_ link: String) async -> PlaylistSummary? {
        guard let core, !link.isEmpty else { return nil }
        importing = true
        defer { importing = false }
        do {
            let result = try await core.importSpotify(link: link)
            reload()
            notice = result.warnings.first
                ?? trf("imported", result.playlist.name, Int(result.playlist.trackCount))
            return result.playlist
        } catch {
            notice = "\(tr("import_failed")): \(message(error))"
            return nil
        }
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

    func remove(at index: Int, from id: String) -> PlaylistDetail? {
        let d = try? core?.removeFromPlaylist(id: id, index: UInt32(index))
        reload()
        return d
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

    func toggleAutoplay() {
        autoplay.toggle()
        player?.radio = autoplay
        try? core?.setSetting(key: "autoplay", value: autoplay ? "1" : "0")
    }

    func setEq(_ settings: EqSettings) {
        eq = settings
        Eq.set(settings)
        try? core?.setSetting(key: "equalizer", value: settings.format())
        player?.refreshEq()
    }

    func version() -> String { core?.version() ?? "" }
}

/// El mensaje de un error del núcleo, sin el nombre del tipo.
func message(_ error: Error) -> String {
    if let e = error as? SurcoError {
        switch e {
        case .Invalid(let m), .Network(let m), .Storage(let m), .SignedOut(let m), .Paused(let m):
            return m
        }
    }
    return error.localizedDescription
}
