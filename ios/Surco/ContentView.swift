import SwiftUI

/// Pestañas (Inicio, Buscar, Biblioteca) con el reproductor chico abajo.
/// El reproductor flota encima; cada lista deja su lugar con
/// `miniPlayerRoom()` (un `safeAreaInset` acá afuera no llegaba a las
/// pantallas que se abren adentro, como una playlist, y las tapaba).
struct ContentView: View {
    @Environment(AppModel.self) private var model
    @State private var tab = 0
    @State private var showPlayer = false
    /// Sube cada vez que se toca Buscar: el buscador abre su campo y el teclado.
    @State private var searchTaps = 0

    var body: some View {
        let p = model.palette
        Group {
            if let error = model.startupError {
                Text(error).foregroundStyle(.red).padding()
            } else if let player = model.player {
                TabView(selection: Binding(get: { tab }, set: { new in
                    // También cuando ya se estaba en Buscar.
                    if new == 1 { searchTaps += 1 }
                    tab = new
                })) {
                    HomeView(openSearch: { tab = 1; searchTaps += 1 })
                        .overlay(alignment: .bottom) { MiniPlayer(player: player, open: $showPlayer) }
                        .tabItem { Label(tr("nav_home"), systemImage: "house.fill") }
                        .tag(0)
                    SearchView(focusRequest: searchTaps)
                        .overlay(alignment: .bottom) { MiniPlayer(player: player, open: $showPlayer) }
                        .tabItem { Label(tr("nav_search"), systemImage: "magnifyingglass") }
                        .tag(1)
                    LibraryView()
                        .overlay(alignment: .bottom) { MiniPlayer(player: player, open: $showPlayer) }
                        .tabItem { Label(tr("nav_library"), systemImage: "square.stack.fill") }
                        .tag(2)
                }
                .sheet(isPresented: $showPlayer) {
                    PlayerView(player: player)
                        .presentationDragIndicator(.visible)
                        .environment(\.palette, p)
                        .environment(model)
                }
                .sheet(item: Binding(get: { model.changeVideoFor }, set: { model.changeVideoFor = $0 })) { item in
                    ChangeVideoSheet(item: item)
                        .presentationDetents([.medium, .large])
                        .environment(\.palette, p)
                        .environment(model)
                }
                .overlay(alignment: .top) { NoticeView() }
                // Links de playlists compartidas: a Biblioteca, y se abre ahí.
                .onOpenURL { url in
                    tab = 2
                    Task { await model.openLink(url) }
                }
                // Playlist de un link: seguirla o guardar una copia.
                .confirmationDialog(tr("shared_choice_title"), isPresented: Binding(
                    get: { model.pendingShare != nil },
                    set: { if !$0 { model.pendingShare = nil } }
                ), titleVisibility: .visible) {
                    Button(tr("shared_follow")) { chooseShare(follow: true) }
                    Button(tr("shared_copy")) { chooseShare(follow: false) }
                    Button(tr("cancel"), role: .cancel) { model.pendingShare = nil }
                } message: {
                    Text(tr("shared_choice_message"))
                }
                // Lo nuevo de las playlists que se siguen.
                .task { await model.refreshFollowed() }
                .task {
                    // Capturas del CI: poner a sonar el primer resultado
                    // (SURCO_PLAY: con el reproductor chico sobre otra pantalla).
                    if let q = model.env["SURCO_PLAY"] ?? (model.env["SURCO_SCREEN"] == "player" ? model.env["SURCO_QUERY"] : nil),
                       let first = try? await model.core?.searchVideos(query: q, limit: 5).first {
                        player.play(video: first)
                        // SURCO_SEEK=<segundo>: a los 20 s salta ahí (prueba
                        // de saltos con el audio de prueba).
                        if let to = model.env["SURCO_SEEK"].flatMap(Double.init) {
                            try? await Task.sleep(for: .seconds(20))
                            player.seek(to: to)
                        }
                    }
                }
                .onAppear {
                    switch model.env["SURCO_SCREEN"] {
                    case "search": tab = 1
                    case "library", "playlist": tab = 2
                    case "player": showPlayer = true
                    default: break
                    }
                }
            }
        }
        .tint(p.accent)
        .preferredColorScheme(p.dark ? .dark : .light)
        .environment(\.palette, p)
        .toolbarBackground(p.glassy ? AnyShapeStyle(.ultraThinMaterial) : AnyShapeStyle(p.panel), for: .tabBar)
    }

    /// Eligió qué hacer con el link compartido: se suma y se abre en
    /// Biblioteca.
    private func chooseShare(follow: Bool) {
        guard let link = model.pendingShare else { return }
        model.pendingShare = nil
        tab = 2
        Task { await model.openShared(link, follow: follow) }
    }
}

/// Aviso corto que se va solo.
struct NoticeView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p

    var body: some View {
        if let text = model.notice {
            HStack(spacing: 8) {
                if let icon = errorIcon(text) { Image(systemName: icon) }
                Text(text)
            }
                .font(.subheadline)
                .foregroundStyle(p.text)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .surface(p.raised, in: Capsule())
                .padding(.top, 8)
                .padding(.horizontal, 20)
                .transition(.move(edge: .top).combined(with: .opacity))
                .task(id: text) {
                    try? await Task.sleep(for: .seconds(4))
                    if model.notice == text { withAnimation { model.notice = nil } }
                }
                .onTapGesture { model.notice = nil }
        }
    }
}

/// La canción que suena, sobre las pestañas. Tocarla abre el reproductor.
struct MiniPlayer: View {
    @Environment(\.palette) private var p
    let player: Player
    @Binding var open: Bool

    var body: some View {
        if let item = player.current {
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    Cover(video: item.video, size: 42, corner: p.radius == 0 ? 0 : 6)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(item.title).lineLimit(1).fontWeight(.medium).foregroundStyle(p.text)
                        Text(item.artist).font(.caption).lineLimit(1).foregroundStyle(p.secondary)
                    }
                    Spacer(minLength: 0)
                    if player.loading {
                        ProgressView().tint(p.secondary)
                    }
                    Button { player.toggle() } label: {
                        Image(systemName: player.playing ? "pause.fill" : "play.fill")
                            .font(.title3)
                            .frame(width: 40, height: 40)
                    }
                    Button { player.next() } label: {
                        Image(systemName: "forward.fill").frame(width: 36, height: 40)
                    }
                }
                .foregroundStyle(p.text)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                GeometryReader { geo in
                    let f = player.duration > 0 ? min(player.position / player.duration, 1) : 0
                    Capsule()
                        .fill(p.plain ? AnyShapeStyle(p.accent)
                              : AnyShapeStyle(LinearGradient(colors: [p.accent, p.accent2],
                                                             startPoint: .leading, endPoint: .trailing)))
                        .frame(width: geo.size.width * f, height: 2)
                }
                .frame(height: 2)
                .padding(.horizontal, 12)
            }
            .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 14, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 14, style: .continuous)
                    .stroke(p.border, lineWidth: p.id == "brutal" ? 2 : 0.5)
            }
            .padding(.horizontal, 8)
            .padding(.bottom, 4)
            .contentShape(Rectangle())
            .onTapGesture { open = true }
        }
    }
}
