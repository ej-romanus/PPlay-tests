import AVFoundation
import CoreVideo
import Foundation
import Testing
@testable import PPlay

/// End-to-end tests for PPlay's native HDR frame collector (port of frames.py).
@Suite(.serialized) struct HDRFramesTests {

    /// Synthesizes a 24-second MP4 with 24 distinct high-contrast patterned scenes so temporal alignment & black-bar cropping are exercised end-to-end.
    /// - Parameter isDeep: 10 bits, which HDR always has.
    /// - Parameter dark: scenes that are black.
    private func makeClip(hdr: Bool, introSeconds: Int, barHeight: Int, isDeep: Bool = false, dark: Range<Int> = 0..<0) async throws -> URL {
        let isDeep = isDeep || hdr
        let width = 640, height = 360
        let url = FileManager.default.temporaryDirectory.appending(path: "hdrframes-\(hdr ? "hdr" : "sdr")-\(UUID().uuidString).mp4")
        let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)

        let colorProps: [String: Any] = hdr ? [
            AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_2020,
            AVVideoTransferFunctionKey: AVVideoTransferFunction_SMPTE_ST_2084_PQ,
            AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_2020,
        ] : [
            AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
            AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
            AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
        ]

        var compression: [String: Any] = [AVVideoMaxKeyFrameIntervalKey: 1]
        if isDeep {
            compression[AVVideoProfileLevelKey] = "HEVC_Main10_AutoLevel"
        }

        let settings: [String: Any] = [
            AVVideoCodecKey: isDeep ? AVVideoCodecType.hevc : AVVideoCodecType.h264,
            AVVideoWidthKey: width,
            AVVideoHeightKey: height,
            AVVideoColorPropertiesKey: colorProps,
            AVVideoCompressionPropertiesKey: compression,
        ]
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        let pixFmt = isDeep ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: pixFmt,
            kCVPixelBufferWidthKey as String: width,
            kCVPixelBufferHeightKey as String: height,
        ])

        writer.add(input)
        try #require(writer.startWriting())
        writer.startSession(atSourceTime: .zero)

        let totalSeconds = introSeconds + 24
        let fps = 2
        for frameIdx in 0..<(totalSeconds * fps) {
            let sec = frameIdx / fps
            let scene = sec - introSeconds
            var pb: CVPixelBuffer?
            CVPixelBufferCreate(nil, width, height, pixFmt, nil, &pb)
            let buffer = try #require(pb)
            CVPixelBufferLockBaseAddress(buffer, [])
            defer { CVPixelBufferUnlockBaseAddress(buffer, []) }

            let yBase = try #require(CVPixelBufferGetBaseAddressOfPlane(buffer, 0))
            let yStride = CVPixelBufferGetBytesPerRowOfPlane(buffer, 0)
            let uvBase = try #require(CVPixelBufferGetBaseAddressOfPlane(buffer, 1))
            let uvStride = CVPixelBufferGetBytesPerRowOfPlane(buffer, 1)

            // Deterministic 8x16 scene pattern (dark intro if scene < 0).
            var grid = [[Int]](repeating: [Int](repeating: 16, count: 16), count: 8)
            if dark.contains(scene) {
                // It stays black.
            } else if scene >= 0 {
                grid = Self.pattern(scene)
            } else {
                // Distinct intro pattern so offset voting must ignore the intro and lock onto the main film.
                for r in 0..<8 { for c in 0..<16 { grid[r][c] = ((r + c + sec) % 2 == 0) ? 50 : 140 } }
            }

            let activeH = max(1, height - 2 * barHeight)
            if isDeep {
                // 10-bit bi-planar: 16-bit big/little? CoreVideo p010le stores 10 bits in the TOP bits (shifted left by 6).
                for y in 0..<height {
                    let row = yBase.advanced(by: y * yStride).assumingMemoryBound(to: UInt16.self)
                    let inBar = y < barHeight || y >= height - barHeight
                    let gr = inBar ? 0 : min(7, (y - barHeight) * 8 / activeH)
                    for x in 0..<width {
                        let val8 = inBar ? 16 : grid[gr][min(15, x * 16 / width)]
                        let v10 = UInt16(min(940, max(64, val8 * 4)))
                        row[x] = v10 << 6
                    }
                }
                for y in 0..<(height / 2) {
                    let row = uvBase.advanced(by: y * uvStride).assumingMemoryBound(to: UInt16.self)
                    for x in 0..<(width / 2) {
                        row[x * 2] = UInt16(512) << 6
                        row[x * 2 + 1] = UInt16(512) << 6
                    }
                }
            } else {
                for y in 0..<height {
                    let row = yBase.advanced(by: y * yStride).assumingMemoryBound(to: UInt8.self)
                    let inBar = y < barHeight || y >= height - barHeight
                    let gr = inBar ? 0 : min(7, (y - barHeight) * 8 / activeH)
                    for x in 0..<width {
                        let val8 = inBar ? 16 : grid[gr][min(15, x * 16 / width)]
                        row[x] = UInt8(val8)
                    }
                }
                for y in 0..<(height / 2) {
                    let row = uvBase.advanced(by: y * uvStride).assumingMemoryBound(to: UInt8.self)
                    for x in 0..<(width / 2) {
                        row[x * 2] = 128
                        row[x * 2 + 1] = 128
                    }
                }
            }

            while !input.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            try #require(adaptor.append(buffer, withPresentationTime: CMTime(value: CMTimeValue(frameIdx), timescale: CMTimeScale(fps))))
        }

        input.markAsFinished()
        await writer.finishWriting()
        try #require(writer.status == .completed, "\(String(describing: writer.error))")
        return url
    }

    /// How light each of the 8 x 16 fields of a scene is.
    private static func pattern(_ scene: Int) -> [[Int]] {
        var grid = [[Int]](repeating: [Int](repeating: 16, count: 16), count: 8)
        var state = UInt32(truncatingIfNeeded: (scene + 1) &* 2_654_435_761 &+ 17)
        for r in 0..<8 {
            for c in 0..<16 {
                state = state &* 1_664_525 &+ 1_013_904_223
                grid[r][c] = 28 + Int((state >> 16) % 196)
            }
        }
        return grid
    }

    @Test func alignsOffsetAndWritesValidNPZ() async throws {
        // Ordinary copy has 40px black bars and 0s intro; HDR10 copy has 0px bars? Wait: matching aspect ratio (both 40px bars) with +3s HDR intro!
        let sdrURL = try await makeClip(hdr: false, introSeconds: 0, barHeight: 40)
        let hdrURL = try await makeClip(hdr: true, introSeconds: 3, barHeight: 40)
        let outDir = FileManager.default.temporaryDirectory.appending(path: "hdrframes-out-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: sdrURL)
            try? FileManager.default.removeItem(at: hdrURL)
            try? FileManager.default.removeItem(at: outDir)
        }

        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        runner.minimumPairs = 8
        runner.maximumPairs = 24

        // Pass HDR first and SDR second to verify auto-swap as well.
        let srcA = PPHDRFrameSource(url: hdrURL, headers: [:], trustsServer: false)
        let srcB = PPHDRFrameSource(url: sdrURL, headers: [:], trustsServer: false)
        var stages: [PPHDRFrameStage] = []
        let summary = try runner.collectOrdinary(srcA, hdr: srcB, name: "Sol Levante (Test)", outputDir: outDir, drawn: true, progress: { stage, _, _ in
            if stages.last != stage { stages.append(stage) }
        })

        #expect(summary.film == "sol-levante-test")
        #expect(summary.pairs >= 8)
        #expect(summary.meanLike >= 0.95)
        #expect(summary.drawn == true)
        #expect(summary.bytes > 1000)
        #expect(stages.contains(.matching))
        #expect(stages.contains(.saving))

        let npzFile = outDir.appending(path: "sol-levante-test.npz")
        #expect(FileManager.default.fileExists(atPath: npzFile.path))

        let inspected = try #require(PPHDRFrames.inspectFile(npzFile))
        #expect(inspected.film == "sol-levante-test")
        #expect(inspected.pairs == summary.pairs)
        #expect(inspected.drawn == true)
        #expect(abs(inspected.meanLike - summary.meanLike) < 1e-4)
    }

    @Test func rejectsTwoSDRCopies() async throws {
        let sdrURL = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        let outDir = FileManager.default.temporaryDirectory.appending(path: "hdrframes-err-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: sdrURL)
            try? FileManager.default.removeItem(at: outDir)
        }
        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        let src = PPHDRFrameSource(url: sdrURL, headers: [:], trustsServer: false)
        #expect(throws: (any Error).self) {
            _ = try runner.collectOrdinary(src, hdr: src, name: "Bad", outputDir: outDir, drawn: false, progress: nil)
        }
    }

    @Test func framesOfAnEarlierVersionMoveAlong() throws {
        let files = FileManager.default, root = files.temporaryDirectory.appending(path: UUID().uuidString)
        let old = root.appending(path: "old"), new = root.appending(path: "Documents/new")
        defer { try? files.removeItem(at: root) }
        try files.createDirectory(at: old, withIntermediateDirectories: true)
        try files.createDirectory(at: new, withIntermediateDirectories: true)
        for (folder, name) in [(old, "a"), (old, "b"), (new, "b")] { try Data("\(folder.lastPathComponent) \(name)".utf8).write(to: folder.appending(path: "\(name).npz")) }
        HDRFrameCollector.move(from: old, to: new)
        #expect(try files.contentsOfDirectory(atPath: new.path).sorted() == ["a.npz", "b.npz"])
        #expect(try String(contentsOf: new.appending(path: "b.npz"), encoding: .utf8) == "new b")
        #expect(files.fileExists(atPath: old.appending(path: "b.npz").path))
    }

    @Test func stopBeforeItBeginsIsKept() throws {
        let runner = PPHDRFrames()
        runner.cancel()
        let missing = PPHDRFrameSource(url: URL(filePath: "/missing.mp4"), headers: [:], trustsServer: false)
        do {
            _ = try runner.collectOrdinary(missing, hdr: missing, name: "Stopped", outputDir: .temporaryDirectory, drawn: false, progress: nil)
            Issue.record("It went on")
        } catch { #expect((error as NSError).code == 2) }
    }

    @Test @MainActor func framesLeaveTheScreenOnForAFilm() {
        let before = Device.atWork
        Device.stayAwake(true)
        Device.stayAwake(true, for: .frames)
        Device.stayAwake(false, for: .frames)
        #expect(Device.atWork.contains(.film))
        if !before.contains(.film) { Device.stayAwake(false) }
        #expect(Device.atWork == before)
    }

    /// Minimal HTTP/1.1 byte-range server for verifying zero-download streaming extraction & measuring request/byte efficiency.
    private final class RangeServer: @unchecked Sendable {
        let port: UInt16
        private let listenFD: Int32
        private let files: [String: Data]
        private let latencyMs: Int
        /// How many requests are answered before every other one is refused.
        private let answers: Int
        private let queue = DispatchQueue(label: "test.rangeserver", attributes: .concurrent)
        private let statsLock = NSLock()
        private var stopped = false
        private var _requestCount = 0
        private var _connectionCount = 0
        private var _bytesSent: Int64 = 0
        private var _refusedCount = 0

        var refusedCount: Int { statsLock.lock(); defer { statsLock.unlock() }; return _refusedCount }
        var requestCount: Int { statsLock.lock(); defer { statsLock.unlock() }; return _requestCount }
        var connectionCount: Int { statsLock.lock(); defer { statsLock.unlock() }; return _connectionCount }
        var bytesSent: Int64 { statsLock.lock(); defer { statsLock.unlock() }; return _bytesSent }

        init(files: [String: Data], latencyMs: Int = 0, answers: Int = .max) throws {
            self.answers = answers
            self.files = files
            self.latencyMs = latencyMs
            let fd = socket(AF_INET, SOCK_STREAM, 0)
            try #require(fd >= 0)
            var yes: Int32 = 1
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
            var addr = sockaddr_in()
            addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
            addr.sin_family = sa_family_t(AF_INET)
            addr.sin_port = 0
            addr.sin_addr.s_addr = inet_addr("127.0.0.1")
            let bound = withUnsafePointer(to: &addr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
            }
            try #require(bound == 0)
            try #require(listen(fd, 16) == 0)
            var boundAddr = sockaddr_in()
            var len = socklen_t(MemoryLayout<sockaddr_in>.size)
            _ = withUnsafeMutablePointer(to: &boundAddr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(fd, $0, &len) }
            }
            self.listenFD = fd
            self.port = UInt16(bigEndian: boundAddr.sin_port)
            queue.async { [weak self] in self?.acceptLoop() }
        }

        func stop() {
            stopped = true
            shutdown(listenFD, SHUT_RDWR)
            close(listenFD)
        }

        private func acceptLoop() {
            while !stopped {
                let client = accept(listenFD, nil, nil)
                if client < 0 { break }
                statsLock.lock(); _connectionCount += 1; statsLock.unlock()
                queue.async { [weak self] in self?.handle(client) }
            }
        }

        private func handle(_ fd: Int32) {
            defer { close(fd) }
            var buf = [UInt8](repeating: 0, count: 4096)
            while !stopped {
                var req = Data()
                while true {
                    let n = recv(fd, &buf, buf.count, 0)
                    if n <= 0 { return }
                    req.append(contentsOf: buf[0..<n])
                    if req.range(of: Data("\r\n\r\n".utf8)) != nil { break }
                    if req.count > 65536 { return }
                }
                guard let text = String(data: req, encoding: .utf8) else { return }
                let lines = text.components(separatedBy: "\r\n")
                let parts = lines.first?.split(separator: " ") ?? []
                guard parts.count >= 2 else { return }
                let path = String(parts[1])
                guard let data = files[path] else {
                    let resp = Data("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8)
                    _ = resp.withUnsafeBytes { send(fd, $0.baseAddress, $0.count, 0) }
                    return
                }
                var start = 0, end = data.count - 1, isRange = false
                for line in lines.dropFirst() where line.lowercased().hasPrefix("range:") {
                    if let eq = line.range(of: "bytes=") {
                        let spec = line[eq.upperBound...].trimmingCharacters(in: .whitespaces)
                        let bounds = spec.split(separator: "-", omittingEmptySubsequences: false)
                        if bounds.count == 2, let s = Int(bounds[0]) {
                            start = max(0, min(s, data.count - 1))
                            end = Int(bounds[1]).map { min($0, data.count - 1) } ?? (data.count - 1)
                            isRange = true
                        }
                    }
                }
                let slice = data[start...end]
                if latencyMs > 0 { usleep(useconds_t(latencyMs * 1000)) }
                statsLock.lock()
                _requestCount += 1
                let refused = _requestCount > answers
                if refused { _refusedCount += 1 } else { _bytesSent += Int64(slice.count) }
                statsLock.unlock()
                if refused {
                    guard sendAll(fd, Data("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n".utf8)) else { return }
                    continue
                }
                let header: String = if isRange {
                    "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes \(start)-\(end)/\(data.count)\r\nContent-Length: \(slice.count)\r\nConnection: keep-alive\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: \(slice.count)\r\nConnection: keep-alive\r\n\r\n"
                }
                guard sendAll(fd, Data(header.utf8)), sendAll(fd, Data(slice)) else { return }
            }
        }

        private func sendAll(_ fd: Int32, _ data: Data) -> Bool {
            data.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return true }
                var sent = 0
                while sent < raw.count {
                    let n = send(fd, base.advanced(by: sent), raw.count - sent, 0)
                    if n <= 0 { return false }
                    sent += n
                }
                return true
            }
        }
    }

    @Test func streamsOverHTTPRangeRequests() async throws {
        let sdrURL = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        let hdrURL = try await makeClip(hdr: true, introSeconds: 2, barHeight: 0)
        let outDir = FileManager.default.temporaryDirectory.appending(path: "hdrframes-http-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: sdrURL)
            try? FileManager.default.removeItem(at: hdrURL)
            try? FileManager.default.removeItem(at: outDir)
        }
        let sdrData = try Data(contentsOf: sdrURL)
        let hdrData = try Data(contentsOf: hdrURL)
        let server = try RangeServer(files: [
            "/sdr.mp4": sdrData,
            "/hdr.mp4": hdrData,
        ], latencyMs: 35)
        defer { server.stop() }

        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        runner.minimumPairs = 8
        runner.maximumPairs = 20

        let start = ContinuousClock.now
        let srcA = PPHDRFrameSource(url: URL(string: "http://127.0.0.1:\(server.port)/sdr.mp4")!, headers: ["X-Test": "1"], trustsServer: false)
        let srcB = PPHDRFrameSource(url: URL(string: "http://127.0.0.1:\(server.port)/hdr.mp4")!, headers: [:], trustsServer: false)
        let summary = try runner.collectOrdinary(srcA, hdr: srcB, name: "Streamed Film", outputDir: outDir, drawn: false, progress: nil)
        let elapsed = start.duration(to: .now)
        let secs = Double(elapsed.components.seconds) + Double(elapsed.components.attoseconds) * 1e-18

        print("[BENCH] streamed 24s clip @ 35ms RTT: \(String(format: "%.2f", secs))s | pairs=\(summary.pairs) | like=\(String(format: "%.3f", summary.meanLike)) | reqs=\(server.requestCount) | conns=\(server.connectionCount) | sent=\(server.bytesSent / 1024)KB")

        #expect(summary.film == "streamed-film")
        #expect(summary.pairs >= 8)
        #expect(summary.meanLike >= 0.95)
        #expect(summary.drawn == false)
        // Bounded-range NSURLSession pool must reuse TCP connections (conns << reqs) and finish fast even at 35ms RTT!
        #expect(server.connectionCount <= max(6, server.requestCount / 2))
        #expect(secs < 10.0)
    }

    @Test func attributesFailureToFailingSideForFallback() async throws {
        let sdrURL = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        let hdrURL = try await makeClip(hdr: true, introSeconds: 0, barHeight: 0)
        let missingURL = FileManager.default.temporaryDirectory.appending(path: "missing-\(UUID().uuidString).mp4")
        let outDir = FileManager.default.temporaryDirectory.appending(path: "hdrframes-side-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: sdrURL)
            try? FileManager.default.removeItem(at: hdrURL)
            try? FileManager.default.removeItem(at: outDir)
        }
        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        let sdrSrc = PPHDRFrameSource(url: sdrURL, headers: [:], trustsServer: false)
        let hdrSrc = PPHDRFrameSource(url: hdrURL, headers: [:], trustsServer: false)
        let missingSrc = PPHDRFrameSource(url: missingURL, headers: [:], trustsServer: false)

        do {
            _ = try runner.collectOrdinary(missingSrc, hdr: hdrSrc, name: "MissOrd", outputDir: outDir, drawn: false, progress: nil)
            Issue.record("Expected ordinary failure")
        } catch {
            #expect((error as NSError).userInfo[PPHDRFramesFailedSideKey] as? String == "ordinary")
        }

        do {
            _ = try runner.collectOrdinary(sdrSrc, hdr: missingSrc, name: "MissHDR", outputDir: outDir, drawn: false, progress: nil)
            Issue.record("Expected HDR failure")
        } catch {
            #expect((error as NSError).userInfo[PPHDRFramesFailedSideKey] as? String == "hdr")
        }

        do {
            _ = try runner.collectOrdinary(sdrSrc, hdr: sdrSrc, name: "BothSDR", outputDir: outDir, drawn: false, progress: nil)
            Issue.record("Expected non-HDR failure")
        } catch {
            #expect((error as NSError).userInfo[PPHDRFramesFailedSideKey] as? String == "hdr")
        }
    }

    // MARK: Single pictures

    /// One array of an .npz: its header's text, and the values behind it.
    private struct Kept {
        var header: String
        var bytes: [UInt8]

        func number(_ place: Int) -> Int { Int(bytes[place * 2]) + 256 * Int(bytes[place * 2 + 1]) }
        var floats: [Float] {
            bytes.withUnsafeBytes { raw in (0..<(raw.count / 4)).map { raw.loadUnaligned(fromByteOffset: $0 * 4, as: Float.self) } }
        }
        var text: String { String(decoding: stride(from: 0, to: bytes.count, by: 4).map { bytes[$0] }, as: UTF8.self) }
    }

    private func read(_ npz: URL) throws -> [String: Kept] {
        let zip = try [UInt8](Data(contentsOf: npz))
        func number(_ at: Int, _ count: Int) -> Int { (0..<count).reduce(0) { $0 | Int(zip[at + $1]) << (8 * $1) } }
        let end = zip.count - 22
        try #require(end > 0 && number(end, 4) == 0x06054b50)
        var found: [String: Kept] = [:], entry = number(end + 16, 4)
        for _ in 0..<number(end + 10, 2) {
            let size = number(entry + 20, 4), length = number(entry + 28, 2), local = number(entry + 42, 4)
            let name = String(decoding: zip[(entry + 46)..<(entry + 46 + length)], as: UTF8.self)
            let body = Data(zip[(local + 30 + length)..<(local + 30 + length + size)])
            // What Apple calls zlib is the bare form that a zip has.
            let isPacked = number(entry + 10, 2) == 8
            let npy = try [UInt8](isPacked ? (body as NSData).decompressed(using: .zlib) as Data : body)
            let start = 10 + Int(npy[8]) + (Int(npy[9]) << 8)
            found[name] = Kept(header: String(decoding: npy[10..<start], as: UTF8.self), bytes: Array(npy[start...]))
            entry += 46 + length
        }
        return found
    }

    private func picturesRunner() -> PPHDRFrames {
        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        runner.minimumWidth = 600
        return runner
    }

    @Test(arguments: [false, true]) func picturesAreKeptAsTheyAre(isDeep: Bool) async throws {
        let clip = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0, isDeep: isDeep)
        let folder = FileManager.default.temporaryDirectory.appending(path: "pictures-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: clip)
            try? FileManager.default.removeItem(at: folder)
        }
        let server = try RangeServer(files: ["/clip.mp4": try Data(contentsOf: clip)], latencyMs: 5)
        defer { server.stop() }
        let source = PPHDRFrameSource(url: URL(string: "http://127.0.0.1:\(server.port)/clip.mp4")!, headers: [:], trustsServer: false)
        let summary = try picturesRunner().collectPictures(source, name: "Dust Choir S1 E2 tt1:1:2", outputDir: folder, progress: nil)
        #expect(summary.film == "dust-choir-s1-e2-tt1-1-2")
        #expect(summary.pairs == 24)
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path) == ["dust-choir-s1-e2-tt1-1-2.npz"])

        let kept = try read(folder.appending(path: "dust-choir-s1-e2-tt1-1-2.npz"))
        let times = try #require(kept["t.npy"]).floats
        #expect(kept.count == 24 * 2 + 5)
        #expect(kept["bits.npy"]?.bytes.first == (isDeep ? 10 : 8))
        #expect(kept["full.npy"]?.bytes == [0])
        #expect(kept["matrix.npy"]?.bytes.first == 1)
        #expect(kept["film.npy"]?.text == "dust-choir-s1-e2-tt1-1-2")
        #expect(times.count == 24 && Set(times).count == 24)
        #expect((times.min() ?? 9) < 2 && (times.max() ?? 0) > 21)
        for (place, time) in times.enumerated() {
            let y = try #require(kept[String(format: "y%02d.npy", place)]), c = try #require(kept[String(format: "c%02d.npy", place)])
            let kind = isDeep ? "<u2" : "|u1", size = isDeep ? 2 : 1
            #expect(y.header.contains("'\(kind)'") && y.header.contains("(360, 640)"))
            #expect(c.header.contains("'\(kind)'") && c.header.contains("(180, 320, 2)"))
            try #require(y.bytes.count == 640 * 360 * size && c.bytes.count == 320 * 180 * 2 * size)
            // The middle of each field, where the encoder changes least.
            let pattern = Self.pattern(Int(time + 0.01))
            var off = 0
            for r in 0..<8 {
                for column in 0..<16 {
                    let at = (r * 45 + 22) * 640 + column * 40 + 20
                    let light: Int = isDeep ? y.number(at) / 4 : Int(y.bytes[at])
                    off = max(off, abs(light - pattern[r][column]))
                }
            }
            #expect(off <= 8, "picture \(place) at \(time) s")
            let middle = (90 * 320 + 160) * 2
            let blue: Int = isDeep ? c.number(middle) / 4 : Int(c.bytes[middle])
            #expect(abs(blue - 128) <= 3)
        }
    }

    @Test func blackPicturesAreLeftOut() async throws {
        let clip = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0, dark: 6..<10)
        let folder = FileManager.default.temporaryDirectory.appending(path: "pictures-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: clip)
            try? FileManager.default.removeItem(at: folder)
        }
        let source = PPHDRFrameSource(url: clip, headers: [:], trustsServer: false)
        let summary = try picturesRunner().collectPictures(source, name: "Fades", outputDir: folder, progress: nil)
        #expect((12..<24).contains(summary.pairs))
        let times = try #require(try read(folder.appending(path: "fades.npz"))["t.npy"]).floats
        #expect(times.count == summary.pairs && !times.contains { $0 > 6.01 && $0 < 9.99 })
        // Too few of them are no film, and nothing stays.
        let strict = picturesRunner()
        strict.minimumPictures = 24
        #expect(throws: (any Error).self) { _ = try strict.collectPictures(source, name: "Too few", outputDir: folder, progress: nil) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path) == ["fades.npz"])
    }

    @Test func stoppingPicturesLeavesNoFile() async throws {
        let clip = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        let folder = FileManager.default.temporaryDirectory.appending(path: "pictures-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: clip)
            try? FileManager.default.removeItem(at: folder)
        }
        let runner = picturesRunner()
        do {
            _ = try runner.collectPictures(PPHDRFrameSource(url: clip, headers: [:], trustsServer: false), name: "Stopped", outputDir: folder) { _, _, pictures in
                if pictures >= 2 { runner.cancel() }
            }
            Issue.record("It went on")
        } catch { #expect((error as NSError).code == 2) }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).isEmpty)
    }

    @Test func picturesNeedAnOrdinary1080pCopy() async throws {
        let hdr = try await makeClip(hdr: true, introSeconds: 0, barHeight: 0), small = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        defer { for file in [hdr, small] { try? FileManager.default.removeItem(at: file) } }
        let strict = picturesRunner()
        strict.minimumWidth = PPHDRFrames().minimumWidth
        for (runner, clip) in [(picturesRunner(), hdr), (strict, small)] {
            do {
                _ = try runner.collectPictures(PPHDRFrameSource(url: clip, headers: [:], trustsServer: false), name: "Wrong", outputDir: .temporaryDirectory, progress: nil)
                Issue.record("It took it")
            } catch {
                #expect((error as NSError).code == 3)
                #expect((error as NSError).userInfo[PPHDRFramesFailedSideKey] as? String == "ordinary")
            }
        }
    }

    @Test @MainActor func twoEpisodesOfASeriesWaitInTheQueue() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let collector = HDRFrameCollector(folder: folder)
        let core = Core(folder: folder, network: CoreNetwork { _, _ in })
        let episodes = (1...3).map { (number: Int) in Episode(id: "tt1:1:\(number)", title: "", season: 1, episode: number, watched: false, upcoming: false) }
        #expect(collector.picturesFolder.path.hasPrefix(URL.temporaryDirectory.path))
        for episode in episodes + episodes {
            let title = TitleRef(type: "series", id: "tt1", name: "Dust Choir", video: episode.id)
            collector.collectPictures(title: title, id: episode.id, name: HDRFrameCollector.picturesName("Dust Choir", episode), with: core)
        }
        #expect(collector.activePictures == "tt1:1:1")
        #expect(collector.queue.map(\.name) == ["Dust Choir S1 E2", "Dust Choir S1 E3"])
        #expect(collector.queue.map(\.video) == ["tt1:1:2", "tt1:1:3"])
        // They are nothing to the HDR frames of the same title.
        #expect(!collector.isCollecting("tt1") && !collector.isQueued("tt1"))
        collector.removeQueued(titleID: "tt1")
        #expect(collector.queue.count == 2)
        collector.removeQueued(pictures: "tt1:1:3")
        #expect(collector.queue.map(\.pictures) == ["tt1:1:2"])
        collector.cancel()
        for _ in 0..<500 where collector.isBusy { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!collector.isBusy && collector.queue.isEmpty && collector.activePictures == nil)
    }

    /// PPlay was ended while it saved: that file goes, and one that is being written stays.
    @Test @MainActor func unfinishedPicturesFromBeforeGo() async throws {
        let files = FileManager.default, name = UUID().uuidString
        let collector = HDRFrameCollector(folder: files.temporaryDirectory.appending(path: name, directoryHint: .isDirectory))
        let folder = collector.picturesFolder
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        let old = folder.appending(path: "\(name)-old.npz.tmp"), new = folder.appending(path: "\(name)-new.npz.tmp"), whole = folder.appending(path: "\(name).npz")
        defer { for file in [old, new, whole] { try? files.removeItem(at: file) } }
        for file in [old, new, whole] { try Data([1]).write(to: file) }
        for file in [old, whole] { try files.setAttributes([.modificationDate: Date(timeIntervalSinceNow: -3600)], ofItemAtPath: file.path) }
        try files.setAttributes([.modificationDate: Date(timeIntervalSinceNow: 60)], ofItemAtPath: new.path)
        collector.refresh()
        for _ in 0..<500 where !collector.savedPictures.contains(name) { try await Task.sleep(for: .milliseconds(10)) }
        #expect(collector.savedPictures.contains(name))
        #expect(!files.fileExists(atPath: old.path))
        #expect(files.fileExists(atPath: new.path) && files.fileExists(atPath: whole.path))
    }

    /// However long the series' name is, two episodes don't share a file.
    @Test func anEpisodesNumberStaysInTheName() {
        let long = "That Time I Was Born Again as the Third Violin of a Rather Long Orchestra"
        let names = (1...2).map { number in
            PPHDRFrames.picturesFileName("\(HDRFrameCollector.picturesName(long, Episode(id: "", title: "", season: 1, episode: number, watched: false, upcoming: false))) kitsu:7:\(number)")
        }
        #expect(names.map { $0.hasSuffix("orchestra-s1-e1-kitsu-7-1") } == [true, false])
        #expect(names[1].hasSuffix("orchestra-s1-e2-kitsu-7-2"))
    }

    @Test func matchesSavedFilmsBySlugAndYear() {
        let now = Date()
        let saved: [HDRFrameCollector.Saved] = [
            HDRFrameCollector.Saved(id: "your-name-2017.npz", url: URL(filePath: "/tmp/your-name-2017.npz"),
                                    film: "your-name-2017", pairs: 240, meanLike: 0.98, drawn: true, bytes: 20_000_000, modified: now),
            HDRFrameCollector.Saved(id: "dune-part-two-2024.npz", url: URL(filePath: "/tmp/dune-part-two-2024.npz"),
                                    film: "dune-part-two-2024", pairs: 240, meanLike: 0.99, drawn: false, bytes: 21_000_000, modified: now),
        ]
        #expect(HDRFrameCollector.matchSaved(saved, name: "Your Name")?.film == "your-name-2017")
        #expect(HDRFrameCollector.matchSaved(saved, name: "Your Name", year: "2016")?.film == "your-name-2017")
        #expect(HDRFrameCollector.matchSaved(saved, name: "Dune") == nil)
        #expect(HDRFrameCollector.matchSaved(saved, name: "Dune: Part Two")?.film == "dune-part-two-2024")
    }

    /// It once asked again hundreds of times a second, without an end.
    @Test(arguments: [8, 30]) func aServerThatRefusesIsLeftAlone(answers: Int) async throws {
        let sdrURL = try await makeClip(hdr: false, introSeconds: 0, barHeight: 0)
        let hdrURL = try await makeClip(hdr: true, introSeconds: 2, barHeight: 0)
        let outDir = FileManager.default.temporaryDirectory.appending(path: "hdrframes-refused-\(UUID().uuidString)", directoryHint: .isDirectory)
        defer {
            try? FileManager.default.removeItem(at: sdrURL)
            try? FileManager.default.removeItem(at: hdrURL)
            try? FileManager.default.removeItem(at: outDir)
        }
        let server = try RangeServer(files: [
            "/sdr.mp4": try Data(contentsOf: sdrURL),
            "/hdr.mp4": try Data(contentsOf: hdrURL),
        ], latencyMs: 5, answers: answers)
        defer { server.stop() }

        let runner = PPHDRFrames()
        runner.minimumDuration = 10
        runner.minimumPairs = 8
        runner.maximumPairs = 20
        let sdr = PPHDRFrameSource(url: URL(string: "http://127.0.0.1:\(server.port)/sdr.mp4")!, headers: [:], trustsServer: false)
        let hdr = PPHDRFrameSource(url: URL(string: "http://127.0.0.1:\(server.port)/hdr.mp4")!, headers: [:], trustsServer: false)
        // It may have enough pairs already. If not, it says which copy to replace, and soon.
        let start = ContinuousClock.now
        do {
            _ = try runner.collectOrdinary(sdr, hdr: hdr, name: "Refused Film", outputDir: outDir, drawn: false, progress: nil)
        } catch {
            let side = (error as NSError).userInfo[PPHDRFramesFailedSideKey] as? String
            #expect(["ordinary", "hdr", "both"].contains(side))
        }
        #expect(start.duration(to: .now) < .seconds(40))
        print("[BENCH] refused after \(answers) answers: \(server.refusedCount) more requests")
        #expect(server.refusedCount > 0)
        #expect(server.refusedCount < 150)
    }

    @Test func animeBatchCandidatesFilterDeduplicateAndSkipSaved() {
        let kitsu = HDRFrameCollector.AnimeCandidate(
            title: TitleRef(type: "series", id: "kitsu:7442", name: "Frieren"),
            genres: [], rowName: nil
        )
        let movie = HDRFrameCollector.AnimeCandidate(
            title: TitleRef(type: "movie", id: "tt5311514", name: "Your Name"),
            genres: ["Animation", "Drama"], rowName: nil
        )
        let liveAction = HDRFrameCollector.AnimeCandidate(
            title: TitleRef(type: "movie", id: "tt15239678", name: "Dune"),
            genres: ["Sci-Fi"], rowName: "Popular movies"
        )
        let fromAnimeRow = HDRFrameCollector.AnimeCandidate(
            title: TitleRef(type: "series", id: "tt2560140", name: "Attack on Titan"),
            genres: [], rowName: "Popular Anime"
        )
        let alreadySavedFilm = HDRFrameCollector.AnimeCandidate(
            title: TitleRef(type: "movie", id: "tt0245429", name: "Spirited Away"),
            genres: ["Animation"], rowName: nil
        )
        let saved: Set<String> = [
            "spirited-away-tt0245429",
            "frieren-s1-e1-kitsu-7442-1",
            "frieren-s1-e6-kitsu-7442-6",
            "frieren-s1-e12-kitsu-7442-12",
        ]
        #expect(HDRFrameCollector.savedPicturesCount(forTitleID: "kitsu:7442", in: saved) == 3)
        #expect(HDRFrameCollector.savedPicturesCount(forTitleID: "tt0245429", in: saved) == 1)

        // Kitsu series already has 3 saved episodes and Spirited Away is saved; live-action is rejected; duplicates collapse.
        let picked = HDRFrameCollector.animeBatchCandidates(
            from: [kitsu, movie, movie, liveAction, fromAnimeRow, alreadySavedFilm],
            saved: saved,
            busyTitleIDs: [],
            limit: 10,
            episodesPerSeries: 3
        )
        #expect(picked.map(\.id) == ["tt5311514", "tt2560140"])

        // Requesting 4 episodes per series includes the Kitsu series again because it only has 3 saved.
        let more = HDRFrameCollector.animeBatchCandidates(
            from: [kitsu, movie, fromAnimeRow],
            saved: saved,
            busyTitleIDs: ["tt5311514"],
            limit: 1,
            episodesPerSeries: 4
        )
        #expect(more.map(\.id) == ["kitsu:7442"])
    }

    @Test func sampleEpisodesSpreadsEvenlyAndSkipsSpecialsSavedAndUpcoming() {
        var episodes: [Episode] = [
            Episode(id: "tt1:0:1", title: "OVA", season: 0, episode: 1, watched: false, upcoming: false),
        ]
        for number in 1...12 {
            episodes.append(Episode(id: "tt1:1:\(number)", title: "Ep \(number)", season: 1, episode: number,
                                    watched: false, upcoming: number == 12))
        }
        // Regular aired episodes are 1...11; spreading 3 picks 1, 6, 11 (indices 0, 5, 10).
        let first = HDRFrameCollector.sampleEpisodes(from: episodes, count: 3, skipping: [])
        #expect(first.map(\.id) == ["tt1:1:1", "tt1:1:6", "tt1:1:11"])

        // Skipping episode 1 and queueing episode 6 shifts the spread cleanly without duplicates.
        let saved: Set<String> = ["show-s1-e1-tt1-1-1"]
        let next = HDRFrameCollector.sampleEpisodes(from: episodes, count: 3, skipping: saved, queued: ["tt1:1:6"])
        #expect(next.count == 3)
        #expect(!next.map(\.id).contains("tt1:1:1"))
        #expect(!next.map(\.id).contains("tt1:1:6"))
        #expect(!next.map(\.id).contains("tt1:0:1"))
        #expect(!next.map(\.id).contains("tt1:1:12"))
    }

    @Test @MainActor func animePickModeQueuesAndRemovesWholeTitles() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let collector = HDRFrameCollector(folder: folder)
        let core = Core(folder: folder, network: CoreNetwork { _, _ in })
        let a = TitleRef(type: "series", id: "kitsu:1", name: "Show A")
        let b = TitleRef(type: "movie", id: "tt999", name: "Film B")

        collector.pickMode = .anime
        #expect(collector.isAnimePickMode && !collector.isPickMode)
        collector.toggleAnimePicturesQueued(title: a, episodes: 3, with: core)
        collector.toggleAnimePicturesQueued(title: b, episodes: 3, with: core)
        #expect(collector.isCollectingPictures(titleID: "kitsu:1"))
        #expect(collector.isPicturesTitleQueued("tt999"))
        #expect(collector.queue.first?.episodesWanted == 3)

        // Toggling a queued title removes it without cancelling the active title.
        collector.toggleAnimePicturesQueued(title: b, episodes: 3, with: core)
        #expect(!collector.isPicturesTitleQueued("tt999"))
        #expect(collector.isCollectingPictures(titleID: "kitsu:1"))

        collector.cancel()
        for _ in 0..<500 where collector.isBusy { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!collector.isBusy && collector.queue.isEmpty && collector.activePicturesTitleID == nil)
    }
}
