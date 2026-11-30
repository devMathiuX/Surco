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

    var current: QueueItem? { index.flatMap { queue.indices.contains($0) ? queue[$0] : nil } }

    @ObservationIgnored private let core: Core
    @ObservationIgnored private let loader: AudioLoader
    @ObservationIgnored private let player = AVPlayer()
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
    @ObservationIgnored private var prefetchTask: Task<Void, Never>?
    @ObservationIgnored private var artworkFor: String?
    @ObservationIgnored private var artwork: MPMediaItemArtwork?

    init(core: Core) {
        self.core = core
        loader = AudioLoader(core: core)
        player.automaticallyWaitsToMinimizeStalling = true
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.5, preferredTimescale: 600), queue: .main
        ) { [weak self] time in
            MainActor.assumeIsolated { self?.tick(time) }
        }
        repeatMode = RepeatMode(rawValue: UserDefaults.standard.string(forKey: "repeat") ?? "") ?? .off
        setupRemote()
        Task { await core.warmUp() }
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
        guard current != nil else { return }
        if playing { player.pause() } else { player.play() }
        playing.toggle()
        updateNowPlaying()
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
        player.seek(to: CMTime(seconds: seconds, preferredTimescale: 600))
        updateNowPlaying()
    }

    func jump(to item: QueueItem) {
        if let i = queue.firstIndex(of: item) { load(i) }
    }

    // MARK: Carga

    private func load(_ i: Int) {
        guard queue.indices.contains(i) else { return }
        index = i
        loading = true
        error = nil
        position = 0
        duration = Double(queue[i].song?.durationMs ?? 0) / 1000
        knownDuration = 0
        prefetchTask?.cancel()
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

    private func start(video: String, item: QueueItem) {
        AudioLoader.lastError = nil
        let asset = AVURLAsset(url: AudioLoader.url(video: video))
        asset.resourceLoader.setDelegate(loader, queue: loader.queue)
        let playerItem = AVPlayerItem(asset: asset)
        statusObserver = playerItem.observe(\.status) { [weak self] observed, _ in
            let failed = observed.status == .failed
            let message = AudioLoader.lastError ?? observed.error.map { "\($0)" }
            Task { @MainActor in
                guard let self else { return }
                if failed { self.error = message ?? "No se pudo reproducir" }
                self.loading = false
            }
        }
        if let endObserver { NotificationCenter.default.removeObserver(endObserver) }
        endObserver = NotificationCenter.default.addObserver(
            forName: AVPlayerItem.didPlayToEndTimeNotification, object: playerItem, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                if self.repeatMode == .one { self.seek(to: 0); self.player.play() } else { self.next() }
            }
        }
        try? AVAudioSession.sharedInstance().setActive(true)
        player.replaceCurrentItem(with: playerItem)
        player.play()
        Task { await attachEq(to: playerItem) }
        // La duración de YouTube corta la canción donde termina el audio.
        Task { [weak self] in
            guard let self,
                  let secs = try? await self.core.stream(videoId: video, refresh: false).durationSecs,
                  secs > 0, self.player.currentItem === playerItem else { return }
            let real = Double(secs) + 1
            self.knownDuration = real
            self.duration = real
            playerItem.forwardPlaybackEndTime = CMTime(seconds: real, preferredTimescale: 600)
            self.updateNowPlaying()
        }
        playing = true
        played.insert(video)
        playedTitles.append(item.title)
        try? core.recordPlay(song: item.historySong, playlistId: item.playlistId, youtubeId: video)
        updateNowPlaying()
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
        position = time.seconds.isFinite ? time.seconds : 0
        let total = item.duration.seconds
        if knownDuration > 0 {
            duration = total.isFinite && total > 0 ? min(total, knownDuration) : knownDuration
        } else if total.isFinite, total > 0 {
            duration = total
        }
        if loading, item.status == .readyToPlay, player.timeControlStatus == .playing {
            loading = false
            updateNowPlaying()
        }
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
