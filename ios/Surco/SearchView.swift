import SwiftUI

/// Buscador de YouTube: tocar un resultado lo pone a sonar con radio atrás.
struct SearchView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var results: [Video] = []
    @State private var searching = false
    @State private var error: String?

    var body: some View {
        NavigationStack {
            List {
                if let error {
                    Text(error).foregroundStyle(.red).listRowBackground(Palette.panel)
                }
                ForEach(results, id: \.id) { video in
                    Button {
                        model.player?.play(video: video)
                    } label: {
                        SongRow(
                            video: video.id,
                            title: video.title,
                            subtitle: [video.channel, video.durationSecs.map { formatTime(Double($0)) }]
                                .compactMap { $0 }.joined(separator: " · "),
                            active: model.player?.current?.video == video.id
                        )
                    }
                    .listRowBackground(Palette.background)
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(Palette.background)
            .overlay {
                if searching {
                    ProgressView()
                } else if results.isEmpty && error == nil {
                    ContentUnavailableView(
                        "Buscá una canción",
                        systemImage: "music.magnifyingglass",
                        description: Text("Canciones y videos de YouTube")
                    )
                }
            }
            .navigationTitle("Buscar")
            .searchable(text: $query, prompt: "Canción o artista")
            .onSubmit(of: .search) { Task { await search() } }
        }
        .task {
            if let q = model.env["SURCO_QUERY"], results.isEmpty {
                query = q
                await search()
                if model.env["SURCO_SCREEN"] == "player", let first = results.first {
                    model.player?.play(video: first)
                }
            }
        }
    }

    private func search() async {
        guard let core = model.core, !query.isEmpty else { return }
        searching = true
        error = nil
        defer { searching = false }
        do {
            results = try await core.searchVideos(query: query, limit: 25)
        } catch {
            self.error = "\(error)"
        }
    }
}
