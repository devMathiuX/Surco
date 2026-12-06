import Foundation
import JavaScriptCore
import Security
import SwiftUI
import WebKit

/// Sesión de YouTube (cuenta de Google) para los videos con restricción de
/// edad. Las cookies se guardan en el Llavero del iPhone (solo este equipo).
enum YoutubeSession {
    private static let service = "io.github.devmathiux.surco.youtube"
    private static let account = "session"

    private static var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
    }

    static func save(_ cookies: String) {
        let data = Data(cookies.utf8)
        let attrs: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        if SecItemUpdate(query as CFDictionary, attrs as CFDictionary) == errSecItemNotFound {
            SecItemAdd(query.merging(attrs) { $1 } as CFDictionary, nil)
        }
    }

    static func load() -> String? {
        var q = query
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func clear() {
        SecItemDelete(query as CFDictionary)
        // Las cookies de la vista web del login también.
        let store = WKWebsiteDataStore.default()
        store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {}
    }
}

/// Lo que el núcleo pide para los videos +18: correr el solver de
/// JavaScript de yt-dlp (en JavaScriptCore) y guardar las cookies renovadas.
final class IosYoutubeBridge: YoutubeBridge, @unchecked Sendable {
    func evaluateJs(script: String) -> String {
        // Un contexto nuevo por vez: el script define variables globales.
        guard let ctx = JSContext() else { return Self.error("no hay motor de JavaScript") }
        var failure: String?
        ctx.exceptionHandler = { _, exception in
            failure = exception?.toString() ?? "error de JavaScript"
        }
        let value = ctx.evaluateScript(script)
        if let failure { return Self.error(failure) }
        guard let value, value.isString, let text = value.toString() else {
            return Self.error("el solver no devolvió texto")
        }
        return text
    }

    func saveSession(cookies: String) {
        YoutubeSession.save(cookies)
    }

    private static func error(_ message: String) -> String {
        let data = try? JSONSerialization.data(withJSONObject: ["type": "error", "error": message])
        return data.flatMap { String(data: $0, encoding: .utf8) } ?? #"{"type":"error","error":"?"}"#
    }
}

/// Login con Google en una vista web: la página real de Google. Al volver a
/// youtube.com con la sesión abierta, guarda las cookies y cierra.
struct YoutubeLoginView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @Environment(\.dismiss) private var dismiss
    @State private var loading = true
    /// Llegó a YouTube y la sesión no aparece: qué cookies hay (solo nombres).
    @State private var missing: String?

    var body: some View {
        NavigationStack {
            YoutubeWebView(loading: $loading, missing: $missing) { cookies in
                model.youtubeSignedIn(cookies)
                dismiss()
            }
            .ignoresSafeArea(edges: .bottom)
            .overlay(alignment: .top) {
                if loading { ProgressView().padding(8) }
            }
            .overlay(alignment: .bottom) {
                if let missing {
                    Text(trf("youtube_no_session", missing))
                        .font(.footnote)
                        .foregroundStyle(p.text)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(p.raised)
                }
            }
            .navigationTitle(tr("youtube_sign_in"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(tr("cancel")) { dismiss() }
                }
            }
        }
    }
}

private struct YoutubeWebView: UIViewRepresentable {
    @Binding var loading: Bool
    @Binding var missing: String?
    let onSession: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
        // Google no deja entrar desde algunas vistas web: se presenta como Safari.
        view.customUserAgent = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
        view.navigationDelegate = context.coordinator
        if let url = URL(string: youtubeSignInUrl()) {
            view.load(URLRequest(url: url))
        }
        context.coordinator.watch(view)
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    static func dismantleUIView(_ view: WKWebView, coordinator: Coordinator) {
        coordinator.stop()
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate {
        let parent: YoutubeWebView
        private var done = false
        private var task: Task<Void, Never>?
        /// Cuándo llegó a YouTube por primera vez.
        private var reachedYoutube: Date?

        init(_ parent: YoutubeWebView) { self.parent = parent }

        /// Mira la sesión cada segundo mientras la ventana está abierta: las
        /// cookies pueden aparecer un rato después de que carga la página, y
        /// m.youtube.com navega sin avisar (no siempre llama a didFinish).
        func watch(_ webView: WKWebView) {
            task = Task { [weak self, weak webView] in
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(1))
                    guard let self, let webView, !self.done else { return }
                    await self.check(webView)
                }
            }
        }

        func stop() {
            task?.cancel()
            task = nil
        }

        private func check(_ webView: WKWebView) async {
            let cookies = await webView.configuration.websiteDataStore.httpCookieStore.allCookies()
            let youtube = cookies.filter { $0.domain == "youtube.com" || $0.domain.hasSuffix(".youtube.com") }
            let header = youtube.map { "\($0.name)=\($0.value)" }.joined(separator: "; ")
            guard !done else { return }
            if youtubeSessionValid(cookies: header) {
                done = true
                stop()
                parent.onSession(header)
                return
            }
            // En YouTube hace más de 15 s y no hay sesión: mostrar qué hay
            // (solo los nombres) para saber qué falta.
            guard let host = webView.url?.host, host == "youtube.com" || host.hasSuffix(".youtube.com") else { return }
            let since = reachedYoutube ?? Date()
            reachedYoutube = since
            if Date().timeIntervalSince(since) > 15 {
                let names = Set(youtube.map(\.name)).sorted().joined(separator: ", ")
                parent.missing = names.isEmpty ? "-" : names
            }
        }

        func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            parent.loading = true
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            parent.loading = false
            Task { await check(webView) }
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            parent.loading = false
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            parent.loading = false
        }

        // Que youtube.com no salte a la app de YouTube (enlace universal):
        // la sesión tiene que quedar en esta vista web.
        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction
        ) async -> WKNavigationActionPolicy {
            .allowWithoutTryingAppLink
        }
    }
}

/// Ajustes: cuenta de Google (opcional) para los videos +18.
struct YoutubeSection: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @State private var showLogin = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if model.youtubeConnected {
                Text(tr("youtube_connected")).foregroundStyle(p.text)
            } else {
                Text(tr("youtube_intro")).font(.subheadline).foregroundStyle(p.secondary)
            }
            Text(tr("youtube_warning")).font(.footnote).foregroundStyle(p.secondary)
            if model.youtubeConnected {
                Button(tr("youtube_disconnect")) { model.youtubeSignOut() }
                    .foregroundStyle(p.text)
                    .padding(.horizontal, 16).padding(.vertical, 12)
                    .overlay(Capsule().stroke(p.border))
            } else {
                PillButton(title: tr("youtube_sign_in")) { showLogin = true }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
        .sheet(isPresented: $showLogin) {
            YoutubeLoginView()
        }
    }
}
