import SwiftUI

/// Playlists importadas o propias, e importar por link.
struct LibraryView: View {
    @Environment(AppModel.self) private var model
    @State private var link = ""
    @State private var path = NavigationPath()

    var body: some View {
        NavigationStack(path: $path) {
            List {
                Section {
                    HStack {
                        TextField("Link de Spotify o YouTube", text: $link)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .submitLabel(.go)
                            .onSubmit { Task { await importLink() } }
                        if model.importing {
                            ProgressView()
                        } else {
                            Button("Importar") { Task { await importLink() } }
                                .disabled(link.isEmpty)
                        }
                    }
                    if let notice = model.notice {
                        Text(notice).font(.footnote).foregroundStyle(Palette.secondary)
                    }
                } header: {
                    Text("Importar playlist")
                }
                .listRowBackground(Palette.panel)

                Section("Tus playlists") {
                    ForEach(model.playlists, id: \.id) { playlist in
                        NavigationLink(value: playlist.id) {
                            HStack(spacing: 12) {
                                Cover(video: playlist.covers.first, size: 52)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(playlist.name).lineLimit(1).foregroundStyle(Palette.text)
                                    Text("\(playlist.trackCount) canciones")
                                        .font(.footnote).foregroundStyle(Palette.secondary)
                                }
                            }
                        }
                        .swipeActions {
                            Button("Borrar", role: .destructive) { model.delete(playlist) }
                        }
                    }
                }
                .listRowBackground(Palette.background)
            }
            .scrollContentBackground(.hidden)
            .background(Palette.background)
            .navigationTitle("Biblioteca")
            .navigationDestination(for: String.self) { id in
                PlaylistView(id: id)
            }
        }
        .task {
            if let l = model.env["SURCO_IMPORT"], model.playlists.isEmpty {
                link = l
                await importLink()
            }
        }
    }

    private func importLink() async {
        let text = link.trimmingCharacters(in: .whitespacesAndNewlines)
        if let playlist = await model.importPlaylist(text) {
            link = ""
            path.append(playlist.id)
        }
    }
}

/// Las canciones de una playlist. Tocar una pone a sonar la playlist desde ahí.
struct PlaylistView: View {
    @Environment(AppModel.self) private var model
    let id: String
    @State private var detail: PlaylistDetail?

    var body: some View {
        List {
            if let detail {
                Button {
                    play(detail, from: 0)
                } label: {
                    Label("Reproducir", systemImage: "play.fill")
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 10)
                        .foregroundStyle(.white)
                        .background(Palette.accent, in: Capsule())
                }
                .buttonStyle(.plain)
                .listRowBackground(Palette.background)
                .listRowSeparator(.hidden)

                ForEach(Array(detail.songs.enumerated()), id: \.offset) { i, song in
                    Button {
                        play(detail, from: i)
                    } label: {
                        SongRow(
                            video: detail.videos[safe: i] ?? nil,
                            title: song.title,
                            subtitle: song.artists.joined(separator: ", "),
                            active: model.player?.current?.playlistId == detail.id
                                && model.player?.current?.title == song.title
                        )
                    }
                    .listRowBackground(Palette.background)
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Palette.background)
        .navigationTitle(detail?.name ?? "")
        .task { detail = try? model.core?.playlist(id: id) }
    }

    private func play(_ detail: PlaylistDetail, from start: Int) {
        let items = detail.songs.enumerated().map { i, song in
            QueueItem(song: song, video: detail.videos[safe: i] ?? nil, playlistId: detail.id)
        }
        model.player?.play(items, at: start)
    }
}

extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}
