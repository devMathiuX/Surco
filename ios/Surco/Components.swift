import SwiftUI
import UIKit

/// Portada cuadrada de un video (la miniatura de YouTube recortada).
struct Cover: View {
    @Environment(\.palette) private var p
    let video: String?
    var size: CGFloat = 48
    var corner: CGFloat?

    var body: some View {
        let radius = corner ?? (p.radius == 0 ? 0 : 8)
        ZStack {
            p.raised
            if p.plain || video == nil {
                Image(systemName: "music.note").foregroundStyle(p.secondary)
            } else {
                AsyncImage(url: thumbnail(video)) { image in
                    // hqdefault es 4:3 con franjas negras: se agranda para taparlas.
                    image.resizable().scaledToFill().scaleEffect(1.34)
                } placeholder: {
                    Image(systemName: "music.note").foregroundStyle(p.secondary)
                }
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
    }
}

/// Portada de una playlist: 4 miniaturas, una, o el corazón de favoritas.
struct PlaylistCover: View {
    @Environment(\.palette) private var p
    let playlist: PlaylistSummary
    var size: CGFloat = 52

    var body: some View {
        let radius = p.radius == 0 ? 0 : min(size / 6, 14)
        Group {
            if playlist.id == "favoritos" {
                ZStack {
                    if p.plain {
                        p.raised
                    } else {
                        LinearGradient(colors: [Color(hex: 0xFFB3C7), Color(hex: 0xF7D6E0), Color(hex: 0xFF9AB0)],
                                       startPoint: .topLeading, endPoint: .bottomTrailing)
                    }
                    Image(systemName: "heart.fill")
                        .font(.system(size: size / 2.6))
                        .foregroundStyle(p.plain ? p.accent : Color(hex: 0xE5304F))
                }
            } else if playlist.covers.count >= 4, !p.plain {
                let half = size / 2
                VStack(spacing: 0) {
                    HStack(spacing: 0) {
                        Cover(video: playlist.covers[0], size: half, corner: 0)
                        Cover(video: playlist.covers[1], size: half, corner: 0)
                    }
                    HStack(spacing: 0) {
                        Cover(video: playlist.covers[2], size: half, corner: 0)
                        Cover(video: playlist.covers[3], size: half, corner: 0)
                    }
                }
            } else {
                Cover(video: playlist.covers.first, size: size, corner: 0)
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
    }
}

/// Una fila de canción o video, con su menú (⋯).
struct SongRow<MenuContent: View>: View {
    @Environment(\.palette) private var p
    let video: String?
    let title: String
    let subtitle: String
    var current = false
    var playing = false
    var boxed = false
    let action: () -> Void
    @ViewBuilder var menu: () -> MenuContent

    var body: some View {
        HStack(spacing: 12) {
            Button(action: action) {
                HStack(spacing: 12) {
                    ZStack {
                        Cover(video: video)
                        if current {
                            Color.black.opacity(0.45)
                                .clipShape(RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 8))
                            Image(systemName: playing ? "waveform" : "pause.fill")
                                .foregroundStyle(.white)
                                .symbolEffect(.variableColor.iterative, isActive: playing)
                        }
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title)
                            .lineLimit(1)
                            .fontWeight(.medium)
                            .foregroundStyle(current ? p.accent : p.text)
                        Text(subtitle)
                            .font(.footnote)
                            .lineLimit(1)
                            .foregroundStyle(p.secondary)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Menu {
                menu()
            } label: {
                Image(systemName: "ellipsis")
                    .foregroundStyle(p.secondary)
                    .frame(width: 32, height: 40)
                    .contentShape(Rectangle())
            }
        }
        .padding(.horizontal, boxed ? 12 : 0)
        .padding(.vertical, boxed ? 8 : 2)
        .background {
            if boxed {
                Color.clear.surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
            }
        }
    }
}

/// Opciones de una canción: favoritas, agregar a, cola, radio.
struct SongMenu: View {
    @Environment(AppModel.self) private var model
    let item: QueueItem
    var onRemove: (() -> Void)?
    /// Dónde abrir "Cambiar el video" (el reproductor grande es una hoja y
    /// abre la suya; si no, la de la pantalla principal).
    var onChangeVideo: ((QueueItem) -> Void)?

    var body: some View {
        let song = item.historySong
        let favorite = model.isFavorite(song)
        let has = model.playlistsWith(song)
        Button {
            model.toggleFavorite(song)
        } label: {
            Label(tr(favorite ? "remove_favorite" : "add_favorite"), systemImage: favorite ? "heart.slash" : "heart")
        }
        Menu {
            ForEach(model.ownPlaylists, id: \.id) { playlist in
                if has.contains(playlist.id) {
                    // Ya la tiene: se muestra, pero no se puede elegir.
                    Button {} label: {
                        Text(playlist.name)
                        Text(tr("already_there"))
                    }
                    .disabled(true)
                } else {
                    Button(playlist.name) { model.add(song, to: playlist) }
                }
            }
        } label: {
            Label(tr("add_to"), systemImage: "text.badge.plus")
        }
        Button {
            model.player?.enqueue(fresh(item), next: true)
        } label: {
            Label(tr("play_next"), systemImage: "text.line.first.and.arrowtriangle.forward")
        }
        Button {
            model.player?.enqueue(fresh(item), next: false)
        } label: {
            Label(tr("add_queue"), systemImage: "text.append")
        }
        if let video = item.video {
            Button {
                model.player?.startRadio(video: video, title: item.title, artist: item.artist)
            } label: {
                Label(tr("start_radio"), systemImage: "dot.radiowaves.left.and.right")
            }
            ShareLink(item: URL(string: "https://youtu.be/\(video)") ?? URL(fileURLWithPath: "/")) {
                Label(tr("share"), systemImage: "square.and.arrow.up")
            }
        }
        if item.song != nil {
            Button {
                if let onChangeVideo { onChangeVideo(item) } else { model.changeVideoFor = item }
            } label: {
                Label(tr("change_video"), systemImage: "arrow.left.arrow.right")
            }
        }
        if let onRemove {
            Button(role: .destructive, action: onRemove) {
                Label(tr("remove_from_playlist"), systemImage: "minus.circle")
            }
        }
    }

    /// Copia con ID nuevo (la misma canción puede estar dos veces en la cola).
    private func fresh(_ item: QueueItem) -> QueueItem {
        var copy = item.song.map { QueueItem(song: $0, video: item.video, playlistId: item.playlistId) }
            ?? QueueItem(video: Video(id: item.video ?? "", title: item.title, channel: item.artist,
                                      durationSecs: nil, views: nil))
        copy.video = item.video
        return copy
    }
}

/// Título de sección.
struct SectionTitle<Trailing: View>: View {
    @Environment(\.palette) private var p
    let text: String
    let trailing: () -> Trailing

    init(_ text: String, @ViewBuilder trailing: @escaping () -> Trailing) {
        self.text = text
        self.trailing = trailing
    }

    var body: some View {
        HStack {
            Text(text).font(.title3.bold()).foregroundStyle(p.text)
            Spacer()
            trailing()
        }
        .padding(.horizontal, 20)
        .padding(.top, 22)
        .padding(.bottom, 8)
    }
}

extension SectionTitle where Trailing == EmptyView {
    init(_ text: String) {
        self.text = text
        trailing = { EmptyView() }
    }
}

/// Botón principal (pastilla con el acento).
struct PillButton: View {
    @Environment(\.palette) private var p
    let title: String
    var icon: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let icon { Image(systemName: icon) }
                Text(title).fontWeight(.semibold)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 13)
            .foregroundStyle(p.onAccent)
            .background {
                let shape = RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 26, style: .continuous)
                if p.plain {
                    shape.fill(p.accent)
                } else {
                    shape.fill(LinearGradient(colors: [p.accent, p.accent2], startPoint: .leading, endPoint: .trailing))
                }
            }
            .shadow(color: p.glow ? p.accent.opacity(0.35) : .clear, radius: 12)
        }
        .buttonStyle(.plain)
    }
}

/// Aura del acento arriba de la pantalla (inicio).
struct AccentHalo: View {
    @Environment(\.palette) private var p
    var strength = 0.12

    var body: some View {
        if !p.plain {
            RadialGradient(colors: [p.accent.opacity(strength), .clear], center: .topTrailing,
                           startRadius: 0, endRadius: 420)
                .ignoresSafeArea()
                .allowsHitTesting(false)
        }
    }
}

func formatTime(_ seconds: Double) -> String {
    guard seconds.isFinite, seconds >= 0 else { return "0:00" }
    let s = Int(seconds)
    if s >= 3600 { return String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) }
    return String(format: "%d:%02d", s / 60, s % 60)
}

extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}

/// Baja el teclado, esté donde esté el cursor.
@MainActor
func hideKeyboard() {
    UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
}

/// Lo que ocupa el reproductor chico sobre las pestañas (con su margen).
let miniPlayerHeight: CGFloat = 72

extension View {
    /// Espacio al final de una lista para que el reproductor chico no tape lo
    /// último. Va en cada pantalla (también en las que se abren adentro de
    /// otra), porque el reproductor flota encima de todas.
    func miniPlayerRoom() -> some View { modifier(MiniPlayerRoom()) }
}

private struct MiniPlayerRoom: ViewModifier {
    @Environment(AppModel.self) private var model

    func body(content: Content) -> some View {
        content.safeAreaPadding(.bottom, model.player?.current == nil ? 0 : miniPlayerHeight)
    }
}

/// El logo de Surco (imagen `Logo`) con las líneas azules pintadas del
/// acento: el azul oscuro pasa a ser el acento y el celeste el acento
/// aclarado (sin degradado en Minimal). El relleno negro queda igual. Es la
/// misma cuenta que Android (`tintLogo`); la PC lo dibuja en vectorial (`icons.rs`).
struct SurcoLogo: View {
    @Environment(\.palette) private var p

    var body: some View {
        Image(uiImage: tintedLogo(accent: p.accent, flat: p.plain))
            .resizable()
            .scaledToFit()
    }
}

private var logoCache: [String: UIImage] = [:]

func tintedLogo(accent: Color, flat: Bool) -> UIImage {
    let key = accent.hexString + (flat ? "f" : "")
    if let cached = logoCache[key] { return cached }
    guard let cg = UIImage(named: "Logo")?.cgImage else { return UIImage() }
    let w = cg.width, h = cg.height
    var px = [UInt8](repeating: 0, count: w * h * 4)
    let space = CGColorSpaceCreateDeviceRGB()
    let info = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let ctx = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                              space: space, bitmapInfo: info) else { return UIImage() }
    ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
    let fill: [Double] = [13, 17, 26]
    let (ar, ag, ab, _) = accent.rgba
    let a = [ar * 255, ag * 255, ab * 255]
    let light = a.map { $0 + (255 - $0) * 0.35 }
    for i in stride(from: 0, to: px.count, by: 4) {
        let alpha = Double(px[i + 3])
        if alpha == 0 { continue }
        // El contexto guarda premultiplicado: se divide para comparar.
        let r = Double(px[i]) * 255 / alpha
        let g = Double(px[i + 1]) * 255 / alpha
        let b = Double(px[i + 2]) * 255 / alpha
        // Cuánto de línea tiene el píxel (las líneas tienen azul >= 221).
        let t = min(max((b - 26) / 195, 0), 1)
        if t < 0.02 { continue }
        let lineR = fill[0] + (r - fill[0]) / t
        let lineG = fill[1] + (g - fill[1]) / t
        // El borde (casi sin rojo) es el acento puro; las líneas del disco y
        // el brazo van del acento (verde 107) al acento aclarado (verde 178).
        let u = flat || lineR < 20 ? 0 : min(max((lineG - 107) / 71, 0), 1)
        for k in 0..<3 {
            let shade = a[k] + (light[k] - a[k]) * u
            let v = min(max(fill[k] + t * (shade - fill[k]), 0), 255)
            px[i + k] = UInt8((v * alpha / 255).rounded())
        }
    }
    guard let out = ctx.makeImage() else { return UIImage() }
    let image = UIImage(cgImage: out)
    logoCache[key] = image
    return image
}
