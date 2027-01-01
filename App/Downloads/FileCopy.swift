import Foundation
import os

/// Copies a torrent's film out of the engine into a file, and goes on where an earlier copy stopped.
final class FileCopy: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private let file: URL
    private let count = OSAllocatedUnfairLock(initialState: Int64(0))
    // From here on only the session's own queue.
    private var output: FileHandle?
    private var problem: Error?

    /// Who waits for the end, and how it ended if that came first: a copy can be stopped before anyone waits.
    private struct End {
        var waiting: CheckedContinuation<Void, Error>?
        var result: Result<Void, Error>?
    }

    private let end = OSAllocatedUnfairLock(uncheckedState: End())

    init(to file: URL) { self.file = file }

    /// How much of the film is in the file.
    var written: Int64 { count.withLock { $0 } }

    func run(from url: URL, length: Int64) async throws {
        if !FileManager.default.fileExists(atPath: file.path) { FileManager.default.createFile(atPath: file.path, contents: nil) }
        let output = try FileHandle(forWritingTo: file)
        defer { try? output.close() }
        var start = Int64(try output.seekToEnd())
        if start > length {
            try output.truncate(atOffset: 0)
            start = 0
        }
        count.withLock { [start] in $0 = start }
        guard start < length else { return }
        self.output = output

        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.connectionProxyDictionary = [:]
        // People who have the film come and go.
        settings.timeoutIntervalForRequest = 600
        settings.timeoutIntervalForResource = 30 * 24 * 3600
        let session = URLSession(configuration: settings, delegate: self, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        var request = URLRequest(url: url)
        if start > 0 { request.setValue("bytes=\(start)-", forHTTPHeaderField: "Range") }
        let task = session.dataTask(with: request)
        try Task.checkCancellation()
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (waiting: CheckedContinuation<Void, Error>) in
                let result = end.withLockUnchecked { end in
                    if end.result == nil { end.waiting = waiting }
                    return end.result
                }
                if let result { waiting.resume(with: result) } else { task.resume() }
            }
        } onCancel: { task.cancel() }
        guard written == length else { throw DownloadProblem.cutShort }
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
                    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        do {
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 || status == 206 else { throw DownloadProblem.refused(status) }
            if status == 200, written > 0 {
                try output?.truncate(atOffset: 0)
                count.withLock { $0 = 0 }
            }
            completionHandler(.allow)
        } catch {
            problem = error
            completionHandler(.cancel)
        }
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        guard problem == nil else { return }
        do {
            try output?.write(contentsOf: data)
            count.withLock { $0 += Int64(data.count) }
        } catch {
            problem = error
            dataTask.cancel()
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        let result: Result<Void, Error> = (problem ?? error).map(Result.failure) ?? .success(())
        let waiting = end.withLockUnchecked { end in
            end.result = result
            defer { end.waiting = nil }
            return end.waiting
        }
        waiting?.resume(with: result)
    }
}
