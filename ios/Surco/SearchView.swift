import SwiftUI

/// Buscador de YouTube: tocar un resultado lo pone a sonar con radio atrás.
/// Busca mientras se escribe (después de una pausa corta, como en la PC).
struct SearchView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    /// Sube cada vez que se toca la pestaña Buscar (o el buscador de Inicio).
    var focusRequest = 0
    @State private var query = ""
    /// El campo de búsqueda activo (con el cursor y el teclado abiertos).
    @State private var searchActive = false
    @State private var fieldFocused = false
    @State private var results: [Video] = []
    @State private var artists: [Artist] = []
    @State private var suggestions: [String] = []
    @State private var filter = 0
    @State private var searching = false
    @State private var error: String?
    /// Lo último que se buscó, para no repetir la búsqueda al volver a la pestaña.
    @State private var searched = ""

    /// Pausa al escribir antes de buscar (la misma que en la PC).
    private static let typingPause = Duration.milliseconds(400)

    var body: some View {
        NavigationStack {
            ZStack {
                Backdrop().ignoresSafeArea()
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 6) {
                        // Las sugerencias van en la lista (no en el menú del
                        // buscador, que tapaba todo y no dejaba bajar el teclado).
                        if results.isEmpty && artists.isEmpty && !suggestions.isEmpty {
                            ForEach(suggestions, id: \.self) { s in
                                suggestionRow(s)
                            }
                        }
                        if !results.isEmpty || !artists.isEmpty {
                            filters
                        }
                        if let error {
                            ErrorNote(text: error).frame(maxWidth: .infinity).padding(20)
                        }
                        if filter != 2, let best = results.first {
                            SectionTitle(tr("best_result"))
                            bestCard(best)
                        }
                        if filter != 1, !artists.isEmpty {
                            SectionTitle(tr("filter_artists"))
                            ForEach(artists.prefix(filter == 2 ? 20 : 3), id: \.id) { artist in
                                artistRow(artist)
                            }
                        }
                        if filter != 2, results.count > 1 {
                            SectionTitle(tr("songs_found"))
                            ForEach(results.dropFirst(), id: \.id) { video in
                                row(video)
                            }
                        }
                    }
                    .padding(.bottom, 16)
                }
                .miniPlayerRoom()
                // Tocar cualquier parte o deslizar baja el teclado.
                .scrollDismissesKeyboard(.immediately)
                .simultaneousGesture(TapGesture().onEnded { hideKeyboard() })
                .overlay {
                    if searching {
                        ProgressView()
                    } else if results.isEmpty && artists.isEmpty && error == nil && suggestions.isEmpty {
                        ContentUnavailableView(tr("nav_search"), systemImage: "music.magnifyingglass",
                                               description: Text(tr("search_hint")))
                    }
                }
            }
            .navigationTitle(tr("nav_search"))
            // Siempre arriba y a la vista: con la ubicación automática se
            // escondía al bajar la lista y en iOS 26 se iba abajo, debajo del
            // reproductor chico.
            .searchable(text: $query, isPresented: $searchActive,
                        placement: .navigationBarDrawer(displayMode: .always),
                        prompt: tr("search_hint"))
            .searchFieldFocus($fieldFocused)
            .onSubmit(of: .search) { hideKeyboard() }
            .task(id: query) { await live() }
        }
        // Tocar Buscar selecciona el campo y abre el teclado, como en Android.
        .onChange(of: focusRequest, initial: true) {
            guard focusRequest > 0 else { return }
            Task {
                // La primera vez la barra recién se arma: darle un instante.
                try? await Task.sleep(for: .milliseconds(150))
                searchActive = true
                fieldFocused = true
            }
        }
        .task {
            if model.env["SURCO_SCREEN"] == "search", let q = model.env["SURCO_QUERY"], results.isEmpty {
                query = q
            }
        }
    }

    private func suggestionRow(_ text: String) -> some View {
        Button {
            query = text
            hideKeyboard()
        } label: {
            HStack(spacing: 12) {
                Image(systemName: "magnifyingglass").foregroundStyle(p.secondary)
                Text(text).lineLimit(1).foregroundStyle(p.text)
                Spacer(minLength: 0)
                Image(systemName: "arrow.up.left").font(.footnote).foregroundStyle(p.secondary)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var filters: some View {
        HStack(spacing: 8) {
            ForEach(Array(["filter_all", "filter_songs", "filter_artists"].enumerated()), id: \.offset) { i, key in
                Button { filter = i } label: {
                    Text(tr(key))
                        .font(.subheadline.weight(.medium))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 7)
                        .foregroundStyle(filter == i ? p.onAccent : p.text)
                        .surface(filter == i ? p.accent : p.raised,
                                    in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 16, style: .continuous))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, 8)
    }

    private func bestCard(_ video: Video) -> some View {
        Button { model.player?.play(video: video) } label: {
            HStack(spacing: 16) {
                Cover(video: video.id, size: 96, corner: p.corner)
                VStack(alignment: .leading, spacing: 4) {
                    Text(video.title).font(.headline).lineLimit(2).foregroundStyle(p.text)
                    Text(video.channel ?? "").font(.subheadline).foregroundStyle(p.secondary)
                    Label(tr("play"), systemImage: "play.fill")
                        .font(.subheadline.weight(.semibold))
                        .padding(.horizontal, 12).padding(.vertical, 6)
                        .foregroundStyle(p.onAccent)
                        .background(p.accent, in: Capsule())
                        .padding(.top, 4)
                }
                Spacer(minLength: 0)
            }
            .padding(14)
            .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 20)
    }

    private func row(_ video: Video) -> some View {
        let item = QueueItem(video: video)
        let current = model.player?.current?.video == video.id
        return SongRow(
            video: video.id,
            title: video.title,
            subtitle: [video.channel, video.durationSecs.map { formatTime(Double($0)) }]
                .compactMap { $0 }.joined(separator: " · "),
            current: current,
            playing: current && (model.player?.playing ?? false),
            action: { model.player?.play(video: video) }
        ) {
            SongMenu(item: item)
        }
        .padding(.horizontal, 20)
    }

    private func artistRow(_ artist: Artist) -> some View {
        Button {
            query = artist.name
            filter = 1
        } label: {
            HStack(spacing: 12) {
                Image(systemName: "person.fill")
                    .foregroundStyle(p.secondary)
                    .frame(width: 48, height: 48)
                    .surface(p.raised, in: Circle())
                VStack(alignment: .leading, spacing: 2) {
                    Text(artist.name).fontWeight(.medium).foregroundStyle(p.text)
                    Text(artist.followers.map { trf("subscribers", compact($0)) } ?? tr("artist"))
                        .font(.footnote).foregroundStyle(p.secondary)
                }
                Spacer()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 20)
    }

    /// Cada vez que cambia el texto: espera a que se deje de escribir y
    /// busca. Si se sigue escribiendo, SwiftUI cancela esta tarea y la
    /// búsqueda nueva reemplaza a la vieja.
    private func live() async {
        let text = query.trimmingCharacters(in: .whitespaces)
        if text.isEmpty {
            results = []
            artists = []
            suggestions = []
            error = nil
            searched = ""
            return
        }
        guard text != searched else { return }
        try? await Task.sleep(for: Self.typingPause)
        guard !Task.isCancelled else { return }
        await withTaskGroup(of: Void.self) { group in
            group.addTask { await suggest(text) }
            group.addTask { await search(text) }
        }
    }

    private func search(_ text: String) async {
        guard let core = model.core else { return }
        searching = true
        defer { searching = false }
        do {
            async let videos = core.searchVideos(query: text, limit: 25)
            async let found = core.searchArtists(query: text, limit: 10)
            let newResults = try await videos
            let newArtists = (try? await found) ?? []
            // Llegó tarde: ya se escribió otra cosa.
            guard !Task.isCancelled else { return }
            results = newResults
            artists = newArtists
            error = nil
            searched = text
        } catch {
            guard !Task.isCancelled else { return }
            self.error = message(error)
        }
    }

    private func suggest(_ text: String) async {
        guard let core = model.core, text.count >= 2 else {
            suggestions = []
            return
        }
        let found = (try? await core.suggestions(query: text, lang: Lang.current)) ?? []
        guard !Task.isCancelled else { return }
        suggestions = found
    }
}

/// 1234567 -> "1,2 M".
func compact(_ n: UInt64) -> String {
    let d = Double(n)
    if d >= 1_000_000 { return String(format: "%.1f M", d / 1_000_000) }
    if d >= 1_000 { return String(format: "%.0f K", d / 1_000) }
    return "\(n)"
}

private extension View {
    /// Foco directo en el campo de búsqueda (iOS 18+); en iOS 17 alcanza con
    /// activar el buscador.
    @ViewBuilder
    func searchFieldFocus(_ focused: Binding<Bool>) -> some View {
        if #available(iOS 18.0, *) {
            modifier(SearchFocus(focused: focused))
        } else {
            self
        }
    }
}

@available(iOS 18.0, *)
private struct SearchFocus: ViewModifier {
    @Binding var focused: Bool
    @FocusState private var state: Bool

    func body(content: Content) -> some View {
        content
            .searchFocused($state)
            .onChange(of: focused) { if focused { state = true; focused = false } }
    }
}
