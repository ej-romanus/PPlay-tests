import AVFoundation
import CoreVideo
import Foundation
import Testing
@testable import PPlay

/// End-to-end tests for PPlay's native HDR frame collector (port of frames.py).
@Suite(.serialized) struct HDRFramesTests {

    /// Synthesizes a 24-second MP4 with 24 distinct high-contrast patterned scenes so temporal alignment & black-bar cropping are exercised end-to-end.
    private func makeClip(hdr: Bool, introSeconds: Int, barHeight: Int) async throws -> URL {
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
        if hdr {
            compression[AVVideoProfileLevelKey] = "HEVC_Main10_AutoLevel"
        }

        let settings: [String: Any] = [
            AVVideoCodecKey: hdr ? AVVideoCodecType.hevc : AVVideoCodecType.h264,
            AVVideoWidthKey: width,
            AVVideoHeightKey: height,
            AVVideoColorPropertiesKey: colorProps,
            AVVideoCompressionPropertiesKey: compression,
        ]
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        let pixFmt = hdr ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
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
            if scene >= 0 {
                var state = UInt32(truncatingIfNeeded: (scene + 1) &* 2_654_435_761 &+ 17)
                for r in 0..<8 {
                    for c in 0..<16 {
                        state = state &* 1_664_525 &+ 1_013_904_223
                        grid[r][c] = 28 + Int((state >> 16) % 196)
                    }
                }
            } else {
                // Distinct intro pattern so offset voting must ignore the intro and lock onto the main film.
                for r in 0..<8 { for c in 0..<16 { grid[r][c] = ((r + c + sec) % 2 == 0) ? 50 : 140 } }
            }

            let activeH = max(1, height - 2 * barHeight)
            if hdr {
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
}
