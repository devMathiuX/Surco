import SwiftUI
import UIKit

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
    /// Lo que se busca dentro de la playlist (como en la PC).
    @State private var query = ""
    /// Recomendadas al final (parecidas a canciones de la playlist).
    @State private var recs: [Video] = []
    @State private var recsState = RecsState.idle
    /// Moviendo canciones a mano (arrastrando, como en la cola).
    @State private var reordering = false
    /// Ids fijos de las filas mientras se arrastra (las canciones pueden
    /// repetirse, y con ids por posición la lista salta al soltar).
    @State private var rowIds: [UUID] = []

    enum RecsState { case idle, loading, ready, failed }

    var body: some View {
        ZStack {
            Backdrop().ignoresSafeArea()
            if let detail, reordering {
                reorderList(detail)
            } else if let detail {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 4) {
                        header(detail)
                        songRows(detail)
                    }
                    .padding(.bottom, 16)
                }
                // Capturas del CI: abrir la playlist abajo, en las recomendadas.
                .defaultScrollAnchor(model.env["SURCO_SCROLL"] == "bottom" ? .bottom : .top)
                .scrollDismissesKeyboard(.immediately)
                .simultaneousGesture(TapGesture().onEnded { hideKeyboard() })
                .miniPlayerRoom()
            } else {
                ProgressView()
            }
        }
        .navigationTitle(detail.map(title) ?? "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if reordering {
                Button(tr("sort_done")) { reordering = false }
            } else {
                menu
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
        .task(id: model.libraryVersion) {
            load()
            // Capturas del CI: entrar directo a mover canciones.
            if model.env["SURCO_REORDER"] == "1", !reordering, let d = detail {
                rowIds = d.songs.map { _ in UUID() }
                reordering = true
            }
        }
        .task { await resolveMissing() }
        // Las recomendadas, apenas se conoce el video de alguna canción.
        .task(id: detail?.videos.contains { $0 != nil } ?? false) {
            if recsState == .idle { await loadRecs() }
        }
    }

    private var menu: some View {
        Menu {
            if detail?.followed == true {
                Button(tr("keep_copy"), systemImage: "square.on.square") {
                    model.keepCopy(id)
                    load()
                }
            }
            if detail?.editable == true, (detail?.songs.count ?? 0) > 1 {
                Menu {
                    ForEach([SortOrder.title, .artist, .album, .duration, .reverse], id: \.self) { order in
                        Button(sortLabel(order)) {
                            if let d = model.sort(id, by: order) { detail = d }
                        }
                    }
                    Button(tr("sort_manual"), systemImage: "arrow.up.arrow.down") {
                        query = ""
                        rowIds = (detail?.songs ?? []).map { _ in UUID() }
                        reordering = true
                    }
                } label: {
                    Label(tr("sort"), systemImage: "arrow.up.arrow.down")
                }
            }
            if detail?.songs.isEmpty == false, detail?.followed != true {
                Button(tr("share_link"), systemImage: "square.and.arrow.up") {
                    Task { await share() }
                }
            }
            if id != "favoritos" {
                // Cualquier playlist se puede renombrar (también las
                // importadas), menos favoritas.
                if detail?.followed != true {
                    Button(tr("rename"), systemImage: "pencil") {
                        newName = detail?.name ?? ""
                        renaming = true
                    }
                }
                Button(tr("remove"), systemImage: "trash", role: .destructive) { confirmRemove = true }
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
    }

    /// Las canciones con la manija para arrastrarlas, igual que la cola.
    private func reorderList(_ detail: PlaylistDetail) -> some View {
        List {
            ForEach(Array(zip(rowIds, detail.songs.indices)), id: \.0) { _, i in
                let song = detail.songs[i]
                HStack(spacing: 12) {
                    Cover(video: detail.videos[safe: i] ?? nil, size: 42)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(song.title).lineLimit(1).foregroundStyle(p.text)
                        Text(song.artists.joined(separator: ", ")).font(.caption).lineLimit(1)
                            .foregroundStyle(p.secondary)
                    }
                }
                .listRowBackground(Color.clear)
            }
            .onMove { from, to in
                guard let i = from.first else { return }
                // `to` cuenta la fila antes de sacarla; el núcleo, después.
                let dest = to > i ? to - 1 : to
                rowIds.move(fromOffsets: from, toOffset: to)
                if let d = model.move(in: id, from: i, to: dest) { self.detail = d }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .environment(\.editMode, .constant(.active))
        .miniPlayerRoom()
    }

    private func sortLabel(_ order: SortOrder) -> String {
        switch order {
        case .title: tr("sort_title")
        case .artist: tr("sort_artist")
        case .album: tr("sort_album")
        case .duration: tr("sort_duration")
        case .reverse: tr("sort_reverse")
        }
    }

    @ViewBuilder
    private func songRows(_ detail: PlaylistDetail) -> some View {
        if !detail.songs.isEmpty {
            searchField
        }
        let shown = shownIndices(detail)
        if shown.isEmpty, !detail.songs.isEmpty {
            note(trf("playlist_no_matches", query.trimmingCharacters(in: .whitespaces)))
        }
        ForEach(shown, id: \.self) { i in
            let song = detail.songs[i]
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
        // Las seguidas no se editan: agregar recomendadas no aplica.
        if !detail.followed {
            recommendations(detail)
        }
    }

    /// Buscador dentro de la playlist: título, artista o álbum, sin
    /// mayúsculas ni tildes (lo decide el núcleo, igual que en la PC).
    private var searchField: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(p.secondary)
            TextField(tr("playlist_search"), text: $query)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .foregroundStyle(p.text)
            if !query.isEmpty {
                Button { query = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(p.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tr("clear"))
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 12, style: .continuous))
        .padding(.horizontal, 20)
        .padding(.bottom, 8)
    }

    /// Las canciones que se ven: todas, o las que coinciden con lo buscado.
    /// Tocar una pone a sonar la playlist entera desde esa.
    private func shownIndices(_ d: PlaylistDetail) -> [Int] {
        if query.trimmingCharacters(in: .whitespaces).isEmpty { return Array(d.songs.indices) }
        return filterSongs(songs: d.songs, query: query).map { Int($0) }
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
            if d.followed {
                // La seguís: se actualiza sola; para editarla, una copia.
                VStack(spacing: 8) {
                    Text(tr("followed_hint")).font(.footnote).foregroundStyle(p.secondary)
                        .multilineTextAlignment(.center)
                    Button(tr("keep_copy")) {
                        model.keepCopy(d.id)
                        load()
                    }
                    .font(.subheadline)
                    .foregroundStyle(p.accent)
                }
            }
            HStack(spacing: 12) {
                PillButton(title: tr("play_all"), icon: "play.fill") { play(d, from: 0) }
                Button {
                    play(d, from: Int.random(in: 0..<max(d.songs.count, 1)), shuffle: true)
                } label: {
                    let on = shuffleOn(d)
                    Image(systemName: "shuffle")
                        .font(.title3)
                        .foregroundStyle(on ? p.onAccent : p.accent)
                        .background(on ? p.accent : .clear, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 23))
                        .frame(width: 50, height: 46)
                        .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 23))
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 14)
    }

    /// Sube la playlist y abre el menú de compartir del sistema con el link.
    private func share() async {
        guard let url = await model.sharePlaylist(id) else { return }
        let text = trf("share_text", detail?.name ?? "", url.absoluteString)
        let sheet = UIActivityViewController(activityItems: [text], applicationActivities: nil)
        guard let scene = UIApplication.shared.connectedScenes.first(where: { $0.activationState == .foregroundActive }) as? UIWindowScene,
              var top = scene.keyWindow?.rootViewController else { return }
        while let next = top.presentedViewController { top = next }
        sheet.popoverPresentationController?.sourceView = top.view
        top.present(sheet, animated: true)
    }

    private func load() {
        detail = try? model.core?.playlist(id: id)
    }

    private func play(_ detail: PlaylistDetail, from start: Int, shuffle: Bool? = nil) {
        guard !detail.songs.isEmpty else { return }
        let items = detail.songs.enumerated().map { i, song in
            QueueItem(song: song, video: detail.videos[safe: i] ?? nil, playlistId: detail.id)
        }
        model.player?.play(items, at: start, from: title(detail), shuffle: shuffle)
    }

    /// La playlist quedó en aleatorio (la que suena según el reproductor;
    /// otra, según lo guardado).
    private func shuffleOn(_ d: PlaylistDetail) -> Bool {
        if let player = model.player, player.current?.playlistId == d.id { return player.shuffle }
        return Player.shuffleOn(d.id)
    }

    // MARK: Recomendadas

    @ViewBuilder
    private func recommendations(_ d: PlaylistDetail) -> some View {
        SectionTitle(tr("recommended")) {
            if recsState != .loading, d.videos.contains(where: { $0 != nil }) {
                Button { Task { await loadRecs() } } label: {
                    Label(tr("other_recs"), systemImage: "arrow.clockwise").font(.subheadline)
                }
                .foregroundStyle(p.accent)
            }
        }
        switch recsState {
        case .loading:
            ProgressView().frame(maxWidth: .infinity).padding(.vertical, 12)
        case .failed:
            note(tr("recs_failed"))
        case .ready where recs.isEmpty:
            note(tr("recs_empty"))
        case .idle:
            note(tr(d.songs.isEmpty ? "recs_add_songs" : "recs_need_songs"))
        default:
            ForEach(recs, id: \.id) { video in
                HStack(spacing: 4) {
                    SongRow(
                        video: video.id, title: video.title, subtitle: video.channel ?? "",
                        action: { model.player?.play(video: video, from: tr("recommended")) }
                    ) {
                        SongMenu(item: QueueItem(video: video))
                    }
                    Button {
                        if model.addVideo(video, to: d) {
                            recs.removeAll { $0.id == video.id }
                        }
                    } label: {
                        Image(systemName: "plus.circle.fill")
                            .font(.title2)
                            .foregroundStyle(p.accent)
                            .frame(width: 40, height: 40)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(tr("add_to"))
                }
                .padding(.horizontal, 20)
            }
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.subheadline)
            .foregroundStyle(p.secondary)
            .padding(.horizontal, 20)
            .padding(.vertical, 6)
    }

    /// Parecidas (Mix de YouTube) a dos canciones de la playlist: una al
    /// azar y la última (como en la PC). Cada vez que se piden salen otras.
    private func loadRecs() async {
        guard let core = model.core, let d = detail else { return }
        let videos = d.videos.compactMap { $0 }
        guard let random = videos.randomElement(), let last = videos.last else { return }
        recsState = .loading
        let seeds = random == last ? [random] : [random, last]
        let avoid = videos + recs.map(\.id)
        let titles = d.songs.map(\.title)
        var lists: [[Video]] = []
        for seed in seeds {
            if let list = try? await core.similar(videoId: seed, avoidIds: avoid, avoidTitles: titles, limit: 10) {
                lists.append(list)
            }
        }
        // Mezcladas, para que no salgan todas del mismo artista.
        var out: [Video] = []
        var seen = Set<String>()
        for i in 0..<(lists.map(\.count).max() ?? 0) {
            for list in lists where i < list.count && seen.insert(list[i].id).inserted {
                out.append(list[i])
            }
        }
        recs = Array(out.prefix(10))
        recsState = lists.isEmpty ? .failed : .ready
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
