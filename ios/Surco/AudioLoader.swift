import AVFoundation

/// Le da a AVPlayer el audio de YouTube a través del núcleo de Rust.
///
/// AVPlayer pide `surco-audio://<video>` y acá se contesta con pedazos de
/// hasta 1 MiB que baja `Core.readAudio`: así la descarga usa la misma IP
/// (IPv4) y el mismo `User-Agent` que pidieron la URL, YouTube no limita la
/// velocidad (como con un rango abierto) y una URL vencida se renueva sola.
final class AudioLoader: NSObject, AVAssetResourceLoaderDelegate {
    static let scheme = "surco-audio"
    /// 1 MiB: unos 60 s de audio a 128 kb/s.
    static let chunk: UInt64 = 1 << 20

    let queue = DispatchQueue(label: "surco.audio")
    /// Último error al bajar audio, para mostrarlo (AVPlayer lo cambia por
    /// "The operation could not be completed").
    nonisolated(unsafe) static var lastError: String?
    private let core: Core
    /// Pedidos en curso (solo se tocan desde `queue`).
    private var tasks: [ObjectIdentifier: Task<Void, Never>] = [:]

    init(core: Core) {
        self.core = core
    }

    static func url(video: String) -> URL {
        URL(string: "\(scheme)://\(video)") ?? URL(fileURLWithPath: "/")
    }

    func resourceLoader(
        _ resourceLoader: AVAssetResourceLoader,
        shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest
    ) -> Bool {
        guard request.request.url?.scheme == Self.scheme,
              let video = request.request.url?.host else { return false }
        let key = ObjectIdentifier(request)
        let core = core
        tasks[key] = Task.detached { [weak self] in
            do {
                try await Self.serve(request, video: video, core: core)
                request.finishLoading()
            } catch is CancellationError {
                // AVPlayer ya no lo quiere (seek o cambio de canción).
            } catch {
                Self.lastError = message(error)
                request.finishLoading(with: error)
            }
            self?.queue.async { self?.tasks[key] = nil }
        }
        return true
    }

    func resourceLoader(
        _ resourceLoader: AVAssetResourceLoader,
        didCancel request: AVAssetResourceLoadingRequest
    ) {
        tasks.removeValue(forKey: ObjectIdentifier(request))?.cancel()
    }

    private static func serve(
        _ request: AVAssetResourceLoadingRequest,
        video: String,
        core: Core
    ) async throws {
        var first: AudioChunk?
        if let info = request.contentInformationRequest {
            let start = UInt64(max(request.dataRequest?.requestedOffset ?? 0, 0))
            let piece = try await core.readAudio(videoId: video, start: start, length: chunk)
            info.contentType = "public.mpeg-4-audio"
            info.contentLength = Int64(piece.total)
            info.isByteRangeAccessSupported = true
            first = piece
        }
        guard let data = request.dataRequest else { return }
        var offset = UInt64(max(data.currentOffset, data.requestedOffset))
        let end: UInt64? = data.requestsAllDataToEndOfResource
            ? nil
            : UInt64(data.requestedOffset) + UInt64(data.requestedLength)
        while true {
            try Task.checkCancellation()
            if let end, offset >= end { break }
            var length = chunk
            if let end { length = min(length, end - offset) }
            let piece: AudioChunk
            if let pending = first {
                piece = pending
                first = nil
            } else {
                piece = try await core.readAudio(videoId: video, start: offset, length: length)
            }
            if piece.data.isEmpty { break }
            var bytes = piece.data
            if let end, UInt64(bytes.count) > end - offset {
                bytes = bytes.prefix(Int(end - offset))
            }
            data.respond(with: bytes)
            offset += UInt64(bytes.count)
            if offset >= piece.total { break }
        }
    }
}
