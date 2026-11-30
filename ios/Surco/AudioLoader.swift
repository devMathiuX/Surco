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
    /// El primer pedazo de una canción que no se bajó antes es más chico
    /// (256 KiB, unos 15 s): llega antes y la canción arranca antes.
    static let firstChunk: UInt64 = 1 << 18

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
            let total: UInt64
            if let known = await AudioPrefetch.shared.total(video) {
                // Ya se bajó por adelantado: arranca sin esperar a la red.
                total = known
            } else {
                let start = UInt64(max(request.dataRequest?.requestedOffset ?? 0, 0))
                let piece = try await core.readAudio(
                    videoId: video, start: start, length: start == 0 ? firstChunk : chunk
                )
                total = piece.total
                first = piece
            }
            info.contentType = "public.mpeg-4-audio"
            info.contentLength = Int64(total)
            info.isByteRangeAccessSupported = true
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
            if let pending = first, !pending.data.isEmpty {
                piece = pending
                first = nil
            } else if let cached = await AudioPrefetch.shared.chunk(video, offset: offset, length: length) {
                piece = cached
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

/// Audio bajado por adelantado, en memoria: mientras suena una canción se
/// baja la que sigue, así arranca al toque y no se corta si la red anda mal.
actor AudioPrefetch {
    static let shared = AudioPrefetch()

    /// Canciones guardadas como máximo (la que suena y las que siguen).
    private let keep = 3
    /// Tope por canción: un video de una hora no se baja entero.
    private let maxBytes = 16 << 20

    private struct Entry {
        var total: UInt64
        var data = Data()
    }

    private var entries: [String: Entry] = [:]
    /// Del menos al más usado.
    private var order: [String] = []
    private var tasks: [String: Task<Void, Never>] = [:]

    /// Largo total del audio, si ya se empezó a bajar.
    func total(_ video: String) -> UInt64? { entries[video]?.total }

    /// Lo que haya guardado desde `offset` (a lo sumo `length` bytes).
    func chunk(_ video: String, offset: UInt64, length: UInt64) -> AudioChunk? {
        guard let entry = entries[video], offset < UInt64(entry.data.count) else { return nil }
        touch(video)
        let end = min(UInt64(entry.data.count), offset + length)
        let bytes = entry.data.subdata(in: Int(offset)..<Int(end))
        return AudioChunk(data: bytes, total: entry.total, mime: "audio/mp4")
    }

    /// Empieza a bajar un video (si no estaba ya).
    func prefetch(_ video: String, core: Core) {
        touch(video)
        guard entries[video] == nil, tasks[video] == nil else { return }
        tasks[video] = Task { await self.download(video, core: core) }
    }

    private func download(_ video: String, core: Core) async {
        defer { tasks[video] = nil }
        var offset: UInt64 = 0
        while !Task.isCancelled {
            guard let piece = try? await core.readAudio(
                videoId: video, start: offset, length: AudioLoader.chunk
            ), !piece.data.isEmpty else { return }
            var entry = entries[video] ?? Entry(total: piece.total)
            guard UInt64(entry.data.count) == offset else { return }
            entry.data.append(piece.data)
            entries[video] = entry
            evict()
            offset += UInt64(piece.data.count)
            if offset >= piece.total || entry.data.count >= maxBytes { return }
        }
    }

    private func touch(_ video: String) {
        order.removeAll { $0 == video }
        order.append(video)
    }

    private func evict() {
        while order.count > keep {
            let old = order.removeFirst()
            entries[old] = nil
            tasks.removeValue(forKey: old)?.cancel()
        }
    }
}
