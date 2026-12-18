import AVFoundation
import MediaPlayer
import Observation
import UIKit

/// Un elemento de la cola: una canción (de una playlist, el video se elige
/// al cargarla) o un video concreto (del buscador o de la radio).
/// Repetir: nada, toda la cola (la playlist) o la canción que suena.
enum RepeatMode: String {
    case off, all, one

    var next: RepeatMode {
        switch self {
        case .off: .all
        case .all: .one
        case .one: .off
        }
    }
}

struct QueueItem: Identifiable, Equatable {
    let id = UUID()
    var video: String?
    var title: String
    var artist: String
    var song: Song?
    var playlistId: String?

    static func == (a: QueueItem, b: QueueItem) -> Bool { a.id == b.id }

    init(video: Video) {
        self.video = video.id
        title = video.title
        artist = video.channel ?? ""
    }

    init(song: Song, video: String?, playlistId: String?) {
        self.video = video
        self.song = song
        self.playlistId = playlistId
        title = song.title
        artist = song.artists.joined(separator: ", ")
    }

    /// La canción tal como se anota en el historial.
    var historySong: Song {
        song ?? Song(title: title, artists: artist.isEmpty ? [] : [artist], album: nil,
                     durationMs: 0, isrc: nil, spotifyId: nil)
    }
}

/// Miniatura de YouTube de un video.
func thumbnail(_ video: String?) -> URL? {
    video.flatMap { URL(string: "https://i.ytimg.com/vi/\($0)/hqdefault.jpg") }
}

/// Reproductor: AVPlayer con la cola, segundo plano, pantalla bloqueada y
/// controles de auriculares (MPRemoteCommandCenter).
@MainActor
@Observable
final class Player {
    private(set) var queue: [QueueItem] = []
    private(set) var index: Int?
    private(set) var playing = false
    private(set) var loading = false
    private(set) var position: Double = 0
    private(set) var duration: Double = 0
    var error: String?
    /// De dónde viene la cola ("Reproduciendo de: …").
    private(set) var from = ""
    private(set) var shuffle = false
    private(set) var repeatMode = RepeatMode.off
    /// Temporizador para dormir: pausar a esta hora…
    private(set) var sleepAt: Date?
    /// …o al terminar la canción que suena.
    private(set) var sleepEnd = false

    var current: QueueItem? { index.flatMap { queue.indices.contains($0) ? queue[$0] : nil } }

    @ObservationIgnored private let core: Core
    @ObservationIgnored private let loader: AudioLoader
    @ObservationIgnored private var player = AVPlayer()
    /// Transición: dos AVPlayer que se turnan. Mientras uno termina su
    /// canción bajando, el de reserva arranca la siguiente subiendo y pasa a
    /// ser `player`.
    @ObservationIgnored private var standby = AVPlayer()
    /// El que está terminando su canción durante la transición.
    @ObservationIgnored private var outgoing: AVPlayer?
    @ObservationIgnored private var outgoingGain: Float = 1
    @ObservationIgnored private var fadeFrom = Date.distantPast
    @ObservationIgnored private var fadeLen: Double = 1
    /// Elemento de la cola (y su video) que quedó preparado en el de reserva.
    @ObservationIgnored private var standbyFor: UUID?
    @ObservationIgnored private var standbyVideo: String?
    @ObservationIgnored private var standbyItem: AVPlayerItem?
    @ObservationIgnored private var timeObserver: Any?
    @ObservationIgnored private var endObserver: NSObjectProtocol?
    @ObservationIgnored private var statusObserver: NSKeyValueObservation?
    @ObservationIgnored private var loadTask: Task<Void, Never>?
    @ObservationIgnored private var radioTask: Task<Void, Never>?
    /// Videos que ya sonaron en esta sesión: la radio no los repite.
    @ObservationIgnored private var played: Set<String> = []
    @ObservationIgnored private var playedTitles: [String] = []
    /// Agregar parecidas al final (radio) al terminar la cola.
    @ObservationIgnored var radio = true
    /// Duración real de la canción que suena (la de YouTube). AVPlayer a
    /// veces calcula el doble con estos archivos y deja la mitad en silencio.
    @ObservationIgnored private var knownDuration: Double = 0
    /// Video del `player` actual.
    @ObservationIgnored private var currentVideo: String?
    /// Con AAC suelto, AVPlayer ubica los saltos según la duración que
    /// estima (puede errarle un 5 %): se le pide otro segundo para caer donde
    /// corresponde, y su reloj queda corrido esto respecto del real.
    @ObservationIgnored private var timeShift: Double = 0
    @ObservationIgnored private var prefetchTask: Task<Void, Never>?
    @ObservationIgnored private var artworkFor: String?
    @ObservationIgnored private var artwork: MPMediaItemArtwork?
    /// Volumen parejo: baja lo que YouTube dice que suena más fuerte.
    @ObservationIgnored var normalize = false
    /// Segundos de transición entre canciones (0 = sin transición).
    @ObservationIgnored var crossfade: Double = 0
    /// Cuánto más fuerte que la referencia suena la canción actual.
    @ObservationIgnored private var loudnessDb: Float?
    @ObservationIgnored private var volumeObserver: Any?
    /// Vigila que la canción avance: si se traba (la red cortó un pedazo,
    /// AVPlayer quedó esperando o falló a mitad), la vuelve a cargar desde
    /// el mismo segundo.
    @ObservationIgnored private var watchdog: Timer?
    @ObservationIgnored private var stuckSince: Date?
    @ObservationIgnored private var lastTime: Double = -1
    /// Recargas de la canción actual por trabarse (se cortan a las 3).
    @ObservationIgnored private var recoveries = 0
    @ObservationIgnored private var recovering = false
    @ObservationIgnored private var sessionObservers: [NSObjectProtocol] = []
    /// Una llamada o Siri cortó la música mientras sonaba.
    @ObservationIgnored private var resumeAfterInterruption = false
    /// Al cargar, ir a este segundo (cola recuperada, cambio de video).
    @ObservationIgnored private var pendingSeek: Double = 0
    /// La próxima canción que cargue queda en pausa (temporizador).
    @ObservationIgnored private var pauseOnStart = false
    @ObservationIgnored private var lastSave = Date.distantPast

    init(core: Core) {
        self.core = core
        loader = AudioLoader(core: core)
        player.automaticallyWaitsToMinimizeStalling = true
        standby.automaticallyWaitsToMinimizeStalling = true
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
        attachObservers()
        repeatMode = RepeatMode(rawValue: UserDefaults.standard.string(forKey: "repeat") ?? "") ?? .off
        setupRemote()
        observeSession()
        restoreQueue()
        Task { await core.warmUp() }
        watchdog = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkStuck() }
        }
    }

    /// La barra (cada 0,5 s) y el volumen (cada 0,1 s) siguen al `player` actual.
    private func attachObservers() {
        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.5, preferredTimescale: 600), queue: .main
        ) { [weak self] time in
            MainActor.assumeIsolated { self?.tick(time) }
        }
        // Volumen (parejo, transición, temporizador) más seguido que la barra.
        volumeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.1, preferredTimescale: 600), queue: .main
        ) { [weak self] time in
            MainActor.assumeIsolated { self?.volumeTick(time) }
        }
    }

    private func detachObservers() {
        if let timeObserver { player.removeTimeObserver(timeObserver) }
        if let volumeObserver { player.removeTimeObserver(volumeObserver) }
        timeObserver = nil
        volumeObserver = nil
    }

    // MARK: Cola

    /// Pone a sonar una lista. Si es una playlist, el aleatorio es el que
    /// quedó la última vez que se escuchó (o `shuffle`, si se pide).
    func play(_ items: [QueueItem], at start: Int = 0, from: String = "", shuffle wanted: Bool? = nil) {
        var items = items
        var start = start
        if let playlist = items.first?.playlistId {
            shuffle = wanted ?? UserDefaults.standard.bool(forKey: Self.shuffleKey(playlist))
            if wanted != nil { saveShuffle(playlist) }
        }
        if shuffle, items.indices.contains(start) {
            let first = items.remove(at: start)
            items = [first] + items.shuffled()
            start = 0
        }
        queue = items
        self.from = from
        pauseOnStart = false
        radioTask?.cancel()
        radioTask = nil
        load(start)
    }

    /// Un video del buscador: suena y atrás vienen parecidas (radio).
    func play(video: Video, from: String = tr("from_search")) {
        play([QueueItem(video: video)], from: from)
    }

    /// Radio de una canción: el video y parecidas.
    func startRadio(video: String, title: String, artist: String?) {
        let item = QueueItem(video: Video(id: video, title: title, channel: artist, durationSecs: nil, views: nil))
        play([item], from: tr("from_radio"))
        extendIfNeeded(seed: video, force: true)
    }

    /// Agrega a la cola: después de la actual o al final.
    func enqueue(_ item: QueueItem, next: Bool) {
        guard let index else {
            play([item])
            return
        }
        if next {
            queue.insert(item, at: min(index + 1, queue.count))
            prefetchNext()
        } else {
            queue.append(item)
            if index + 1 == queue.count - 1 { prefetchNext() }
        }
    }

    func remove(_ item: QueueItem) {
        guard let i = queue.firstIndex(of: item), i != index else { return }
        queue.remove(at: i)
        if let index, i < index { self.index = index - 1 }
    }

    func move(from source: IndexSet, to destination: Int) {
        let currentId = current?.id
        queue.move(fromOffsets: source, toOffset: destination)
        index = queue.firstIndex { $0.id == currentId }
        prefetchNext()
    }

    func toggleShuffle() {
        shuffle.toggle()
        if let playlist = current?.playlistId { saveShuffle(playlist) }
        guard shuffle, let index else { return }
        let rest = queue[(index + 1)...].shuffled()
        queue = Array(queue[...index]) + rest
    }

    func toggleRepeat() {
        repeatMode = repeatMode.next
        UserDefaults.standard.set(repeatMode.rawValue, forKey: "repeat")
    }

    /// Si una playlist quedó en aleatorio (se recuerda por playlist).
    static func shuffleOn(_ playlist: String) -> Bool {
        UserDefaults.standard.bool(forKey: shuffleKey(playlist))
    }

    private static func shuffleKey(_ playlist: String) -> String { "shuffle.\(playlist)" }

    private func saveShuffle(_ playlist: String) {
        UserDefaults.standard.set(shuffle, forKey: Self.shuffleKey(playlist))
    }

    /// El ecualizador cambió: si se prendió, se pone en la canción que suena.
    func refreshEq() {
        if let item = player.currentItem { Task { await attachEq(to: item) } }
    }

    func toggle() {
        guard let index, current != nil else { return }
        if player.currentItem == nil, !loading {
            // La cola que quedó de la vez anterior: carga donde había quedado.
            load(index, at: position)
            return
        }
        if playing {
            player.pause()
            finishFade()
        } else {
            try? AVAudioSession.sharedInstance().setActive(true)
            player.play()
        }
        playing.toggle()
        resumeAfterInterruption = false
        updateNowPlaying()
        saveQueue()
    }

    func next() {
        guard let index else { return }
        if index + 1 >= queue.count, repeatMode == .all, !queue.isEmpty {
            // Repetir la playlist: vuelve a la primera (otro orden si es aleatorio).
            if shuffle { queue.shuffle() }
            load(0)
            return
        }
        guard index + 1 < queue.count else {
            player.pause()
            playing = false
            pauseOnStart = false
            return
        }
        load(index + 1)
    }

    func previous() {
        guard let index else { return }
        if position > 3 || index == 0 {
            seek(to: 0)
        } else {
            load(index - 1)
        }
    }

    func seek(to seconds: Double) {
        position = seconds
        player.seek(to: CMTime(seconds: avTime(seconds), preferredTimescale: 600))
        updateNowPlaying()
    }

    /// Segundo real de la canción según el reloj de AVPlayer.
    private func realTime(_ t: Double) -> Double {
        t - timeShift
    }

    /// El segundo que hay que pedirle a AVPlayer para caer en el segundo
    /// real `seconds`. Con AAC suelto AVPlayer reparte los bytes según su
    /// duración estimada; con la exacta (del núcleo) se corrige.
    private func avTime(_ seconds: Double) -> Double {
        timeShift = 0
        guard let video = currentVideo, let exact = AudioLoader.aacSeconds(video),
              let item = player.currentItem else { return seconds }
        let estimated = item.duration.seconds
        guard estimated.isFinite, estimated > 0, exact > 0 else { return seconds }
        let target = seconds * estimated / exact
        timeShift = target - seconds
        AudioLog.write(String(format: "salto a %.1f s: AVPlayer %.1f (estima %.1f de %.1f)",
                              seconds, target, estimated, exact))
        return target
    }

    func jump(to item: QueueItem) {
        pauseOnStart = false
        if let i = queue.firstIndex(of: item) { load(i) }
    }

    // MARK: Carga

    private func load(_ i: Int, at start: Double = 0) {
        guard queue.indices.contains(i) else { return }
        if !recovering { recoveries = 0 }
        AudioLog.write("cargar \(i) desde \(start) recargas=\(recoveries)")
        recovering = false
        stuckSince = nil
        index = i
        loading = true
        error = nil
        position = start
        pendingSeek = start
        loudnessDb = nil
        duration = Double(queue[i].song?.durationMs ?? 0) / 1000
        knownDuration = 0
        timeShift = 0
        currentVideo = nil
        prefetchTask?.cancel()
        finishFade()
        dropStandby()
        player.pause()
        player.replaceCurrentItem(with: nil)
        updateNowPlaying()
        loadTask?.cancel()
        let item = queue[i]
        loadTask = Task { [weak self] in
            guard let self else { return }
            do {
                var video = item.video
                if video == nil, let song = item.song {
                    video = try await self.core.resolve(song: song).youtubeId
                }
                guard !Task.isCancelled, let video else { return }
                if let pos = self.queue.firstIndex(of: item) { self.queue[pos].video = video }
                self.start(video: video, item: item)
            } catch {
                guard !Task.isCancelled else { return }
                self.error = message(error)
                self.loading = false
            }
        }
    }

    private func makeItem(video: String) -> AVPlayerItem {
        let asset = AVURLAsset(url: AudioLoader.url(video: video))
        asset.resourceLoader.setDelegate(loader, queue: loader.queue)
        return AVPlayerItem(asset: asset)
    }

    /// Pone a sonar un video. Con `prepared`, el ítem ya está cargado en
    /// `player` (la transición): solo falta anotarlo y seguirlo.
    private func start(video: String, item: QueueItem, prepared: AVPlayerItem? = nil) {
        AudioLoader.lastError = nil
        currentVideo = video
        let playerItem = prepared ?? makeItem(video: video)
        statusObserver = playerItem.observe(\.status) { [weak self] observed, _ in
            let failed = observed.status == .failed
            let text = AudioLoader.lastError ?? observed.error.map { message($0) }
            let ready = observed.status == .readyToPlay
            AudioLog.write("item \(video) estado=\(observed.status.rawValue) error=\(text ?? "-")")
            Task { @MainActor in
                guard let self else { return }
                if failed { self.error = text ?? tr("error_play") }
                if ready, self.pendingSeek > 0, self.player.currentItem === observed {
                    let target = self.avTime(self.pendingSeek)
                    self.player.seek(to: CMTime(seconds: target, preferredTimescale: 600))
                    self.pendingSeek = 0
                }
                self.loading = false
            }
        }
        if let endObserver { NotificationCenter.default.removeObserver(endObserver) }
        endObserver = NotificationCenter.default.addObserver(
            forName: AVPlayerItem.didPlayToEndTimeNotification, object: playerItem, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                AudioLog.write(String(format: "terminó en %.1f (duración %.1f)",
                                      self.player.currentTime().seconds, self.knownDuration))
                if self.sleepEnd {
                    // Temporizador "al terminar esta canción": queda lista la
                    // siguiente, en pausa.
                    self.sleepEnd = false
                    if self.repeatMode == .one {
                        self.seek(to: 0)
                        self.playing = false
                        self.updateNowPlaying()
                    } else {
                        self.pauseOnStart = true
                        self.next()
                    }
                } else if self.endedEarly() {
                    // AVPlayer dio la canción por terminada mucho antes de
                    // su final (se cortó la descarga): sigue desde ahí.
                    self.recover()
                } else if self.repeatMode == .one {
                    self.seek(to: 0); self.player.play()
                } else {
                    self.next()
                }
            }
        }
        let paused = pauseOnStart && prepared == nil
        pauseOnStart = false
        player.volume = volumeFor(time: pendingSeek)
        if prepared == nil {
            player.replaceCurrentItem(with: playerItem)
        } else {
            loading = false
        }
        if !paused {
            try? AVAudioSession.sharedInstance().setActive(true)
            player.play()
        }
        Task { await attachEq(to: playerItem) }
        // La duración de YouTube corta la canción donde termina el audio.
        Task { [weak self] in
            guard let self else { return }
            let stream = try? await self.core.stream(videoId: video, refresh: false)
            // Prueba del CI: el audio de prueba dura 200 s.
            let duration = stream?.durationSecs ?? (AudioLoader.fake != nil ? 199 : nil)
            guard self.player.currentItem === playerItem else { return }
            self.loudnessDb = stream?.loudnessDb
            guard let secs = duration, secs > 0 else { return }
            if let exact = AudioLoader.aacSeconds(video) {
                // AAC suelto: termina solo donde termina el audio.
                self.knownDuration = exact
                self.duration = exact
                self.updateNowPlaying()
                return
            }
            let real = Double(secs) + 1
            self.knownDuration = real
            self.duration = real
            AudioLog.write("duración de YouTube \(real) s")
            playerItem.forwardPlaybackEndTime = CMTime(seconds: real, preferredTimescale: 600)
            self.updateNowPlaying()
        }
        playing = !paused
        if paused { loading = false }
        played.insert(video)
        playedTitles.append(item.title)
        try? core.recordPlay(song: item.historySong, playlistId: item.playlistId, youtubeId: video)
        updateNowPlaying()
        saveQueue()
        extendIfNeeded(seed: video)
        prefetchNext()
    }

    /// Radio: con una canción o menos por delante, suma parecidas.
    private func extendIfNeeded(seed: String, force: Bool = false) {
        // Repitiendo no se agregan parecidas (como en la PC).
        guard (radio && repeatMode == .off) || force, let index, queue.count - index <= 2,
              radioTask == nil else { return }
        let avoidIds = Array(played) + queue.compactMap(\.video)
        let avoidTitles = playedTitles + queue.map(\.title)
        radioTask = Task { [weak self] in
            guard let self else { return }
            defer { self.radioTask = nil }
            guard let more = try? await self.core.similar(
                videoId: seed, avoidIds: avoidIds, avoidTitles: avoidTitles, limit: 15
            ), !Task.isCancelled else { return }
            let hadNext = self.index.map { $0 + 1 < self.queue.count } ?? true
            self.queue.append(contentsOf: more.map(QueueItem.init(video:)))
            // La cola no tenía siguiente: ahora sí, se baja.
            if !hadNext { self.prefetchNext() }
        }
    }

    private func tick(_ time: CMTime) {
        guard let item = player.currentItem else { return }
        position = time.seconds.isFinite ? max(0, realTime(time.seconds)) : 0
        let total = item.duration.seconds
        if let video = currentVideo, let exact = AudioLoader.aacSeconds(video) {
            // AAC suelto: la duración exacta es la del núcleo (AVPlayer la
            // estima) y no hace falta cortar en la de YouTube.
            if knownDuration != exact {
                knownDuration = exact
                item.forwardPlaybackEndTime = .invalid
                AudioLog.write("AAC suelto: dura \(exact) s (AVPlayer estima \(total))")
            }
            duration = exact
        } else if knownDuration > 0 {
            duration = total.isFinite && total > 0 ? min(total, knownDuration) : knownDuration
        } else if total.isFinite, total > 0 {
            duration = total
        }
        if loading, item.status == .readyToPlay, player.timeControlStatus == .playing {
            loading = false
            updateNowPlaying()
        }
        if playing, Date().timeIntervalSince(lastSave) > 10 { saveQueue() }
    }

    /// Baja por adelantado la canción que sigue (eligiendo antes su video si
    /// es de una playlist), así arranca al toque.
    private func prefetchNext() {
        guard let index, queue.indices.contains(index + 1) else { return }
        let item = queue[index + 1]
        prefetchTask?.cancel()
        prefetchTask = Task { [weak self] in
            guard let self else { return }
            // Que la actual tome ventaja antes de repartir la conexión.
            try? await Task.sleep(for: .seconds(3))
            var video = item.video
            if video == nil, let song = item.song {
                video = try? await self.core.resolve(song: song).youtubeId
                if let video, let pos = self.queue.firstIndex(of: item) { self.queue[pos].video = video }
            }
            guard !Task.isCancelled, let video else { return }
            await AudioPrefetch.shared.prefetch(video, core: self.core)
        }
    }

    // MARK: Canción trabada

    /// Cada 2 s: si debería estar sonando y no avanza hace 8 s (o falló a
    /// mitad de canción), la recarga desde donde iba.
    private func checkStuck() {
        if playing || loading, let item = player.currentItem {
            let ranges = item.loadedTimeRanges.map {
                let r = $0.timeRangeValue
                return String(format: "%.1f-%.1f", r.start.seconds, (r.start + r.duration).seconds)
            }
            AudioLog.write(String(format: "t=%.1f ", player.currentTime().seconds)
                + "estado=\(player.timeControlStatus.rawValue) "
                + "espera=\(player.reasonForWaitingToPlay?.rawValue ?? "-") item=\(item.status.rawValue) "
                + "cargado=\(ranges) duracion=\(item.duration.seconds) error=\(item.error.map { "\($0)" } ?? "-")")
        }
        guard playing, !loading, outgoing == nil, index != nil, let item = player.currentItem else {
            stuckSince = nil
            lastTime = -1
            return
        }
        let now = player.currentTime().seconds
        let moving = now.isFinite && now != lastTime && player.timeControlStatus == .playing
        lastTime = now
        if moving {
            stuckSince = nil
            return
        }
        // Falló al arrancar: eso ya lo muestra el error de siempre.
        if item.status == .failed, position < 1 { return }
        if item.status == .failed {
            recover()
            return
        }
        let since = stuckSince ?? Date()
        stuckSince = since
        if Date().timeIntervalSince(since) >= 8 { recover() }
    }

    /// Terminó, pero faltaba bastante según la duración de YouTube.
    private func endedEarly() -> Bool {
        let t = realTime(player.currentTime().seconds)
        return knownDuration > 0 && t.isFinite && t < knownDuration - 5
    }

    /// Vuelve a cargar la canción actual desde el segundo en que iba (con
    /// una URL nueva si hace falta). A la tercera vez seguida se rinde.
    private func recover() {
        guard let index else { return }
        stuckSince = nil
        guard recoveries < 3 else {
            // No hubo caso: avisa y pasa a la siguiente en vez de quedarse
            // trabada (si era la última, queda en pausa).
            let text = AudioLoader.lastError ?? tr("error_play")
            AudioLog.write("se rinde: \(text)")
            recoveries = 0
            if index + 1 < queue.count || repeatMode == .all {
                next()
            } else {
                player.pause()
                playing = false
                updateNowPlaying()
            }
            error = text
            return
        }
        recoveries += 1
        recovering = true
        AudioLog.write("recargar (vez \(recoveries))")
        let t = realTime(player.currentTime().seconds)
        let at = t.isFinite && t > 0 ? t : position
        load(index, at: max(0, at - 1))
    }

    // MARK: Temporizador para dormir

    /// Pausar en tantos minutos.
    func setSleep(minutes: Int) {
        sleepAt = Date().addingTimeInterval(Double(minutes) * 60)
        sleepEnd = false
    }

    /// Pausar al terminar la canción que suena.
    func setSleepAtEnd() {
        sleepAt = nil
        sleepEnd = true
    }

    func cancelSleep() {
        sleepAt = nil
        sleepEnd = false
        player.volume = volumeFor(time: position)
    }

    // MARK: Cambiar el video

    /// Otro video para una canción: se cambia en la cola y, si es la que
    /// suena, sigue desde el mismo segundo con el video nuevo.
    func changeVideo(for song: Song, to video: String) {
        for i in queue.indices where queue[i].song == song {
            queue[i].video = video
        }
        if let index, queue[index].song == song {
            load(index, at: position)
        } else {
            prefetchNext()
        }
    }

    // MARK: Volumen

    /// Volumen de AVPlayer en este segundo de la canción: volumen parejo,
    /// subida y bajada de la transición y los últimos 10 s del temporizador.
    private func volumeFor(time t: Double) -> Float {
        var volume: Float = normalize ? normalizeGain(loudnessDb: loudnessDb) : 1
        if outgoing != nil {
            // Transición: la que entra sube mientras la otra baja.
            volume *= Float(sin(fadeLevel * .pi / 2))
        }
        return volume * sleepFade
    }

    /// Avance de la transición (0-1).
    private var fadeLevel: Double {
        min(1, max(0, Date().timeIntervalSince(fadeFrom) / fadeLen))
    }

    /// Los últimos 10 s del temporizador bajan el volumen.
    private var sleepFade: Float {
        guard let sleepAt else { return 1 }
        let left = sleepAt.timeIntervalSinceNow
        return left < 10 ? Float(max(0, left) / 10) : 1
    }

    private func volumeTick(_ time: CMTime) {
        guard player.currentItem != nil else { return }
        if let sleepAt, sleepAt.timeIntervalSinceNow <= 0, playing {
            self.sleepAt = nil
            player.pause()
            finishFade()
            playing = false
            updateNowPlaying()
            saveQueue()
        }
        let t = time.seconds.isFinite ? realTime(time.seconds) : 0
        crossfadeStep(at: t)
        if let out = outgoing {
            let x = fadeLevel
            out.volume = outgoingGain * Float(cos(x * .pi / 2)) * sleepFade
            if x >= 1 { finishFade() }
        }
        player.volume = volumeFor(time: t)
    }

    // MARK: Transición

    /// Unos segundos antes del final carga la siguiente en el de reserva y,
    /// cuando quedan los segundos de la transición, la arranca.
    private func crossfadeStep(at t: Double) {
        guard outgoing == nil else { return }
        guard crossfade > 0, playing, !loading, repeatMode != .one, !sleepEnd,
              let index, queue.indices.contains(index + 1), knownDuration > crossfade * 3 else {
            if standbyFor != nil, !playing || crossfade == 0 { dropStandby() }
            return
        }
        let left = knownDuration - t
        let next = queue[index + 1]
        if standbyFor != nil, standbyFor != next.id || standbyVideo != next.video { dropStandby() }
        if left <= crossfade + 15, standbyFor == nil, let video = next.video {
            let item = makeItem(video: video)
            standby.volume = 0
            standby.replaceCurrentItem(with: item)
            standby.pause()
            standbyFor = next.id
            standbyVideo = video
            standbyItem = item
        }
        if left <= crossfade, left > 1, standbyFor == next.id, let item = standbyItem,
           let video = standbyVideo, item.status == .readyToPlay {
            startFade(to: index + 1, video: video, item: item, length: min(left, crossfade))
        }
    }

    /// El de reserva pasa a ser `player` con la siguiente; el otro termina
    /// su canción bajando el volumen.
    private func startFade(to i: Int, video: String, item: AVPlayerItem, length: Double) {
        AudioLog.write("transición a \(i) (\(video)) de \(length) s")
        outgoingGain = normalize ? normalizeGain(loudnessDb: loudnessDb) : 1
        detachObservers()
        let old = player
        player = standby
        standby = old
        outgoing = old
        standbyFor = nil
        standbyVideo = nil
        standbyItem = nil
        fadeFrom = Date()
        fadeLen = max(length, 0.5)
        attachObservers()
        index = i
        error = nil
        position = 0
        pendingSeek = 0
        loudnessDb = nil
        duration = Double(queue[i].song?.durationMs ?? 0) / 1000
        knownDuration = 0
        timeShift = 0
        prefetchTask?.cancel()
        player.volume = 0
        start(video: video, item: queue[i], prepared: item)
    }

    /// Terminó la transición (o se cortó): el que bajaba queda parado.
    private func finishFade() {
        guard let out = outgoing else { return }
        outgoing = nil
        out.pause()
        out.replaceCurrentItem(with: nil)
    }

    private func dropStandby() {
        standbyFor = nil
        standbyVideo = nil
        standbyItem = nil
        if outgoing !== standby { standby.replaceCurrentItem(with: nil) }
    }

    // MARK: Llamadas, Siri, auriculares

    private func observeSession() {
        let center = NotificationCenter.default
        let session = AVAudioSession.sharedInstance()
        sessionObservers.append(center.addObserver(
            forName: AVAudioSession.interruptionNotification, object: session, queue: .main
        ) { [weak self] note in
            let info = note.userInfo
            let type = (info?[AVAudioSessionInterruptionTypeKey] as? UInt)
                .flatMap(AVAudioSession.InterruptionType.init(rawValue:))
            let options = (info?[AVAudioSessionInterruptionOptionKey] as? UInt)
                .map(AVAudioSession.InterruptionOptions.init(rawValue:)) ?? []
            MainActor.assumeIsolated {
                self?.interrupted(type, resume: options.contains(.shouldResume))
            }
        })
        sessionObservers.append(center.addObserver(
            forName: AVAudioSession.routeChangeNotification, object: session, queue: .main
        ) { [weak self] note in
            let reason = (note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt)
                .flatMap(AVAudioSession.RouteChangeReason.init(rawValue:))
            guard reason == .oldDeviceUnavailable else { return }
            // Se desconectaron los auriculares: AVPlayer ya pausó.
            MainActor.assumeIsolated {
                guard let self, self.playing else { return }
                self.finishFade()
                self.player.pause()
                self.playing = false
                self.updateNowPlaying()
                self.saveQueue()
            }
        })
        sessionObservers.append(center.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.saveQueue() }
        })
        sessionObservers.append(center.addObserver(
            forName: UIApplication.willTerminateNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.saveQueue() }
        })
    }

    /// Una llamada, Siri o una alarma cortan la música; al terminar vuelve
    /// sola si sonaba y el sistema dice que se puede.
    private func interrupted(_ type: AVAudioSession.InterruptionType?, resume: Bool) {
        switch type {
        case .some(.began):
            finishFade()
            if playing {
                resumeAfterInterruption = true
                playing = false
                updateNowPlaying()
            }
        case .some(.ended):
            if resumeAfterInterruption, resume, player.currentItem != nil {
                try? AVAudioSession.sharedInstance().setActive(true)
                player.play()
                playing = true
                updateNowPlaying()
            }
            resumeAfterInterruption = false
        default:
            break
        }
    }

    // MARK: Seguir donde quedaste

    private struct SavedSong: Codable {
        var title: String
        var artists: [String]
        var album: String?
        var durationMs: UInt64
        var isrc: String?
        var spotifyId: String?
    }

    private struct SavedItem: Codable {
        var video: String?
        var title: String
        var artist: String
        var playlistId: String?
        var song: SavedSong?
    }

    private struct SavedQueue: Codable {
        var items: [SavedItem]
        var index: Int
        var position: Double
        var from: String
    }

    private static let queueKey = "queue.saved"

    /// Guarda la cola (hasta 500 alrededor de la actual) y el segundo.
    private func saveQueue() {
        lastSave = Date()
        guard let index, queue.indices.contains(index) else {
            UserDefaults.standard.removeObject(forKey: Self.queueKey)
            return
        }
        let lo = max(0, index - 100)
        let hi = min(queue.count, lo + 500)
        let items = queue[lo..<hi].map { item in
            SavedItem(
                video: item.video, title: item.title, artist: item.artist, playlistId: item.playlistId,
                song: item.song.map {
                    SavedSong(title: $0.title, artists: $0.artists, album: $0.album, durationMs: $0.durationMs,
                              isrc: $0.isrc, spotifyId: $0.spotifyId)
                }
            )
        }
        let saved = SavedQueue(items: items, index: index - lo, position: position, from: from)
        if let data = try? JSONEncoder().encode(saved) {
            UserDefaults.standard.set(data, forKey: Self.queueKey)
        }
    }

    /// La cola de la vez anterior, en pausa: al tocar play sigue desde ahí.
    private func restoreQueue() {
        guard let data = UserDefaults.standard.data(forKey: Self.queueKey),
              let saved = try? JSONDecoder().decode(SavedQueue.self, from: data),
              saved.items.indices.contains(saved.index) else { return }
        queue = saved.items.map { item in
            if let s = item.song {
                let song = Song(title: s.title, artists: s.artists, album: s.album, durationMs: s.durationMs,
                                isrc: s.isrc, spotifyId: s.spotifyId)
                return QueueItem(song: song, video: item.video, playlistId: item.playlistId)
            }
            return QueueItem(video: Video(id: item.video ?? "", title: item.title,
                                          channel: item.artist.isEmpty ? nil : item.artist,
                                          durationSecs: nil, views: nil))
        }
        index = saved.index
        position = saved.position
        from = saved.from
        duration = Double(queue[saved.index].song?.durationMs ?? 0) / 1000
        if let playlist = queue[saved.index].playlistId {
            shuffle = UserDefaults.standard.bool(forKey: Self.shuffleKey(playlist))
        }
        updateNowPlaying()
    }

    // MARK: Pantalla bloqueada

    private func setupRemote() {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated { if self?.playing == false { self?.toggle() } }
            return .success
        }
        center.pauseCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated { if self?.playing == true { self?.toggle() } }
            return .success
        }
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated { self?.toggle() }
            return .success
        }
        center.nextTrackCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated { self?.next() }
            return .success
        }
        center.previousTrackCommand.addTarget { [weak self] _ in
            MainActor.assumeIsolated { self?.previous() }
            return .success
        }
        center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            MainActor.assumeIsolated { self?.seek(to: event.positionTime) }
            return .success
        }
    }

    private func updateNowPlaying() {
        guard let item = current else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: item.title,
            MPMediaItemPropertyArtist: item.artist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: position,
            MPNowPlayingInfoPropertyPlaybackRate: playing ? 1.0 : 0.0,
        ]
        if duration > 0 { info[MPMediaItemPropertyPlaybackDuration] = duration }
        if let album = item.song?.album { info[MPMediaItemPropertyAlbumTitle] = album }
        if let video = item.video, artworkFor == video, let artwork {
            info[MPMediaItemPropertyArtwork] = artwork
        } else if let video = item.video, artworkFor != video {
            loadArtwork(video)
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    private func loadArtwork(_ video: String) {
        guard let url = thumbnail(video) else { return }
        artworkFor = video
        artwork = nil
        Task { [weak self] in
            guard let (data, _) = try? await URLSession.shared.data(from: url),
                  let image = UIImage(data: data) else { return }
            guard let self, self.artworkFor == video else { return }
            self.artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            self.updateNowPlaying()
        }
    }
}
