import SwiftUI

/// Pantalla de la fase 1: prueba que el núcleo de Rust anda en iOS
/// (versión, biblioteca y búsqueda en YouTube).
struct ContentView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ProcessInfo.processInfo.environment["SURCO_QUERY"] ?? ""

    var body: some View {
        NavigationStack {
            List {
                Section("Núcleo") {
                    if let core = model.core {
                        LabeledContent("Versión", value: core.version())
                        LabeledContent("Playlists", value: "\((try? core.playlists().count) ?? 0)")
                    } else {
                        Text(model.startupError ?? "Sin núcleo").foregroundStyle(.red)
                    }
                }
                Section("Buscar") {
                    TextField("Canción o artista", text: $query)
                        .onSubmit { Task { await model.search(query) } }
                    if model.searching { ProgressView() }
                    if let error = model.searchError {
                        Text(error).foregroundStyle(.red)
                    }
                    ForEach(model.results, id: \.id) { video in
                        VStack(alignment: .leading) {
                            Text(video.title).lineLimit(1)
                            Text(video.channel ?? "").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                }
            }
            .navigationTitle("Surco")
        }
        .task {
            if !query.isEmpty { await model.search(query) }
        }
    }
}
