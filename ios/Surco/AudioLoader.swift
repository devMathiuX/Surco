import AVFoundation

/// Le da a AVPlayer el audio de YouTube a través del núcleo de Rust.
///
/// AVPlayer pide `surco-audio://<video>` y acá se contesta con pedazos de
/// hasta 1 MiB que baja `Core.readAudio`: así la descarga usa la misma IP
/// (IPv4) y el mismo `User-Agent` que pidieron la URL, YouTube no limita la
/// velocidad (como con un rango abierto) y una URL vencida se renueva sola.
///
/// El núcleo entrega el audio como AAC suelto (ADTS, `audio/aac`) en vez del
/// m4a de YouTube: con el m4a AVPlayer no arrancaba hasta tenerlo entero.
/// Con AAC suelto AVPlayer solo estima la duración (y ubica los saltos con
/// esa estimación, a unos segundos del lugar exacto), así que se anota la
/// exacta (`aacSeconds`) para mostrarla.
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
    private static let aacLock = NSLock()
    nonisolated(unsafe) private static var aac: [String: Double] = [:]

    /// Duración exacta de un video que suena como AAC suelto (nil si es m4a
    /// o todavía no se sabe).
    static func aacSeconds(_ video: String) -> Double? {
        aacLock.withLock { aac[video] }
    }

    static func note(_ video: String, mime: String, seconds: Double) {
        guard mime == "audio/aac", seconds > 0 else { return }
        aacLock.withLock {
            if aac.count > 50 { aac.removeAll() }
            aac[video] = seconds
        }
    }

    /// Tipo de archivo para AVPlayer según el MIME del núcleo.
    static func contentType(_ mime: String) -> String {
        mime == "audio/aac" ? "public.aac-audio" : "public.mpeg-4-audio"
    }
    private let core: Core
    /// Pedidos en curso (solo se tocan desde `queue`).
    private var tasks: [ObjectIdentifier: Task<Void, Never>] = [:]

    init(core: Core) {
        self.core = core
    }

    /// Pruebas del CI (YouTube no le da audio): `SURCO_FAKE_AUDIO=<archivo>`
    /// (en Documents) sirve ese m4a (o .aac, de `SURCO_FAKE_SECONDS` s) para
    /// cualquier video, por los mismos pedazos que el audio de verdad.
    static let fake: Data? = ProcessInfo.processInfo.environment["SURCO_FAKE_AUDIO"].flatMap {
        let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        return try? Data(contentsOf: dir.appendingPathComponent($0))
    }

    /// Un pedazo del audio: del núcleo (YouTube) o del archivo de prueba.
    static func read(_ core: Core, video: String, start: UInt64, length: UInt64) async throws -> AudioChunk {
        if let fake {
            // Como la red de un teléfono: 200 ms de espera al empezar y
            // `SURCO_FAKE_SPEED` KB/s (700 si no se dice), en pedazos de a lo
            // sumo 64 KiB como los del núcleo.
            let env = ProcessInfo.processInfo.environment
            let speed = env["SURCO_FAKE_SPEED"].flatMap(Double.init) ?? 700
            let length = min(length, 64 << 10)
            try await Task.sleep(for: .seconds((start == 0 ? 0.2 : 0) + Double(length) / 1024 / speed))
            let total = UInt64(fake.count)
            let from = Int(min(start, total)), to = Int(min(start + length, total))
            let aac = env["SURCO_FAKE_AUDIO"]?.hasSuffix(".aac") == true
            return AudioChunk(
                data: fake.subdata(in: from..<to), total: total, mime: aac ? "audio/aac" : "audio/mp4",
                seconds: env["SURCO_FAKE_SECONDS"].flatMap(Double.init) ?? 0
            )
        }
        return try await core.readAudio(videoId: video, start: start, length: length)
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
        let id = String(UInt(bitPattern: key.hashValue) % 10000)
        AudioLog.write("pedido \(id) \(video) desde=\(request.dataRequest?.requestedOffset ?? -1) "
            + "largo=\(request.dataRequest?.requestedLength ?? -1) "
            + "hastaElFinal=\(request.dataRequest?.requestsAllDataToEndOfResource ?? false) "
            + "info=\(request.contentInformationRequest != nil)")
        tasks[key] = Task.detached { [weak self] in
            do {
                try await Self.serve(request, video: video, core: core)
                request.finishLoading()
                AudioLog.write("pedido \(id) terminado en \(request.dataRequest?.currentOffset ?? -1)")
            } catch is CancellationError {
                // AVPlayer ya no lo quiere (seek o cambio de canción).
                AudioLog.write("pedido \(id) cancelado")
            } catch {
                Self.lastError = message(error)
                request.finishLoading(with: error)
                AudioLog.write("pedido \(id) error: \(error)")
            }
            self?.queue.async { self?.tasks[key] = nil }
        }
        return true
    }

    func resourceLoader(
        _ resourceLoader: AVAssetResourceLoader,
        didCancel request: AVAssetResourceLoadingRequest
    ) {
        AudioLog.write("pedido \(UInt(bitPattern: ObjectIdentifier(request).hashValue) % 10000) lo cancela AVPlayer "
            + "en \(request.dataRequest?.currentOffset ?? -1)")
        tasks.removeValue(forKey: ObjectIdentifier(request))?.cancel()
    }

    private static func serve(
        _ request: AVAssetResourceLoadingRequest,
        video: String,
        core: Core
    ) async throws {
        var first: AudioChunk?
        if let info = request.contentInformationRequest {
            let known: AudioChunk
            if let saved = await AudioPrefetch.shared.info(video) {
                // Ya se bajó por adelantado: arranca sin esperar a la red.
                known = saved
            } else {
                let start = UInt64(max(request.dataRequest?.requestedOffset ?? 0, 0))
                known = try await read(
                    core, video: video, start: start, length: start == 0 ? firstChunk : chunk
                )
                first = known
            }
            note(video, mime: known.mime, seconds: known.seconds)
            info.contentType = contentType(known.mime)
            info.contentLength = Int64(known.total)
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
                piece = try await read(core, video: video, start: offset, length: length)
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
        var mime: String
        var seconds: Double
        var data = Data()
    }

    private var entries: [String: Entry] = [:]
    /// Del menos al más usado.
    private var order: [String] = []
    private var tasks: [String: Task<Void, Never>] = [:]

    /// Largo total, tipo y duración del audio (sin datos), si ya se empezó
    /// a bajar.
    func info(_ video: String) -> AudioChunk? {
        entries[video].map { AudioChunk(data: Data(), total: $0.total, mime: $0.mime, seconds: $0.seconds) }
    }

    /// Lo que haya guardado desde `offset` (a lo sumo `length` bytes).
    func chunk(_ video: String, offset: UInt64, length: UInt64) -> AudioChunk? {
        guard let entry = entries[video], offset < UInt64(entry.data.count) else { return nil }
        touch(video)
        let end = min(UInt64(entry.data.count), offset + length)
        let bytes = entry.data.subdata(in: Int(offset)..<Int(end))
        return AudioChunk(data: bytes, total: entry.total, mime: entry.mime, seconds: entry.seconds)
    }

    /// Empieza a bajar un video (si no estaba ya).
    func prefetch(_ video: String, core: Core) {
        touch(video)
        guard entries[video] == nil, tasks[video] == nil else { return }
        tasks[video] = Task { await self.download(video, core: core) }
    }

    private func download(_ video: String, core: Core) async {
        AudioLog.write("precarga \(video) empieza")
        defer {
            tasks[video] = nil
            AudioLog.write("precarga \(video) termina con \(entries[video]?.data.count ?? 0) bytes")
        }
        var offset: UInt64 = 0
        while !Task.isCancelled {
            guard let piece = try? await AudioLoader.read(
                core, video: video, start: offset, length: AudioLoader.chunk
            ), !piece.data.isEmpty else { return }
            var entry = entries[video] ?? Entry(total: piece.total, mime: piece.mime, seconds: piece.seconds)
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

/// Registro del audio (pedidos de AVPlayer y estado del reproductor), en
/// Documents/audio-log.txt: se ve desde la app Archivos (En mi iPhone >
/// Surco) para mandarlo si una canción se traba. Pasados 256 KB el anterior
/// queda como audio-log-anterior.txt.
enum AudioLog {
    static let file: URL? = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)
        .first?.appendingPathComponent("audio-log.txt")
    private static let lock = NSLock()
    private static let start = Date()
    private static let limit = 256 << 10
    private static let stamp: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()

    static func write(_ line: @autoclosure () -> String) {
        guard let file else { return }
        let text = stamp.string(from: Date())
            + String(format: " %7.2f ", Date().timeIntervalSince(start)) + line() + "\n"
        lock.lock()
        defer { lock.unlock() }
        let fm = FileManager.default
        if let size = (try? fm.attributesOfItem(atPath: file.path))?[.size] as? Int, size > limit {
            let old = file.deletingLastPathComponent().appendingPathComponent("audio-log-anterior.txt")
            try? fm.removeItem(at: old)
            try? fm.moveItem(at: file, to: old)
        }
        if let handle = try? FileHandle(forWritingTo: file) {
            handle.seekToEndOfFile()
            handle.write(Data(text.utf8))
            try? handle.close()
        } else {
            try? Data(text.utf8).write(to: file)
        }
    }
}
