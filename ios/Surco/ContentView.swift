import SwiftUI

/// Pestañas de la app con el reproductor chico abajo.
struct ContentView: View {
    @Environment(AppModel.self) private var model
    @State private var tab = 0
    @State private var showPlayer = false

    var body: some View {
        if let error = model.startupError {
            Text(error).foregroundStyle(.red).padding()
        } else if let player = model.player {
            TabView(selection: $tab) {
                SearchView()
                    .safeAreaInset(edge: .bottom) { MiniPlayer(player: player, open: $showPlayer) }
                    .tabItem { Label("Buscar", systemImage: "magnifyingglass") }
                    .tag(0)
                LibraryView()
                    .safeAreaInset(edge: .bottom) { MiniPlayer(player: player, open: $showPlayer) }
                    .tabItem { Label("Biblioteca", systemImage: "square.stack") }
                    .tag(1)
            }
            .tint(Palette.accent)
            .sheet(isPresented: $showPlayer) {
                PlayerView(player: player)
                    .presentationDragIndicator(.visible)
            }
            .onAppear {
                if model.env["SURCO_SCREEN"] == "library" { tab = 1 }
                if model.env["SURCO_SCREEN"] == "player" { showPlayer = true }
            }
        }
    }
}

/// La canción que suena, sobre las pestañas. Tocarla abre el reproductor.
struct MiniPlayer: View {
    let player: Player
    @Binding var open: Bool

    var body: some View {
        if let item = player.current {
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    Cover(video: item.video, size: 42, corner: 6)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(item.title).lineLimit(1).foregroundStyle(Palette.text)
                        Text(item.artist).font(.caption).lineLimit(1).foregroundStyle(Palette.secondary)
                    }
                    Spacer(minLength: 0)
                    if player.loading {
                        ProgressView().tint(Palette.secondary)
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
                .foregroundStyle(Palette.text)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                ProgressView(value: player.duration > 0 ? min(player.position / player.duration, 1) : 0)
                    .tint(Palette.accent)
                    .scaleEffect(x: 1, y: 0.6)
            }
            .background(Palette.raised, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .padding(.horizontal, 8)
            .padding(.bottom, 4)
            .contentShape(Rectangle())
            .onTapGesture { open = true }
        }
    }
}
