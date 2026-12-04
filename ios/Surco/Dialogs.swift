import SwiftUI

/// Elegir otro video para una canción (si el que eligió Surco no es el
/// correcto). Busca más opciones si tenía pocas.
struct ChangeVideoSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @Environment(\.dismiss) private var dismiss
    let item: QueueItem
    @State private var options: Resolved?
    @State private var failed = false

    var body: some View {
        NavigationStack {
            ZStack {
                p.panel.ignoresSafeArea()
                if let options, !options.candidates.isEmpty {
                    let chosen = item.video ?? options.youtubeId
                    List {
                        Text(tr("change_video_hint"))
                            .font(.footnote)
                            .foregroundStyle(p.secondary)
                            .listRowBackground(Color.clear)
                        ForEach(options.candidates, id: \.id) { video in
                            Button {
                                if let song = item.song, video.id != chosen {
                                    model.chooseVideo(song, video: video.id)
                                }
                                dismiss()
                            } label: {
                                row(video, chosen: video.id == chosen)
                            }
                            .buttonStyle(.plain)
                            .listRowBackground(Color.clear)
                        }
                    }
                    .listStyle(.plain)
                    .scrollContentBackground(.hidden)
                } else if failed || options != nil {
                    ContentUnavailableView(tr("change_video_failed"), systemImage: "exclamationmark.triangle")
                } else {
                    VStack(spacing: 12) {
                        ProgressView()
                        Text(tr("change_video_loading")).foregroundStyle(p.secondary)
                    }
                }
            }
            .navigationTitle(tr("change_video"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(tr("cancel")) { dismiss() }
                }
            }
        }
        .task {
            guard let song = item.song else {
                failed = true
                return
            }
            do {
                options = try await model.videoOptions(song)
            } catch {
                failed = true
            }
        }
    }

    private func row(_ video: Video, chosen: Bool) -> some View {
        HStack(spacing: 12) {
            Cover(video: video.id, size: 48)
            VStack(alignment: .leading, spacing: 2) {
                Text(video.title).lineLimit(2).foregroundStyle(chosen ? p.accent : p.text)
                HStack(spacing: 6) {
                    Text(video.channel ?? tr("unknown_channel"))
                    if let secs = video.durationSecs {
                        Text("·")
                        Text(formatTime(Double(secs)))
                    }
                }
                .font(.caption)
                .lineLimit(1)
                .foregroundStyle(p.secondary)
            }
            Spacer(minLength: 0)
            if chosen {
                Image(systemName: "checkmark").foregroundStyle(p.accent)
            }
        }
        .contentShape(Rectangle())
    }
}

/// Botón del temporizador para dormir: un menú con los minutos.
struct SleepMenu: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    let player: Player

    static let minutes = [15, 30, 45, 60, 90]

    var body: some View {
        let on = player.sleepAt != nil || player.sleepEnd
        Menu {
            ForEach(Self.minutes, id: \.self) { m in
                Button(trf("sleep_minutes", m)) {
                    player.setSleep(minutes: m)
                    model.notice = trf("sleep_set", m)
                }
            }
            Button(tr("sleep_end_of_song")) {
                player.setSleepAtEnd()
                model.notice = tr("sleep_set_end")
            }
            if on {
                Button(tr("sleep_off"), role: .destructive) { player.cancelSleep() }
            }
        } label: {
            Image(systemName: on ? "moon.zzz.fill" : "moon.zzz")
                .font(.title3)
                .foregroundStyle(on ? p.accent : p.secondary)
                .frame(width: 44, height: 44)
        }
        .accessibilityLabel(tr("sleep_timer"))
    }
}

/// "Se pausa en 12 min", mientras haya un temporizador.
struct SleepLabel: View {
    @Environment(\.palette) private var p
    let player: Player

    var body: some View {
        if let at = player.sleepAt {
            TimelineView(.periodic(from: .now, by: 10)) { context in
                let left = max(0, at.timeIntervalSince(context.date))
                text(trf("sleep_left", Int((left / 60).rounded(.up))))
            }
        } else if player.sleepEnd {
            text(tr("sleep_left_end"))
        }
    }

    private func text(_ s: String) -> some View {
        Text(s).font(.caption.weight(.medium)).foregroundStyle(p.accent)
    }
}
