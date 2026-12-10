import SwiftUI

/// Elegir el video de una canción (si el que eligió Surco no es el
/// correcto, o si no encontró ninguno): los candidatos, y un campo para
/// buscar con otras palabras o pegar un link de YouTube.
struct ChangeVideoSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @Environment(\.dismiss) private var dismiss
    let item: QueueItem
    @State private var options: Resolved?
    @State private var failed = false
    @State private var query = ""
    @State private var found: [Video]?
    @State private var searching = false
    @State private var searchError: String?

    var body: some View {
        NavigationStack {
            ZStack {
                p.panel.ignoresSafeArea()
                let chosen = item.video ?? options?.youtubeId
                List {
                    HStack(spacing: 8) {
                        TextField(tr("pick_placeholder"), text: $query)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .submitLabel(.search)
                            .onSubmit(search)
                        Button(action: search) {
                            Image(systemName: "magnifyingglass")
                        }
                        .disabled(searching || query.trimmingCharacters(in: .whitespaces).isEmpty)
                        .accessibilityLabel(tr("search_action"))
                    }
                    .padding(10)
                    .background(p.background.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
                    .listRowBackground(Color.clear)
                    if let status {
                        HStack(spacing: 10) {
                            if searching || (options == nil && !failed && found == nil) {
                                ProgressView()
                            }
                            Text(status)
                                .font(.footnote)
                                .foregroundStyle(p.secondary)
                        }
                        .listRowBackground(Color.clear)
                    }
                    ForEach(shown, id: \.id) { video in
                        Button {
                            if let song = item.song, video.id != chosen {
                                model.useVideo(song, video: video)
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
            query = model.manualQuery(song)
            do {
                options = try await model.videoOptions(song)
            } catch {
                failed = true
            }
        }
    }

    /// Lo buscado a mano reemplaza a los candidatos de Surco.
    private var shown: [Video] {
        found ?? options?.candidates ?? []
    }

    private var status: String? {
        if searching { return tr("pick_searching") }
        if let searchError { return searchError }
        if let found { return found.isEmpty ? tr("pick_nothing") : nil }
        if options == nil && !failed { return tr("change_video_loading") }
        if shown.isEmpty { return tr("pick_not_found") }
        return tr("change_video_hint")
    }

    private func search() {
        let q = query.trimmingCharacters(in: .whitespaces)
        guard let song = item.song, !q.isEmpty, !searching else { return }
        searching = true
        searchError = nil
        Task {
            do {
                found = try await model.findVideos(song, query: q)
            } catch {
                found = nil
                searchError = message(error)
            }
            searching = false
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
