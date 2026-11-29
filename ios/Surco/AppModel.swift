import Foundation
import Observation

/// Estado de la app: abre el núcleo de Rust en la carpeta privada de datos.
@MainActor
@Observable
final class AppModel {
    let core: Core?
    let startupError: String?
    var results: [Video] = []
    var searching = false
    var searchError: String?

    init() {
        let dir = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("data", isDirectory: true)
        do {
            core = try Core(dataDir: dir.path)
            startupError = nil
        } catch {
            core = nil
            startupError = "\(error)"
        }
    }

    func search(_ query: String) async {
        guard let core, !query.isEmpty else { return }
        searching = true
        searchError = nil
        defer { searching = false }
        do {
            results = try await core.searchVideos(query: query, limit: 20)
        } catch {
            searchError = "\(error)"
        }
    }
}
