import Foundation
import Network
import SwiftUI

/// ¿Hay internet? Lo sigue `NWPathMonitor` desde que arranca la app: si no
/// hay red, cualquier error se muestra como "Sin conexión a internet".
final class Connectivity: @unchecked Sendable {
    static let shared = Connectivity()

    private let monitor = NWPathMonitor()
    private let lock = NSLock()
    private var online = true

    private init() {
        monitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            self.lock.lock()
            self.online = path.status == .satisfied
            self.lock.unlock()
        }
        monitor.start(queue: DispatchQueue(label: "surco.red"))
    }

    var isOffline: Bool {
        lock.lock()
        defer { lock.unlock() }
        return !online
    }
}

/// Errores de NSURLError que quieren decir "no hay red".
private let offlineCodes: Set<Int> = [
    NSURLErrorNotConnectedToInternet,
    NSURLErrorNetworkConnectionLost,
    NSURLErrorCannotFindHost,
    NSURLErrorCannotConnectToHost,
    NSURLErrorDNSLookupFailed,
    NSURLErrorDataNotAllowed,
    NSURLErrorInternationalRoamingOff,
]

/// El texto técnico entero del error (para el log), sin el nombre del tipo.
func rawMessage(_ error: Error) -> String {
    if let e = error as? SurcoError {
        switch e {
        case .Invalid(let m), .Network(let m), .Storage(let m), .SignedOut(let m), .Paused(let m):
            return m
        }
    }
    let ns = error as NSError
    return "\(ns.localizedDescription) (\(ns.domain) \(ns.code))"
}

/// Un aviso corto y claro para el usuario: "Sin conexión a internet" en vez
/// de toda la cadena de "error sending request for url…". El detalle va al
/// log. Con `context` ("No se pudo importar") los errores raros dicen al
/// menos qué falló.
func message(_ error: Error, context: String? = nil) -> String {
    let raw = rawMessage(error)
    print("Surco error: \(raw)")
    let ns = error as NSError
    if Connectivity.shared.isOffline
        || (ns.domain == NSURLErrorDomain && offlineCodes.contains(ns.code)) {
        return tr("error_offline")
    }
    if let e = error as? SurcoError {
        switch e {
        // Los de la cuenta y los de "eso no sirve" ya vienen escritos para
        // el usuario.
        case .Invalid(let m), .SignedOut(let m), .Paused(let m):
            return readableError(message: m) ? m : (context ?? tr("error_generic"))
        default:
            break
        }
    }
    return friendly(raw, context: context)
}

/// Lo mismo, a partir del texto.
func friendly(_ raw: String, context: String? = nil) -> String {
    switch errorKind(message: raw) {
    case .offline: return tr("error_offline")
    case .timeout: return tr("error_timeout")
    case .blocked: return tr("error_blocked")
    case .server: return tr("error_server")
    case .notFound: return tr("error_not_found")
    case .other:
        if readableError(message: raw) {
            return context.map { "\($0): \(raw)" } ?? raw
        }
        return context ?? tr("error_generic")
    }
}

/// Ícono que acompaña a un aviso de error, o nil si el aviso no es de error.
func errorIcon(_ text: String) -> String? {
    switch text {
    case tr("error_offline"): return "wifi.slash"
    case tr("error_timeout"): return "hourglass"
    case tr("error_blocked"), tr("error_server"), tr("error_generic"), tr("error_play"):
        return "exclamationmark.circle"
    default: return nil
    }
}

/// Un error dentro de una pantalla (buscador, reproductor): ícono y texto
/// corto, en el color secundario. Nada de rojo gritón.
struct ErrorNote: View {
    @Environment(\.palette) private var p
    let text: String
    @State private var showAll = false

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: errorIcon(text) ?? "exclamationmark.circle")
            Text(text).lineLimit(2)
        }
        .font(.subheadline)
        .foregroundStyle(p.secondary)
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .surface(p.raised, in: Capsule())
        .contentShape(Capsule())
        // Si no entra, tocándolo se ve entero (y se puede copiar).
        .onTapGesture { showAll = true }
        .sheet(isPresented: $showAll) {
            ScrollView {
                Text(text)
                    .font(.body)
                    .foregroundStyle(p.text)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(20)
            }
            .presentationDetents([.medium])
            .presentationDragIndicator(.visible)
        }
    }
}
