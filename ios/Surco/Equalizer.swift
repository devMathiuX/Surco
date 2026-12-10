import AVFoundation
import MediaToolbox

/// Ecualizador de 10 bandas, el mismo de la PC (crates/player/src/eq.rs) y
/// Android: mismas frecuencias, filtros, ajustes de fábrica y el mismo ajuste
/// guardado (`equalizer` = "1;g1,…,g10"), que viaja con la cuenta.
struct EqSettings: Equatable {
    var enabled = false
    var gains = [Float](repeating: 0, count: eqBands.count)

    /// Si cambia algo el sonido.
    var active: Bool { enabled && gains.contains { abs($0) >= eqFlat } }

    func format() -> String {
        (enabled ? "1" : "0") + ";" + gains.map { String(format: "%.1f", locale: Locale(identifier: "en_US_POSIX"), $0) }
            .joined(separator: ",")
    }

    static func parse(_ s: String?) -> EqSettings? {
        guard let parts = s?.split(separator: ";", maxSplits: 1), parts.count == 2 else { return nil }
        let values = parts[1].split(separator: ",").compactMap { Float($0.trimmingCharacters(in: .whitespaces)) }
        guard values.count == eqBands.count else { return nil }
        return EqSettings(enabled: parts[0] == "1", gains: values.map { min(max($0, -eqMaxGain), eqMaxGain) })
    }
}

/// Frecuencias centrales de las bandas, en Hz.
let eqBands: [Float] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
/// Ganancia máxima de cada banda, en dB (para arriba y para abajo).
let eqMaxGain: Float = 12
private let eqQ: Float = 1.41
private let eqFlat: Float = 0.05

/// Ajustes de fábrica (los de la PC), con la clave de su nombre.
let eqPresets: [(key: String, gains: [Float])] = [
    ("eq_flat", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    ("eq_bass", [6, 5, 4, 2, 0, 0, 0, 0, 0, 0]),
    ("eq_treble", [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]),
    ("eq_vocal", [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1]),
    ("eq_rock", [5, 4, 2, -1, -2, -1, 2, 3, 4, 4]),
    ("eq_pop", [-1, 1, 3, 4, 3, 0, -1, -1, 1, 2]),
    ("eq_electronic", [5, 4, 1, 0, -2, 1, 0, 2, 4, 5]),
    ("eq_acoustic", [3, 2, 1, 1, 2, 2, 3, 3, 2, 1]),
]

func matchingPreset(_ gains: [Float]) -> String? {
    eqPresets.first { p in zip(p.gains, gains).allSatisfy { abs($0 - $1) < eqFlat } }?.key
}

/// El ajuste actual, compartido entre la interfaz y el hilo de audio.
enum Eq {
    private static let lock = NSLock()
    nonisolated(unsafe) private static var current = EqSettings()
    nonisolated(unsafe) private static var counter = 0

    static func set(_ s: EqSettings) {
        lock.lock()
        current = s
        counter += 1
        lock.unlock()
    }

    static func snapshot() -> (EqSettings, Int) {
        lock.lock()
        defer { lock.unlock() }
        return (current, counter)
    }
}

/// Coeficientes de un biquad normalizado (Audio EQ Cookbook).
private struct Coefs {
    var b0: Float, b1: Float, b2: Float, a1: Float, a2: Float
}

private enum Shape { case low, peak, high }

private func coefs(_ shape: Shape, _ freq: Float, _ gainDb: Float, _ rate: Float) -> Coefs {
    let a = powf(10, gainDb / 40)
    let w0 = 2 * Float.pi * freq / rate
    let s = sinf(w0), c = cosf(w0)
    var b0, b1, b2, a0, a1, a2: Float
    switch shape {
    case .peak:
        let alpha = s / (2 * eqQ)
        b0 = 1 + alpha * a; b1 = -2 * c; b2 = 1 - alpha * a
        a0 = 1 + alpha / a; a1 = -2 * c; a2 = 1 - alpha / a
    case .low:
        let k = 2 * sqrtf(a) * (s / 2 * sqrtf(2))
        b0 = a * ((a + 1) - (a - 1) * c + k); b1 = 2 * a * ((a - 1) - (a + 1) * c); b2 = a * ((a + 1) - (a - 1) * c - k)
        a0 = (a + 1) + (a - 1) * c + k; a1 = -2 * ((a - 1) + (a + 1) * c); a2 = (a + 1) + (a - 1) * c - k
    case .high:
        let k = 2 * sqrtf(a) * (s / 2 * sqrtf(2))
        b0 = a * ((a + 1) + (a - 1) * c + k); b1 = -2 * a * ((a - 1) + (a + 1) * c); b2 = a * ((a + 1) + (a - 1) * c - k)
        a0 = (a + 1) - (a - 1) * c + k; a1 = 2 * ((a - 1) - (a + 1) * c); a2 = (a + 1) - (a - 1) * c - k
    }
    return Coefs(b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0)
}

/// Estado del filtro de una canción (vive en el "tap" de audio).
private final class EqState {
    var rate: Float = 44100
    var channels = 2
    var interleaved = false
    var isFloat = true
    var version = -1
    var active = false
    var preamp: Float = 1
    var filters: [Coefs] = []
    /// (z1, z2) por banda y canal.
    var z: [Float] = []

    func configure() {
        let (eq, version) = Eq.snapshot()
        self.version = version
        active = eq.active && isFloat
        preamp = powf(10, -max(eq.gains.max() ?? 0, 0) * 0.7 / 20)
        var list: [Coefs] = []
        if active {
            for (i, freq) in eqBands.enumerated() {
                let g = eq.gains[i]
                if abs(g) < eqFlat || freq >= rate / 2 * 0.95 { continue }
                let shape: Shape = i == 0 ? .low : (i == eqBands.count - 1 ? .high : .peak)
                list.append(coefs(shape, freq, min(max(g, -eqMaxGain), eqMaxGain), rate))
            }
        }
        if list.count != filters.count { z = [Float](repeating: 0, count: list.count * channels * 2) }
        filters = list
    }

    func process(_ buffers: UnsafeMutableAudioBufferListPointer, frames: Int) {
        if version != Eq.snapshot().1 { configure() }
        guard active, !filters.isEmpty, channels > 0 else { return }
        let bands = filters.count
        if z.count != bands * channels * 2 { z = [Float](repeating: 0, count: bands * channels * 2) }
        for (bi, buffer) in buffers.enumerated() {
            guard let data = buffer.mData?.assumingMemoryBound(to: Float.self) else { continue }
            let count = Int(buffer.mDataByteSize) / MemoryLayout<Float>.size
            let stride = interleaved ? Int(buffer.mNumberChannels) : 1
            for n in 0..<count {
                let ch = interleaved ? n % max(stride, 1) : min(bi, channels - 1)
                var x = data[n] * preamp
                for b in 0..<bands {
                    let f = filters[b]
                    let zi = (ch * bands + b) * 2
                    let y = f.b0 * x + z[zi]
                    z[zi] = f.b1 * x - f.a1 * y + z[zi + 1]
                    z[zi + 1] = f.b2 * x - f.a2 * y
                    x = y
                }
                data[n] = min(max(x, -1), 1)
            }
        }
    }
}

private func state(_ tap: MTAudioProcessingTap) -> EqState {
    Unmanaged<EqState>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue()
}

/// "Tap" de audio que aplica el ecualizador a lo que suena en AVPlayer.
func makeEqTap() -> MTAudioProcessingTap? {
    var callbacks = MTAudioProcessingTapCallbacks(
        version: kMTAudioProcessingTapCallbacksVersion_0,
        clientInfo: nil,
        init: { _, _, storageOut in
            storageOut.pointee = Unmanaged.passRetained(EqState()).toOpaque()
        },
        finalize: { tap in
            Unmanaged<EqState>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).release()
        },
        prepare: { tap, _, format in
            let s = state(tap)
            let f = format.pointee
            s.rate = Float(f.mSampleRate)
            s.channels = Int(f.mChannelsPerFrame)
            s.interleaved = f.mFormatFlags & kAudioFormatFlagIsNonInterleaved == 0
            s.isFloat = f.mFormatFlags & kAudioFormatFlagIsFloat != 0 && f.mBitsPerChannel == 32
            s.version = -1
        },
        unprepare: nil,
        process: { tap, frames, _, bufferList, framesOut, flagsOut in
            let status = MTAudioProcessingTapGetSourceAudio(tap, frames, bufferList, flagsOut, nil, framesOut)
            guard status == noErr else { return }
            state(tap).process(UnsafeMutableAudioBufferListPointer(bufferList), frames: Int(framesOut.pointee))
        }
    )
    // El SDK de iOS 26 (Xcode 26) devuelve el tap ya administrado; los
    // anteriores, como Unmanaged.
    #if compiler(>=6.2)
    var tap: MTAudioProcessingTap?
    let err = MTAudioProcessingTapCreate(kCFAllocatorDefault, &callbacks,
                                         kMTAudioProcessingTapCreationFlag_PostEffects, &tap)
    return err == noErr ? tap : nil
    #else
    var tap: Unmanaged<MTAudioProcessingTap>?
    let err = MTAudioProcessingTapCreate(kCFAllocatorDefault, &callbacks,
                                         kMTAudioProcessingTapCreationFlag_PostEffects, &tap)
    return err == noErr ? tap?.takeRetainedValue() : nil
    #endif
}

/// Pone el ecualizador en una canción (si está prendido).
func attachEq(to item: AVPlayerItem) async {
    guard Eq.snapshot().0.active, item.audioMix == nil,
          let track = try? await item.asset.loadTracks(withMediaType: .audio).first,
          let tap = makeEqTap() else { return }
    let params = AVMutableAudioMixInputParameters(track: track)
    params.audioTapProcessor = tap
    let mix = AVMutableAudioMix()
    mix.inputParameters = [params]
    await MainActor.run { item.audioMix = mix }
}
