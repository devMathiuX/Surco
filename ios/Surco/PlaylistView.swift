import SwiftUI

/// Las canciones de una playlist. Tocar una pone a sonar la playlist desde ahí.
/// Los videos que faltan se eligen en segundo plano (para las portadas).
struct PlaylistView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @Environment(\.dismiss) private var dismiss
    let id: String
    @State private var detail: PlaylistDetail?
    @State private var renaming = false
    @State private var newName = ""
    @State private var confirmRemove = false

    var body: some View {
        ZStack {
            Backdrop().ignoresSafeArea()
            if let detail {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 4) {
                        header(detail)
                        ForEach(Array(detail.songs.enumerated()), id: \.offset) { i, song in
                            let item = QueueItem(song: song, video: detail.videos[safe: i] ?? nil, playlistId: detail.id)
                            let current = model.player?.current?.playlistId == detail.id
                                && model.player?.current?.title == song.title
                            SongRow(
                                video: item.video, title: song.title,
                                subtitle: song.artists.joined(separator: ", "),
                                current: current, playing: current && (model.player?.playing ?? false),
                                action: { play(detail, from: i) }
                            ) {
                                SongMenu(item: item, onRemove: detail.editable ? {
                                    self.detail = model.remove(at: i, from: detail.id)
                                } : nil)
                            }
                            .padding(.horizontal, 20)
                        }
                    }
                    .padding(.bottom, 16)
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle(detail.map(title) ?? "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if id != "favoritos" {
                Menu {
                    if detail?.editable == true {
                        Button(tr("rename"), systemImage: "pencil") {
                            newName = detail?.name ?? ""
                            renaming = true
                        }
                    }
                    Button(tr("remove"), systemImage: "trash", role: .destructive) { confirmRemove = true }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
            }
        }
        .alert(tr("rename"), isPresented: $renaming) {
            TextField(tr("playlist_name"), text: $newName)
            Button(tr("cancel"), role: .cancel) {}
            Button(tr("save")) {
                model.rename(id, to: newName)
                load()
            }
        }
        .confirmationDialog(trf("remove_playlist_confirm", detail?.name ?? ""), isPresented: $confirmRemove,
                            titleVisibility: .visible) {
            Button(tr("remove"), role: .destructive) {
                model.delete(id)
                dismiss()
            }
        }
        .task(id: model.libraryVersion) { load() }
        .task { await resolveMissing() }
    }

    private func title(_ d: PlaylistDetail) -> String { d.id == "favoritos" ? tr("favorites") : d.name }

    private func header(_ d: PlaylistDetail) -> some View {
        VStack(spacing: 14) {
            let summary = PlaylistSummary(id: d.id, name: d.name, trackCount: UInt32(d.songs.count), source: "",
                                          covers: d.videos.compactMap { $0 }.prefix(4).map { $0 })
            PlaylistCover(playlist: summary, size: 200)
                .shadow(color: p.glow ? p.accent.opacity(0.3) : .clear, radius: 24)
            Text(title(d)).font(.title2.bold()).multilineTextAlignment(.center).foregroundStyle(p.text)
            Text(songsCount(d.songs.count)).font(.subheadline).foregroundStyle(p.secondary)
            HStack(spacing: 12) {
                PillButton(title: tr("play_all"), icon: "play.fill") { play(d, from: 0) }
                Button {
                    if !(model.player?.shuffle ?? false) { model.player?.toggleShuffle() }
                    play(d, from: Int.random(in: 0..<max(d.songs.count, 1)))
                } label: {
                    Image(systemName: "shuffle")
                        .font(.title3)
                        .foregroundStyle(p.accent)
                        .frame(width: 50, height: 46)
                        .background(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 23))
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 14)
    }

    private func load() {
        detail = try? model.core?.playlist(id: id)
    }

    private func play(_ detail: PlaylistDetail, from start: Int) {
        guard !detail.songs.isEmpty else { return }
        let items = detail.songs.enumerated().map { i, song in
            QueueItem(song: song, video: detail.videos[safe: i] ?? nil, playlistId: detail.id)
        }
        model.player?.play(items, at: start, from: title(detail))
    }

    /// Elige de a uno los videos que faltan (primero los de arriba).
    private func resolveMissing() async {
        guard let core = model.core else { return }
        if detail == nil { load() }
        var i = 0
        while let d = detail, i < d.songs.count, !Task.isCancelled {
            if d.videos[safe: i] ?? nil == nil, let resolved = try? await core.resolve(song: d.songs[i]) {
                if var current = detail, current.id == d.id, current.videos.indices.contains(i) {
                    current.videos[i] = resolved.youtubeId
                    detail = current
                }
            }
            i += 1
        }
    }
}
