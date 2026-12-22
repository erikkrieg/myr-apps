import AVFoundation
import Foundation

// A 10 × 5 cell marker in the Kitty raster. Each interior row holds one byte.
struct Marker {
    let x, y, width, height: Int

    func column(_ i: Int) -> Int { x + (2 * i + 1) * width / 20 }
    func row(_ i: Int) -> Int { y + (2 * i + 1) * height / 10 }
}

struct Pixels {
    let data: UnsafePointer<UInt8>
    let width, height, pitch: Int

    func pink(_ x: Int, _ y: Int) -> Bool {
        let p = data + y * pitch + 4 * x
        return Int(p[2]) > Int(p[1]) + 80 && Int(p[0]) > Int(p[1]) + 65
    }

    func read(_ marker: Marker) -> UInt16? {
        guard marker.x + marker.width <= width, marker.y + marker.height <= height,
              pink(marker.column(0), marker.row(2)), pink(marker.column(9), marker.row(2)),
              pink(marker.column(4), marker.row(0)), pink(marker.column(4), marker.row(4))
        else { return nil }
        var bytes = [UInt8](repeating: 0, count: 3)
        for row in 0..<3 {
            for bit in 0..<8 {
                let offset = marker.row(row + 1) * pitch + marker.column(bit + 1) * 4
                let green = data[offset + 1]
                if green > 160 {
                    bytes[row] |= 1 << bit
                } else if green > 95 {
                    return nil
                }
            }
        }
        guard bytes[0] ^ bytes[1] ^ 0xa5 == bytes[2] else { return nil }
        return UInt16(bytes[0]) | UInt16(bytes[1]) << 8
    }

    func locate() -> Marker? {
        for y in stride(from: 0, to: height, by: 2) {
            var x = 0
            while x < width {
                guard pink(x, y) else { x += 2; continue }
                let left = x > 0 && pink(x - 1, y) ? x - 1 : x
                while x < width && pink(x, y) { x += 1 }
                let span = x - left
                guard span >= 20 else { continue }
                let side = left + span / 20
                var top = y, end = y + 1
                while top > 0 && pink(side, top - 1) { top -= 1 }
                while end < height && pink(side, end) { end += 1 }
                let rows = end - top
                guard rows >= 10, rows < span, span <= 3 * rows else { continue }
                let marker = Marker(x: left, y: top, width: span, height: rows)
                if read(marker) != nil { return marker }
            }
        }
        return nil
    }
}

struct Recording {
    var location: Marker?
    var samples = 0, decoded = 0, distinct = 0, unseen = 0
    var previous: UInt16?
    var lastWasMarked = false
    var firstSample = 0, lastSample = 0
    var start = 0.0, end = 0.0, change = 0.0, longest = 0.0

    mutating func observe(_ sample: CMSampleBuffer) throws {
        samples += 1
        let time = sample.presentationTimeStamp.seconds
        if lastWasMarked { end = time }
        lastWasMarked = false
        guard let buffer = sample.imageBuffer,
              CVPixelBufferLockBaseAddress(buffer, .readOnly) == kCVReturnSuccess
        else { return }
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let data = CVPixelBufferGetBaseAddress(buffer) else { return }
        let pixels = Pixels(data: data.assumingMemoryBound(to: UInt8.self),
                            width: CVPixelBufferGetWidth(buffer), height: CVPixelBufferGetHeight(buffer),
                            pitch: CVPixelBufferGetBytesPerRow(buffer))
        var value = location.flatMap(pixels.read)
        if value == nil {
            location = pixels.locate()
            value = location.flatMap(pixels.read)
        }
        guard let id = value else { return }
        if let previous {
            let advance = Int(id &- previous)
            guard advance < 32768 else {
                throw Failure("Frame counter moved backwards. Use one continuous run.")
            }
            if advance > 0 {
                unseen += advance - 1
                distinct += 1
                longest = max(longest, time - change)
                change = time
            }
        } else {
            firstSample = samples
            start = time
            change = time
            distinct = 1
        }
        self.previous = id
        decoded += 1
        lastSample = samples
        lastWasMarked = true
    }

    func report(trackEnd: Double) throws {
        // Decoded samples can lack durations. The last image lasts until the next
        // timestamp, or the track boundary when the marker stays visible.
        let stop = lastWasMarked ? trackEnd : end
        let seconds = stop - start
        guard decoded > 1, seconds.isFinite, seconds > 0 else {
            throw Failure("No usable frame sequence. Record the pink --frame-marker at its original size.")
        }
        let count = lastSample - firstSample + 1
        let hold = max(longest, stop - change)
        if distinct == 1 {
            print(String(format: "No frame changes in %.3f s.", seconds))
        } else {
            print(String(format: "Observed %.2f fps   %d distinct images in %.3f s   longest interval %.1f ms",
                         Double(distinct) / seconds, distinct, seconds, hold * 1000))
        }
        print(String(format: "Recording averaged %.2f samples/s over the marked interval.", Double(count) / seconds))
        print("Decoded \(decoded)/\(count) video samples in that interval. Unseen frame IDs: \(unseen).")
        if decoded < count {
            print("Warning: the marker was unreadable during part of this interval. Keep it visible and stationary.")
        }
        print("This estimate is limited by the recording. Missing IDs can come from either Rex or the recorder.")
    }
}

struct Failure: Error {
    let message: String
    init(_ message: String) { self.message = message }
}

func analyze(_ path: String) async throws {
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    guard let track = try await asset.loadTracks(withMediaType: .video).first else {
        throw Failure("The file has no video track.")
    }
    let reader = try AVAssetReader(asset: asset)
    let output = AVAssetReaderTrackOutput(track: track, outputSettings: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA
    ])
    output.alwaysCopiesSampleData = false
    reader.add(output)
    guard reader.startReading() else { throw reader.error ?? Failure("Could not read the recording.") }
    var recording = Recording()
    while let sample = output.copyNextSampleBuffer() {
        try recording.observe(sample)
    }
    guard reader.status == .completed else { throw reader.error ?? Failure("Incomplete recording.") }
    let range = try await track.load(.timeRange)
    try recording.report(trackEnd: range.end.seconds)
}

do {
    guard CommandLine.arguments.count == 2 else {
        throw Failure("Usage: swift tools/visible-fps.swift recording.mov")
    }
    try await analyze(CommandLine.arguments[1])
} catch {
    let message = (error as? Failure)?.message ?? error.localizedDescription
    FileHandle.standardError.write(Data("visible-fps: \(message)\n".utf8))
    exit(1)
}
