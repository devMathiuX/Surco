import SwiftUI
import UIKit

/// Los temas de la PC y Android, con los mismos IDs: el ajuste `theme`
/// viaja con la cuenta y en el iPhone se ve el mismo.
struct ThemePalette: Equatable {
    var id: String
    var dark: Bool
    var radius: CGFloat
    var background: Color
    var panel: Color
    var surface: Color
    var raised: Color
    var border: Color
    var text: Color
    var secondary: Color
    var accent: Color
    var onAccent: Color
    /// Fondo de Vidrio y Brillo (en la PC es una imagen; acá un degradé).
    var backdrop: [Color]? = nil
    var radialBackdrop = false
    /// Sin portadas ni degradés (Minimal).
    var plain = false

    /// Vidrio y Brillo: tarjetas de vidrio que desenfocan el fondo.
    var glassy: Bool { id == "glass" || id == "glow" }
    /// Esquinas de tarjetas y portadas.
    var corner: CGFloat { radius == 0 ? 0 : min(radius * 2, 18) }
    /// Brillo del acento alrededor de botones y portadas.
    var glow: Bool { dark && !plain && id != "brutal" }
    /// Segundo color de los degradés: acento hacia turquesa.
    var accent2: Color { plain ? accent : accent.mix(with: Color(hex: 0x5EEAD4), by: 0.65) }
    /// Fondo de tarjetas: un poco más claro que el fondo.
    /// En Vidrio y Brillo es un velo claro sobre el vidrio (ver `surface`).
    var card: Color {
        if glassy { return .white.opacity(0.03) }
        return dark ? background.mix(with: .white, by: 0.045) : background.mix(with: .black, by: 0.03)
    }

    static let all: [ThemePalette] = [
        ThemePalette(id: "dark", dark: true, radius: 6, background: Color(hex: 0x0D1016), panel: Color(hex: 0x131722),
                     surface: Color(hex: 0x10131A), raised: Color(hex: 0x1A2030), border: Color(hex: 0x232A37),
                     text: Color(hex: 0xE8EBF1), secondary: Color(hex: 0x8B94A5), accent: Color(hex: 0x4C7EF3),
                     onAccent: .white),
        ThemePalette(id: "green", dark: true, radius: 6, background: Color(hex: 0x121212), panel: Color(hex: 0x121212),
                     surface: Color(hex: 0x000000), raised: Color(hex: 0x282828), border: Color(hex: 0x333333),
                     text: .white, secondary: Color(hex: 0xB3B3B3), accent: Color(hex: 0x1DB954), onAccent: .black),
        ThemePalette(id: "light", dark: false, radius: 6, background: Color(hex: 0xFAFAFA), panel: Color(hex: 0xFAFAFA),
                     surface: Color(hex: 0xF0F0F0), raised: Color(hex: 0xE2E2E2), border: Color(hex: 0xD4D4D4),
                     text: Color(hex: 0x1A1A1A), secondary: Color(hex: 0x6B6B6B), accent: Color(hex: 0x3D63DD),
                     onAccent: .white),
        ThemePalette(id: "light-pink", dark: false, radius: 6, background: Color(hex: 0xFFF7FA), panel: Color(hex: 0xFFF7FA),
                     surface: Color(hex: 0xFCECF3), raised: Color(hex: 0xF6D7E5), border: Color(hex: 0xEBC6D6),
                     text: Color(hex: 0x2A1520), secondary: Color(hex: 0x8A6675), accent: Color(hex: 0xD6337A),
                     onAccent: .white),
        ThemePalette(id: "glass", dark: true, radius: 12, background: Color(hex: 0x111827),
                     panel: Color(red: 0.09, green: 0.10, blue: 0.17, opacity: 0.97),
                     surface: .white.opacity(0.04), raised: .white.opacity(0.08), border: .white.opacity(0.22),
                     text: Color(hex: 0xF4F6FB), secondary: Color(red: 0.90, green: 0.93, blue: 1, opacity: 0.66),
                     accent: Color(hex: 0x9DB2FF), onAccent: Color(hex: 0x0E1020),
                     backdrop: [Color(hex: 0x1E2A5A), Color(hex: 0x3B2160), Color(hex: 0x0F3B4F)]),
        ThemePalette(id: "brutal", dark: true, radius: 0, background: Color(hex: 0x101010), panel: Color(hex: 0x151515),
                     surface: Color(hex: 0x151515), raised: Color(hex: 0x1E1E1E), border: Color(hex: 0x3A3A3A),
                     text: .white, secondary: Color(hex: 0xA3A3A3), accent: Color(hex: 0xB4F233), onAccent: .black),
        ThemePalette(id: "glow", dark: true, radius: 10, background: Color(hex: 0x09090F), panel: Color(hex: 0x13131C),
                     surface: .white.opacity(0.03), raised: .white.opacity(0.07), border: .white.opacity(0.12),
                     text: Color(hex: 0xECECF4), secondary: Color(hex: 0x8B8BA3), accent: Color(hex: 0x8B7CF6),
                     onAccent: Color(hex: 0x0B0B12),
                     backdrop: [Color(hex: 0x16112A), Color(hex: 0x09090F)], radialBackdrop: true),
        ThemePalette(id: "minimal", dark: true, radius: 0, background: Color(hex: 0x111111), panel: Color(hex: 0x1A1A1A),
                     surface: Color(hex: 0x161616), raised: Color(hex: 0x262626), border: Color(hex: 0x2A2A2A),
                     text: Color(hex: 0xE6E6E6), secondary: Color(hex: 0x8C8C8C), accent: Color(hex: 0xE6E6E6),
                     onAccent: Color(hex: 0x111111), plain: true),
    ]

    /// El tema guardado; uno desconocido (o "custom") arranca del oscuro.
    static func named(_ id: String?, background: String? = nil, accent: String? = nil) -> ThemePalette {
        let base = all.first { $0.id == id } ?? all[0]
        guard id == "custom" else { return base }
        let bg = Color(hexString: background) ?? base.background
        let ac = Color(hexString: accent) ?? base.accent
        var p = bg.luminance < 0.5 ? base : all[2]
        p.id = "custom"
        p.background = bg
        p.panel = bg
        p.accent = ac
        p.onAccent = ac.luminance < 0.5 ? .white : .black
        return p
    }

    /// Nombre visible del tema (clave `theme_<id>` de los textos).
    var name: String { tr("theme_" + id.replacingOccurrences(of: "-", with: "_")) }
}

/// Colores de acento para elegir rápido (los mismos de Android).
let accentSwatches: [UInt32] = [
    0x4C7EF3, 0x8B7CF6, 0xB57BFF, 0xE879F9, 0xFF5C93, 0xFF6B6B,
    0xFF9F43, 0xF5C451, 0xB4F233, 0x1DB954, 0x2DD4BF,
]

private struct PaletteKey: EnvironmentKey {
    static let defaultValue = ThemePalette.all[0]
}

extension EnvironmentValues {
    var palette: ThemePalette {
        get { self[PaletteKey.self] }
        set { self[PaletteKey.self] = newValue }
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }

    /// "#RRGGBB" o "RRGGBB".
    init?(hexString: String?) {
        guard var s = hexString?.trimmingCharacters(in: .whitespaces) else { return nil }
        if s.hasPrefix("#") { s.removeFirst() }
        guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
        self.init(hex: v)
    }

    var rgba: (Double, Double, Double, Double) {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        UIColor(self).getRed(&r, green: &g, blue: &b, alpha: &a)
        return (Double(r), Double(g), Double(b), Double(a))
    }

    var luminance: Double {
        let (r, g, b, _) = rgba
        return 0.299 * r + 0.587 * g + 0.114 * b
    }

    var hexString: String {
        let (r, g, b, _) = rgba
        return String(format: "#%02X%02X%02X", Int(r * 255), Int(g * 255), Int(b * 255))
    }

    func mix(with other: Color, by t: Double) -> Color {
        let (r1, g1, b1, a1) = rgba
        let (r2, g2, b2, a2) = other.rgba
        return Color(red: r1 + (r2 - r1) * t, green: g1 + (g2 - g1) * t,
                     blue: b1 + (b2 - b1) * t, opacity: a1 + (a2 - a1) * t)
    }
}

/// Fondo de la app: color, o el degradé de Vidrio y Brillo.
struct Backdrop: View {
    @Environment(\.palette) private var p

    var body: some View {
        if let colors = p.backdrop {
            ZStack {
                if p.radialBackdrop {
                    RadialGradient(colors: colors, center: .top, startRadius: 0, endRadius: 700)
                } else {
                    LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
                }
                // Manchas de color suaves: lo que el vidrio deja ver desenfocado.
                if p.glassy { blobs }
            }
            .drawingGroup()
        } else {
            p.background
        }
    }

    private var blobs: some View {
        GeometryReader { geo in
            let w = geo.size.width, h = geo.size.height
            ZStack {
                // Brillo: manda el fondo oscuro y los destellos son un detalle.
                let k = p.id == "glow" ? 0.25 : 1.0
                Circle().fill(p.accent.opacity(0.80 * k)).frame(width: w * 0.9).position(x: w * 0.85, y: h * 0.12)
                Circle().fill(p.accent2.opacity(0.65 * k)).frame(width: w * 0.8).position(x: w * 0.1, y: h * 0.48)
                if p.id != "glow" {
                    Circle().fill(p.accent.opacity(0.50)).frame(width: w * 0.7).position(x: w * 0.8, y: h * 0.85)
                }
            }
            .blur(radius: 70)
        }
    }
}

extension View {
    /// Fondo de tarjetas, botones y del reproductor chico. En Vidrio y Brillo
    /// es vidrio: en iOS 26 o más nuevo el Liquid Glass del sistema
    /// (refracta los bordes y brilla con la luz); antes, una imitación con
    /// material y un borde con brillo arriba.
    func surface<S: InsettableShape>(_ fill: Color, in shape: S) -> some View {
        modifier(Surface(fill: fill, shape: shape))
    }
}

private struct Surface<S: InsettableShape>: ViewModifier {
    @Environment(\.palette) private var p
    let fill: Color
    let shape: S

    func body(content: Content) -> some View {
        if p.glassy {
            #if compiler(>=6.2)
            if #available(iOS 26.0, *) {
                // Variante transparente (.clear): deja pasar casi toda la luz
                // del fondo. Lo marcado (filtro elegido, preset) va teñido
                // con el acento.
                content.glassEffect(fill == p.accent ? .clear.tint(p.accent.opacity(0.7)) : .clear, in: shape)
            } else {
                imitation(content)
            }
            #else
            imitation(content)
            #endif
        } else {
            content.background(fill, in: shape)
        }
    }

    /// iOS 17 a 25: el material va a un cuarto de opacidad (desenfoca un poco
    /// pero deja pasar el color del fondo) y un reflejo arriba hace que la
    /// tarjeta se vea iluminada.
    private func imitation(_ content: Content) -> some View {
        content.background {
            shape.fill(.ultraThinMaterial).opacity(0.25)
                .overlay(shape.fill(fill))
                .overlay(shape.fill(LinearGradient(colors: [.white.opacity(0.10), .clear],
                                                   startPoint: .top, endPoint: .center)))
                .overlay(
                    shape.strokeBorder(
                        LinearGradient(colors: [.white.opacity(0.5), .white.opacity(0.06), .white.opacity(0.2)],
                                       startPoint: .topLeading, endPoint: .bottomTrailing),
                        lineWidth: 0.8))
                .shadow(color: .black.opacity(0.12), radius: 10, y: 5)
        }
    }
}

// MARK: Textos

/// Idioma de la interfaz: el ajuste `language` (viaja con la cuenta) o el
/// del sistema. Es observable: al cambiarlo se redibujan todas las vistas
/// que usan `tr()`.
@Observable
final class Lang {
    nonisolated(unsafe) static let shared = Lang()

    var code: String = {
        let code = Locale.preferredLanguages.first ?? "es"
        return code.hasPrefix("es") ? "es" : "en"
    }()

    static var current: String {
        get { shared.code }
        set { shared.code = newValue }
    }
}

func tr(_ key: String) -> String {
    let table = Lang.current == "en" ? stringsEn : stringsEs
    return table[key] ?? stringsEs[key] ?? key
}

/// Lista de textos (un string-array de Android): "nombre.0", "nombre.1"...
func trList(_ key: String) -> [String] {
    let table = Lang.current == "en" ? stringsEn : stringsEs
    var out: [String] = []
    while let v = table["\(key).\(out.count)"] ?? stringsEs["\(key).\(out.count)"] { out.append(v) }
    return out
}

func trf(_ key: String, _ args: CVarArg...) -> String {
    String(format: tr(key), arguments: args)
}

/// "1 canción" / "12 canciones".
func songsCount(_ n: Int) -> String {
    String(format: tr(n == 1 ? "songs.one" : "songs.other"), n)
}
