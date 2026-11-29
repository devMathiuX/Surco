import Foundation
import Observation

/// Estado de la app: el núcleo de Rust (en la carpeta privada de datos),
/// el reproductor y la biblioteca.
@MainActor
@Observable
final class AppModel {
    let core: Core?
    let player: Player?
    let startupError: String?
    private(set) var playlists: [PlaylistSummary] = []
    var importing = false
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
        reload()
    }

    func reload() {
        playlists = (try? core?.playlists()) ?? []
    }

    /// Importa una playlist de Spotify o de YouTube por su link.
    func importPlaylist(_ link: String) async -> PlaylistSummary? {
        guard let core, !link.isEmpty else { return nil }
        importing = true
        defer { importing = false }
        do {
            let result = try await core.importSpotify(link: link)
            reload()
            notice = result.warnings.first
            return result.playlist
        } catch {
            notice = "\(error)"
            return nil
        }
    }

    func delete(_ playlist: PlaylistSummary) {
        try? core?.deletePlaylist(id: playlist.id)
        reload()
    }
}
