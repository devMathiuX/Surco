import SwiftUI

/// Reproductor grande: portada, progreso, controles y la cola.
struct PlayerView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    let player: Player
    @State private var scrub: Double?
    @State private var showQueue = false
    @State private var changingVideo: QueueItem?

    var body: some View {
        ZStack {
            Backdrop().ignoresSafeArea()
            if let item = player.current, !p.plain {
                // Portada borrosa de fondo, sin agrandar la pantalla.
                Color.clear
                    .overlay {
                        Cover(video: item.video, size: 600, corner: 0)
                            .blur(radius: 60)
                            .opacity(p.dark ? 0.35 : 0.25)
                    }
                    .clipped()
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
            }
            if let item = player.current {
                VStack(spacing: 18) {
                    if !player.from.isEmpty {
                        Text(trf("playing_from", player.from))
                            .font(.caption.weight(.medium))
                            .foregroundStyle(p.secondary)
                            .lineLimit(1)
                            .padding(.top, 28)
                    }
                    Spacer(minLength: 8)
                    if p.plain {
                        Vinyl(spinning: player.playing).frame(width: 290, height: 290)
                    } else {
                        Cover(video: item.video, size: 310, corner: p.corner)
                            .shadow(color: p.glow ? p.accent.opacity(0.4) : .black.opacity(0.3), radius: 30)
                    }
                    Spacer(minLength: 8)
                    titleRow(item)
                    progress
                    controls
                    if let error = player.error {
                        ErrorNote(text: error)
                    }
                    SleepLabel(player: player)
                    HStack {
                        SleepMenu(player: player)
                        Spacer()
                        Button { showQueue = true } label: {
                            Label(tr("queue"), systemImage: "list.bullet")
                                .font(.subheadline.weight(.medium))
                                .foregroundStyle(p.secondary)
                        }
                        Spacer()
                        if item.song != nil {
                            Button { changingVideo = item } label: {
                                Image(systemName: "arrow.left.arrow.right")
                                    .font(.title3)
                                    .foregroundStyle(p.secondary)
                                    .frame(width: 44, height: 44)
                            }
                            .accessibilityLabel(tr("change_video"))
                        } else {
                            Color.clear.frame(width: 44, height: 44)
                        }
                    }
                    .padding(.bottom, 12)
                }
                .padding(.horizontal, 28)
            } else {
                ContentUnavailableView(tr("queue_empty"), systemImage: "music.note")
            }
        }
        .sheet(isPresented: $showQueue) {
            QueueView(player: player)
                .presentationDetents([.medium, .large])
                .environment(\.palette, p)
                .environment(model)
        }
        .sheet(item: $changingVideo) { item in
            ChangeVideoSheet(item: item)
                .presentationDetents([.medium, .large])
                .environment(\.palette, p)
                .environment(model)
        }
        .onAppear { if model.env["SURCO_SCREEN"] == "queue" { showQueue = true } }
    }

    private func titleRow(_ item: QueueItem) -> some View {
        let favorite = model.isFavorite(item.historySong)
        return HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(item.title).font(.title3.bold()).lineLimit(1).foregroundStyle(p.text)
                Text(item.artist).lineLimit(1).foregroundStyle(p.secondary)
            }
            Spacer()
            Button { model.toggleFavorite(item.historySong) } label: {
                Image(systemName: favorite ? "heart.fill" : "heart")
                    .font(.title2)
                    .foregroundStyle(favorite ? p.accent : p.secondary)
            }
            // Mismo menú que en las listas: agregar a, cola, radio, cambiar el
            // video y (si suena desde una playlist propia) sacarla de ahí.
            Menu {
                SongMenu(item: item, onRemove: removeAction(item), onChangeVideo: { changingVideo = $0 })
            } label: {
                Image(systemName: "ellipsis")
                    .font(.title2)
                    .foregroundStyle(p.secondary)
                    .frame(width: 36, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(tr("more"))
        }
    }

    /// "Sacar de la playlist", si la que suena sale de una playlist que se puede editar.
    private func removeAction(_ item: QueueItem) -> (() -> Void)? {
        guard let id = item.playlistId, let song = item.song,
              model.ownPlaylists.contains(where: { $0.id == id }) else { return nil }
        return { model.removeSong(song, from: id) }
    }

    private var progress: some View {
        VStack(spacing: 2) {
            Slider(
                value: Binding(get: { scrub ?? player.position }, set: { scrub = $0 }),
                in: 0...max(player.duration, 1)
            ) { editing in
                if !editing, let value = scrub {
                    player.seek(to: value)
                    scrub = nil
                }
            }
            .tint(p.accent)
            HStack {
                Text(formatTime(scrub ?? player.position))
                Spacer()
                Text(formatTime(player.duration))
            }
            .font(.caption.monospacedDigit())
            .foregroundStyle(p.secondary)
        }
    }

    private var controls: some View {
        HStack {
            Button { player.toggleShuffle() } label: {
                Image(systemName: "shuffle").font(.title3)
                    .foregroundStyle(player.shuffle ? p.accent : p.secondary)
            }
            Spacer()
            Button { player.previous() } label: {
                Image(systemName: "backward.fill").font(.title).foregroundStyle(p.text)
            }
            Spacer()
            Button { player.toggle() } label: {
                ZStack {
                    Circle()
                        .fill(p.plain ? AnyShapeStyle(p.accent)
                              : AnyShapeStyle(LinearGradient(colors: [p.accent, p.accent2],
                                                             startPoint: .topLeading, endPoint: .bottomTrailing)))
                        .frame(width: 74, height: 74)
                        .shadow(color: p.glow ? p.accent.opacity(0.5) : .clear, radius: 16)
                    if player.loading {
                        ProgressView().tint(p.onAccent)
                    } else {
                        Image(systemName: player.playing ? "pause.fill" : "play.fill")
                            .font(.title)
                            .foregroundStyle(p.onAccent)
                    }
                }
            }
            Spacer()
            Button { player.next() } label: {
                Image(systemName: "forward.fill").font(.title).foregroundStyle(p.text)
            }
            Spacer()
            Button { player.toggleRepeat() } label: {
                Image(systemName: player.repeatMode == .one ? "repeat.1" : "repeat").font(.title3)
                    .foregroundStyle(player.repeatMode == .off ? p.secondary : p.accent)
            }
        }
    }
}

/// La cola: lo que sonó, lo que suena y lo que viene. Se puede reordenar y quitar.
struct QueueView: View {
    @Environment(\.palette) private var p
    let player: Player

    var body: some View {
        NavigationStack {
            List {
                ForEach(Array(player.queue.enumerated()), id: \.element.id) { i, item in
                    HStack(spacing: 12) {
                        Cover(video: item.video, size: 42)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(item.title).lineLimit(1)
                                .foregroundStyle(i == player.index ? p.accent : p.text)
                            Text(item.artist).font(.caption).lineLimit(1).foregroundStyle(p.secondary)
                        }
                        Spacer()
                        if i == player.index {
                            Image(systemName: "waveform").foregroundStyle(p.accent)
                        }
                    }
                    .opacity((player.index ?? 0) > i ? 0.5 : 1)
                    .contentShape(Rectangle())
                    .onTapGesture { player.jump(to: item) }
                    .listRowBackground(Color.clear)
                    .deleteDisabled(i == player.index)
                }
                .onMove { player.move(from: $0, to: $1) }
                .onDelete { offsets in
                    for i in offsets { if let item = player.queue[safe: i] { player.remove(item) } }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(p.panel)
            .navigationTitle(tr("queue"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { EditButton() }
        }
    }
}

/// Disco que gira (reproductor de Minimal y entrada de la app).
struct Vinyl: View {
    @Environment(\.palette) private var p
    var spinning: Bool
    @State private var angle = 0.0

    var body: some View {
        TimelineView(.animation(paused: !spinning)) { context in
            Canvas { ctx, size in
                let r = min(size.width, size.height) / 2
                let c = CGPoint(x: size.width / 2, y: size.height / 2)
                func circle(_ radius: CGFloat) -> Path {
                    Path(ellipseIn: CGRect(x: c.x - radius, y: c.y - radius, width: radius * 2, height: radius * 2))
                }
                ctx.fill(circle(r), with: .color(Color(hex: 0x0B0B0B)))
                for k in stride(from: 0.42, to: 0.97, by: 0.06) {
                    ctx.stroke(circle(r * k), with: .color(.white.opacity(0.06)), lineWidth: 1)
                }
                ctx.fill(circle(r * 0.34), with: .color(p.accent))
                // Marca en la etiqueta para que se note el giro.
                let t = spinning ? context.date.timeIntervalSinceReferenceDate : 0
                let a = t.truncatingRemainder(dividingBy: 1.8) / 1.8 * 2 * .pi
                let mark = CGPoint(x: c.x + cos(a) * r * 0.22, y: c.y + sin(a) * r * 0.22)
                ctx.fill(Path(ellipseIn: CGRect(x: mark.x - r * 0.035, y: mark.y - r * 0.035,
                                                width: r * 0.07, height: r * 0.07)),
                         with: .color(p.onAccent.opacity(0.7)))
                ctx.fill(circle(r * 0.035), with: .color(Color(hex: 0x0B0B0B)))
            }
        }
    }
}
