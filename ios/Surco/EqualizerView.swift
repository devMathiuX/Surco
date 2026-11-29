import SwiftUI

/// Ecualizador: prendido/apagado, ajustes de fábrica y las 10 bandas.
struct EqualizerView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p

    var body: some View {
        let eq = model.eq
        ZStack {
            Backdrop().ignoresSafeArea()
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Toggle(isOn: Binding(get: { eq.enabled }, set: { on in
                        var next = eq
                        next.enabled = on
                        model.setEq(next)
                    })) {
                        Text(tr(eq.enabled ? "on" : "off")).font(.headline).foregroundStyle(p.text)
                    }
                    .tint(p.accent)

                    Text(tr("equalizer_hint")).font(.footnote).foregroundStyle(p.secondary)

                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            let selected = matchingPreset(eq.gains)
                            ForEach(eqPresets, id: \.key) { preset in
                                Button {
                                    model.setEq(EqSettings(enabled: true, gains: preset.gains))
                                } label: {
                                    Text(tr(preset.key))
                                        .font(.subheadline.weight(.medium))
                                        .padding(.horizontal, 14)
                                        .padding(.vertical, 7)
                                        .foregroundStyle(selected == preset.key ? p.onAccent : p.text)
                                        .background(selected == preset.key ? p.accent : p.raised,
                                                    in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 16))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }

                    HStack(alignment: .bottom, spacing: 0) {
                        ForEach(eqBands.indices, id: \.self) { i in
                            VStack(spacing: 8) {
                                Text(String(format: "%+.0f", eq.gains[i]))
                                    .font(.caption2.monospacedDigit())
                                    .foregroundStyle(p.secondary)
                                BandSlider(value: Binding(get: { eq.gains[i] }, set: { v in
                                    var next = eq
                                    next.gains[i] = (v * 2).rounded() / 2
                                    next.enabled = true
                                    model.setEq(next)
                                }))
                                .frame(height: 220)
                                Text(label(eqBands[i]))
                                    .font(.caption2)
                                    .foregroundStyle(p.secondary)
                            }
                            .frame(maxWidth: .infinity)
                        }
                    }
                    .padding(.vertical, 12)
                    .background(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                    .opacity(eq.enabled ? 1 : 0.5)
                }
                .padding(20)
            }
        }
        .navigationTitle(tr("equalizer"))
        .navigationBarTitleDisplayMode(.inline)
    }

    private func label(_ f: Float) -> String {
        f >= 1000 ? "\(Int(f / 1000))k" : "\(Int(f))"
    }
}

/// Barra vertical de una banda (-12 a +12 dB).
struct BandSlider: View {
    @Environment(\.palette) private var p
    @Binding var value: Float

    var body: some View {
        GeometryReader { geo in
            let h = geo.size.height
            let f = CGFloat((value + eqMaxGain) / (2 * eqMaxGain))
            ZStack(alignment: .bottom) {
                Capsule().fill(p.raised).frame(width: 4)
                Rectangle().fill(p.border).frame(width: 14, height: 1)
                    .position(x: geo.size.width / 2, y: h / 2)
                Circle()
                    .fill(p.accent)
                    .frame(width: 20, height: 20)
                    .shadow(color: p.glow ? p.accent.opacity(0.5) : .clear, radius: 6)
                    .position(x: geo.size.width / 2, y: h * (1 - f))
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0).onChanged { g in
                let t = 1 - min(max(g.location.y / h, 0), 1)
                value = Float(t) * 2 * eqMaxGain - eqMaxGain
            })
        }
    }
}
