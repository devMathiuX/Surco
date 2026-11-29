import SwiftUI

/// Reproductor grande: portada, progreso, controles y lo que viene.
struct PlayerView: View {
    let player: Player
    @State private var scrub: Double?

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                if let item = player.current {
                    Cover(video: item.video, size: 300, corner: 18)
                        .shadow(color: Palette.accent.opacity(0.35), radius: 30)
                        .padding(.top, 36)

                    VStack(spacing: 4) {
                        Text(item.title)
                            .font(.title3.bold())
                            .lineLimit(1)
                            .foregroundStyle(Palette.text)
                        Text(item.artist)
                            .lineLimit(1)
                            .foregroundStyle(Palette.secondary)
                    }
                    .padding(.horizontal, 24)

                    VStack(spacing: 2) {
                        Slider(
                            value: Binding(
                                get: { scrub ?? player.position },
                                set: { scrub = $0 }
                            ),
                            in: 0...max(player.duration, 1)
                        ) { editing in
                            if !editing, let value = scrub {
                                player.seek(to: value)
                                scrub = nil
                            }
                        }
                        .tint(Palette.accent)
                        HStack {
                            Text(formatTime(scrub ?? player.position))
                            Spacer()
                            Text(formatTime(player.duration))
                        }
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(Palette.secondary)
                    }
                    .padding(.horizontal, 24)

                    HStack(spacing: 44) {
                        Button { player.previous() } label: {
                            Image(systemName: "backward.fill").font(.title)
                        }
                        Button { player.toggle() } label: {
                            ZStack {
                                Circle()
                                    .fill(LinearGradient(
                                        colors: [Palette.accent, Palette.accent2],
                                        startPoint: .topLeading, endPoint: .bottomTrailing
                                    ))
                                    .frame(width: 74, height: 74)
                                if player.loading {
                                    ProgressView().tint(.white)
                                } else {
                                    Image(systemName: player.playing ? "pause.fill" : "play.fill")
                                        .font(.title)
                                        .foregroundStyle(.white)
                                }
                            }
                        }
                        Button { player.next() } label: {
                            Image(systemName: "forward.fill").font(.title)
                        }
                    }
                    .foregroundStyle(Palette.text)

                    if let error = player.error {
                        Text(error).font(.footnote).foregroundStyle(.red).padding(.horizontal, 24)
                    }

                    upNext
                } else {
                    ContentUnavailableView("Nada sonando", systemImage: "music.note")
                        .padding(.top, 120)
                }
            }
            .padding(.bottom, 24)
        }
        .background(Palette.background)
    }

    @ViewBuilder
    private var upNext: some View {
        let start = (player.index ?? 0) + 1
        let rest = Array(player.queue.dropFirst(start).prefix(30))
        if !rest.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Text("A continuación")
                    .font(.headline)
                    .foregroundStyle(Palette.text)
                ForEach(rest) { item in
                    SongRow(video: item.video, title: item.title, subtitle: item.artist)
                        .onTapGesture { player.jump(to: item) }
                }
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
        }
    }
}
