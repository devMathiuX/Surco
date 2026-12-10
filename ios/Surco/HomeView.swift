import SwiftUI

/// Número sorteado al abrir la app: la frase del saludo queda fija mientras
/// está abierta.
private let greetingPick = Int.random(in: 0..<1000)

/// Inicio: saludo, buscador, lo reciente, mixes, playlists y lo más escuchado.
struct HomeView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    let openSearch: () -> Void
    @State private var settings = false

    var body: some View {
        NavigationStack {
            ZStack {
                Backdrop().ignoresSafeArea()
                AccentHalo(strength: 0.10)
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        header
                        searchPill
                        content
                    }
                    .padding(.bottom, 16)
                }
                .miniPlayerRoom()
            }
            .navigationDestination(for: String.self) { PlaylistView(id: $0) }
            .sheet(isPresented: $settings) {
                SettingsView().environment(\.palette, p).environment(model)
            }
        }
        .onAppear { if model.env["SURCO_SCREEN"] == "settings" { settings = true } }
    }

    private var header: some View {
        HStack {
            // Hasta dos renglones y, si igual no entra, letra más chica.
            Text(greeting())
                .font(.largeTitle.bold())
                .foregroundStyle(p.text)
                .lineLimit(2)
                .minimumScaleFactor(0.7)
            Spacer()
            Button { settings = true } label: {
                Image(systemName: "gearshape.fill")
                    .font(.title3)
                    .foregroundStyle(p.secondary)
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, 12)
        .padding(.bottom, 8)
    }

    private var searchPill: some View {
        Button(action: openSearch) {
            HStack(spacing: 12) {
                Image(systemName: "magnifyingglass")
                Text(tr("home_search_hint"))
                Spacer()
            }
            .font(.body)
            .foregroundStyle(p.secondary)
            .padding(.horizontal, 18)
            .padding(.vertical, 15)
            .surface(p.card, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 28, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 28, style: .continuous)
                    .stroke(p.border, lineWidth: p.id == "brutal" ? 2 : 0.5)
            }
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 20)
        .padding(.vertical, 6)
    }

    @ViewBuilder
    private var content: some View {
        if let home = model.home {
            let empty = home.recentPlaylists.isEmpty && home.recentSongs.isEmpty && model.playlists.isEmpty
            if empty {
                Text(tr("home_empty"))
                    .foregroundStyle(p.secondary)
                    .padding(20)
            }
            if !home.recentSongs.isEmpty {
                SectionTitle(tr("home_recent_songs"))
                played(Array(home.recentSongs.prefix(4)), boxed: true)
            }
            let seeds = uniqueSeeds(home.recentSongs)
            if !seeds.isEmpty {
                SectionTitle(tr("home_recs"))
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 12) {
                        ForEach(seeds, id: \.youtubeId) { MixTile(seed: $0) }
                    }
                    .padding(.horizontal, 20)
                }
            }
            let tiles = home.recentPlaylists.isEmpty ? Array(model.playlists.prefix(8)) : home.recentPlaylists
            if !tiles.isEmpty {
                SectionTitle(tr("home_recent_playlists"))
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(alignment: .top, spacing: 12) {
                        ForEach(tiles, id: \.id) { playlist in
                            NavigationLink(value: playlist.id) {
                                VStack(alignment: .leading, spacing: 4) {
                                    PlaylistCover(playlist: playlist, size: 140)
                                    Text(playlist.name).fontWeight(.semibold).lineLimit(1).foregroundStyle(p.text)
                                    Text(songsCount(Int(playlist.trackCount)))
                                        .font(.caption).foregroundStyle(p.secondary)
                                }
                                .frame(width: 140, alignment: .leading)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.horizontal, 20)
                }
            }
            if !home.topSongs.isEmpty {
                SectionTitle(tr("home_top")) {
                    Button {
                        model.player?.play(items(home.topSongs), from: tr("nav_home"))
                    } label: {
                        Label(tr("play_all"), systemImage: "play.fill").foregroundStyle(p.accent)
                    }
                }
                played(Array(home.topSongs.prefix(5)), boxed: false)
            }
        } else {
            ProgressView().frame(maxWidth: .infinity).padding(40)
        }
    }

    private func items(_ songs: [PlayedSong]) -> [QueueItem] {
        songs.map { QueueItem(song: $0.song, video: $0.youtubeId, playlistId: nil) }
    }

    private func played(_ songs: [PlayedSong], boxed: Bool) -> some View {
        let list = items(songs)
        return VStack(spacing: boxed ? 8 : 4) {
            ForEach(Array(list.enumerated()), id: \.offset) { i, item in
                let current = model.player?.current?.video == item.video && item.video != nil
                SongRow(
                    video: item.video, title: item.title, subtitle: item.artist,
                    current: current, playing: current && (model.player?.playing ?? false), boxed: boxed,
                    action: { model.player?.play(list, at: i, from: tr("nav_home")) }
                ) {
                    SongMenu(item: item)
                }
            }
        }
        .padding(.horizontal, 20)
    }

    private func uniqueSeeds(_ songs: [PlayedSong]) -> [PlayedSong] {
        var seen = Set<String>()
        return songs.filter { s in
            guard let v = s.youtubeId, !seen.contains(v) else { return false }
            seen.insert(v)
            return true
        }.prefix(6).map { $0 }
    }

    /// Frase al azar de la franja: mañana 6-12, tarde 12-19, noche 19-24,
    /// madrugada 0-6. `SURCO_GREETING=<hora>:<n>` la fija (capturas).
    private func greeting() -> String {
        var hour = Calendar.current.component(.hour, from: Date())
        var pick = greetingPick
        if let v = model.env["SURCO_GREETING"]?.split(separator: ":"), v.count == 2,
           let h = Int(v[0]), let n = Int(v[1]) {
            hour = h
            pick = n
        }
        let key: String
        switch hour {
        case 6...11: key = "greetings_morning"
        case 12...18: key = "greetings_afternoon"
        case 19...23: key = "greetings_night"
        default: key = "greetings_late"
        }
        let list = trList(key)
        return list.isEmpty ? "" : list[pick % list.count]
    }
}

/// Una radio de canciones parecidas a una que sonó hace poco.
struct MixTile: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    let seed: PlayedSong

    var body: some View {
        Button {
            guard let video = seed.youtubeId else { return }
            model.player?.startRadio(video: video, title: seed.song.title, artist: seed.song.artists.first)
        } label: {
            ZStack(alignment: .bottomLeading) {
                Cover(video: seed.youtubeId, size: 140, corner: 0)
                if !p.plain {
                    LinearGradient(colors: [.clear, .black.opacity(0.75)], startPoint: .top, endPoint: .bottom)
                }
                Image(systemName: "play.fill")
                    .foregroundStyle(.white)
                    .frame(width: 40, height: 40)
                    .background(.black.opacity(0.45), in: Circle())
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                Text(trf("mix_of", seed.song.title))
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(2)
                    .foregroundStyle(p.plain ? p.text : .white)
                    .padding(10)
            }
            .frame(width: 140, height: 140)
            .clipShape(RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 14, style: .continuous))
        }
        .buttonStyle(.plain)
    }
}
