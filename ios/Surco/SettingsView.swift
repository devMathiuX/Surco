import SwiftUI

/// Ajustes: tema, color de acento, radio al terminar y versión.
struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @Environment(\.dismiss) private var dismiss
    @State private var custom = Color.blue
    @State private var openEq = false
    @State private var pickingAccent = false

    var body: some View {
        NavigationStack {
            ZStack {
                Backdrop().ignoresSafeArea()
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        group(tr("theme"), tr("theme_subtitle"))
                        LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible())], spacing: 10) {
                            ForEach(ThemePalette.all, id: \.id) { theme in
                                ThemeCard(theme: theme, selected: model.palette.id == theme.id) {
                                    model.setTheme(theme.id)
                                }
                            }
                        }
                        .padding(.horizontal, 16)

                        group(tr("accent_color"), tr("accent_hint"))
                        Button { pickingAccent = true } label: {
                            HStack(spacing: 12) {
                                Circle().fill(model.palette.accent).frame(width: 28, height: 28)
                                Text(tr("accent_color")).foregroundStyle(p.text)
                                Spacer()
                                Text(model.palette.accent.hexString.uppercased())
                                    .font(.footnote.monospaced())
                                    .foregroundStyle(p.secondary)
                                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(p.secondary)
                            }
                            .padding(14)
                            .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .padding(.horizontal, 16)

                        group(tr("more_settings"), nil)
                        HStack {
                            Image(systemName: "globe").foregroundStyle(p.accent)
                            Text(tr("language")).foregroundStyle(p.text)
                            Spacer()
                            Picker(tr("language"), selection: Binding(
                                get: { Lang.current }, set: { model.setLanguage($0) }
                            )) {
                                Text("Español").tag("es")
                                Text("English").tag("en")
                            }
                            .pickerStyle(.segmented)
                            .fixedSize()
                        }
                        .padding(14)
                        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        .padding(.horizontal, 16)

                        Toggle(isOn: Binding(get: { model.autoplay }, set: { _ in model.toggleAutoplay() })) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(tr("autoplay")).foregroundStyle(p.text)
                                Text(tr("autoplay_hint")).font(.footnote).foregroundStyle(p.secondary)
                            }
                        }
                        .tint(p.accent)
                        .padding(14)
                        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        .padding(.horizontal, 16)

                        Toggle(isOn: Binding(get: { model.normalize }, set: { _ in model.toggleNormalize() })) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(tr("normalize")).foregroundStyle(p.text)
                                Text(tr("normalize_hint")).font(.footnote).foregroundStyle(p.secondary)
                            }
                        }
                        .tint(p.accent)
                        .padding(14)
                        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        .padding(.horizontal, 16)

                        VStack(alignment: .leading, spacing: 10) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(tr("crossfade")).foregroundStyle(p.text)
                                Text(tr("crossfade_hint")).font(.footnote).foregroundStyle(p.secondary)
                            }
                            Picker(tr("crossfade"), selection: Binding(
                                get: { model.crossfade }, set: { model.setCrossfade($0) }
                            )) {
                                ForEach(AppModel.crossfades, id: \.self) { s in
                                    Text(s == 0 ? tr("off") : trf("crossfade_seconds", s)).tag(s)
                                }
                            }
                            .pickerStyle(.segmented)
                        }
                        .padding(14)
                        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        .padding(.horizontal, 16)

                        NavigationLink {
                            EqualizerView()
                        } label: {
                            HStack {
                                Image(systemName: "slider.vertical.3").foregroundStyle(p.accent)
                                Text(tr("equalizer")).foregroundStyle(p.text)
                                Spacer()
                                Text(tr(model.eq.enabled ? "on" : "off")).foregroundStyle(p.secondary)
                                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(p.secondary)
                            }
                            .padding(14)
                            .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
                        }
                        .padding(.horizontal, 16)

                        group(tr("account"), nil)
                        AccountSection()
                            .padding(.horizontal, 16)

                        group(tr("youtube_title"), nil)
                        YoutubeSection()
                            .padding(.horizontal, 16)

                        Text(trf("version", model.version()))
                            .font(.footnote)
                            .foregroundStyle(p.secondary)
                            .padding(20)
                    }
                    .padding(.bottom, 20)
                }
            }
            .navigationTitle(tr("settings"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(tr("ok")) { dismiss() }
                }
            }
            .navigationDestination(isPresented: $openEq) { EqualizerView() }
            .sheet(isPresented: $pickingAccent) {
                accentPicker
                    .presentationDetents([.height(250)])
                    .presentationDragIndicator(.visible)
                    .presentationBackground(p.panel)
            }
        }
        .onAppear { custom = model.palette.accent }
        .onAppear { if model.env["SURCO_EQ"] == "1" { openEq = true } }
        .onAppear { if model.env["SURCO_ACCENT"] == "1" { pickingAccent = true } }
    }

    /// Ventana con los colores de acento (se abre al tocar "Color de acento").
    private var accentPicker: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text(tr("accent_pick")).font(.headline).foregroundStyle(p.text)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 6), spacing: 14) {
                ForEach(accentSwatches, id: \.self) { hex in
                    Button {
                        model.setAccent(Color(hex: hex))
                        pickingAccent = false
                    } label: {
                        Circle().fill(Color(hex: hex))
                            .frame(width: 38, height: 38)
                            .overlay {
                                if model.palette.accent.hexString == Color(hex: hex).hexString {
                                    Circle().stroke(p.text, lineWidth: 2.5).padding(-4)
                                }
                            }
                    }
                }
                ColorPicker("", selection: $custom, supportsOpacity: false)
                    .labelsHidden()
                    .frame(width: 38, height: 38)
                    .onChange(of: custom) { _, color in
                        if color.hexString != model.palette.accent.hexString { model.setAccent(color) }
                    }
            }
        }
        .padding(.horizontal, 24)
        .padding(.top, 28)
        .frame(maxHeight: .infinity, alignment: .top)
    }

    private func group(_ title: String, _ subtitle: String?) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline).foregroundStyle(p.text)
            if let subtitle { Text(subtitle).font(.footnote).foregroundStyle(p.secondary) }
        }
        .padding(.horizontal, 20)
        .padding(.top, 18)
    }
}

/// Muestra de un tema: su fondo, una fila y el acento.
struct ThemeCard: View {
    let theme: ThemePalette
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 6) {
                    RoundedRectangle(cornerRadius: theme.radius / 2).fill(theme.accent).frame(width: 22, height: 22)
                    VStack(alignment: .leading, spacing: 3) {
                        Capsule().fill(theme.text.opacity(0.85)).frame(width: 54, height: 5)
                        Capsule().fill(theme.secondary.opacity(0.7)).frame(width: 34, height: 4)
                    }
                }
                RoundedRectangle(cornerRadius: theme.radius).fill(theme.raised).frame(height: 10)
                HStack {
                    Text(theme.name).font(.subheadline.weight(.semibold)).foregroundStyle(theme.text)
                    Spacer()
                    if selected { Image(systemName: "checkmark.circle.fill").foregroundStyle(theme.accent) }
                }
            }
            .padding(12)
            .background {
                ZStack {
                    theme.background
                    if let colors = theme.backdrop {
                        LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
                    }
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: max(theme.radius, 2) * 1.5, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: max(theme.radius, 2) * 1.5, style: .continuous)
                    .stroke(selected ? theme.accent : theme.border, lineWidth: selected ? 2 : 1)
            }
        }
        .buttonStyle(.plain)
    }
}

/// Entrar con un código por mail, sincronizar, salir o borrar la cuenta.
struct AccountSection: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @State private var email = ""
    @State private var code = ""
    @State private var confirmDelete = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let signed = model.accountEmail {
                Text(trf("signed_in_as", signed)).foregroundStyle(p.text)
                Text(tr(model.syncing ? "syncing" : "synced")).font(.footnote).foregroundStyle(p.secondary)
                HStack(spacing: 8) {
                    PillButton(title: tr("sync_now"), icon: "arrow.triangle.2.circlepath") {
                        Task { await model.syncNow() }
                    }
                    .disabled(model.syncing)
                    Button(tr("sign_out")) { Task { await model.signOut() } }
                        .foregroundStyle(p.text)
                        .padding(.horizontal, 16).padding(.vertical, 12)
                        .overlay(Capsule().stroke(p.border))
                }
                Button(tr("delete_account"), role: .destructive) { confirmDelete = true }
                    .font(.subheadline)
                    .disabled(model.accountBusy)
            } else if let sent = model.codeSentTo {
                Text(trf("code_sent", sent)).foregroundStyle(p.secondary)
                TextField(tr("code"), text: $code)
                    .keyboardType(.numberPad)
                    .textContentType(.oneTimeCode)
                    .onChange(of: code) { _, v in code = String(v.filter(\.isNumber).prefix(8)) }
                    .padding(12)
                    .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 10))
                if model.accountBusy {
                    ProgressView().frame(maxWidth: .infinity)
                } else {
                    PillButton(title: tr("sign_in")) { Task { await model.verifyCode(code) } }
                        .disabled(code.count < 6)
                        .opacity(code.count < 6 ? 0.5 : 1)
                }
                Button(tr("change_email")) {
                    code = ""
                    model.changeEmail()
                }
                .foregroundStyle(p.accent)
            } else {
                Label(tr("account_intro"), systemImage: "info.circle")
                    .font(.subheadline)
                    .foregroundStyle(p.secondary)
                TextField(tr("email"), text: $email)
                    .keyboardType(.emailAddress)
                    .textContentType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.send)
                    .onSubmit { Task { await model.sendCode(email) } }
                    .padding(12)
                    .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 10))
                if model.accountBusy {
                    ProgressView().frame(maxWidth: .infinity)
                } else {
                    PillButton(title: tr("send_code"), icon: "paperplane.fill") {
                        Task { await model.sendCode(email) }
                    }
                    .disabled(!email.contains("@"))
                    .opacity(email.contains("@") ? 1 : 0.5)
                }
            }
        }
        .padding(16)
        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
        .confirmationDialog(tr("delete_account_confirm"), isPresented: $confirmDelete, titleVisibility: .visible) {
            Button(tr("delete_account"), role: .destructive) { Task { await model.deleteAccount() } }
            Button(tr("cancel"), role: .cancel) {}
        }
    }
}
