import SwiftUI

/// Colores del tema oscuro de Surco (los mismos de la PC y Android).
/// Los demás temas llegan en la fase 3.
enum Palette {
    static let background = Color(hex: 0x0D1016)
    static let panel = Color(hex: 0x131722)
    static let raised = Color(hex: 0x1A2030)
    static let text = Color(hex: 0xE8EBF1)
    static let secondary = Color(hex: 0x8B94A5)
    static let accent = Color(hex: 0x4C7EF3)
    static let accent2 = Color(hex: 0x5EEAD4)
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }
}

/// Portada cuadrada de un video (la miniatura de YouTube recortada).
struct Cover: View {
    let video: String?
    var size: CGFloat = 48
    var corner: CGFloat = 8

    var body: some View {
        AsyncImage(url: thumbnail(video)) { image in
            image.resizable().scaledToFill()
                // hqdefault es 4:3 con franjas negras: se agranda para taparlas.
                .scaleEffect(1.34)
        } placeholder: {
            ZStack {
                Palette.raised
                Image(systemName: "music.note").foregroundStyle(Palette.secondary)
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}

/// Una fila de canción o video.
struct SongRow: View {
    let video: String?
    let title: String
    let subtitle: String
    var active = false

    var body: some View {
        HStack(spacing: 12) {
            Cover(video: video)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .lineLimit(1)
                    .foregroundStyle(active ? Palette.accent : Palette.text)
                Text(subtitle)
                    .font(.footnote)
                    .lineLimit(1)
                    .foregroundStyle(Palette.secondary)
            }
            Spacer(minLength: 0)
            if active {
                Image(systemName: "waveform").foregroundStyle(Palette.accent)
            }
        }
        .contentShape(Rectangle())
    }
}

func formatTime(_ seconds: Double) -> String {
    guard seconds.isFinite, seconds >= 0 else { return "0:00" }
    let s = Int(seconds)
    return String(format: "%d:%02d", s / 60, s % 60)
}
