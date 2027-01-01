import Foundation

/// Fetches direct links. The system does the work, so it goes on while PPlay is closed.
@MainActor
final class LinkFetcher: NSObject {
    enum Event {
        case got(bytes: Int64, size: Int64?)
        /// The file is there only until this has been handled.
        case finished(URL, URLResponse?)
        /// Trying again makes sense, from where it was if there is something to go on with.
        case stopped(Error, resume: Data?)
        case refused(DownloadProblem)
    }

    /// Two, because whether mobile data may be used is fixed for each.
    enum Way: String, CaseIterable {
        case wifi = "com.pplay.app.downloads.wifi"
        case any = "com.pplay.app.downloads"
    }

    var tell: (UUID, Event) -> Void = { _, _ in }

    private let settings: (Way) -> URLSessionConfiguration
    private var sessions: [Way: URLSession] = [:]
    private var tasks: [UUID: URLSessionDownloadTask] = [:]
    /// Their answer was looked at.
    private var checked: Set<UUID> = []
    /// Everything that happened while PPlay was closed has been told.
    private var caughtUp: Set<Way> = []

    init(settings: ((Way) -> URLSessionConfiguration)?) {
        self.settings = settings ?? { way in
            let settings = URLSessionConfiguration.background(withIdentifier: way.rawValue)
            settings.isDiscretionary = false
            settings.allowsCellularAccess = way == .any
            // The hotspot of a phone.
            settings.allowsExpensiveNetworkAccess = way == .any
            settings.urlCache = nil
            settings.httpCookieStorage = nil
            return settings
        }
    }

    private func session(_ way: Way) -> URLSession {
        if let session = sessions[way] { return session }
        let session = URLSession(configuration: settings(way), delegate: self, delegateQueue: .main)
        sessions[way] = session
        return session
    }

    /// Takes over what the system went on with since the last start. Gives back which ones.
    func takeOver() async -> Set<UUID> {
        for way in Way.allCases {
            for case let task as URLSessionDownloadTask in await session(way).allTasks where task.state == .running {
                if let id = task.download, tasks[id] == nil { tasks[id] = task }
            }
        }
        return Set(tasks.keys)
    }

    func start(_ id: UUID, _ request: URLRequest, resume: Data?, way: Way) {
        drop(id)
        let session = session(way)
        let task = resume.map(session.downloadTask(withResumeData:)) ?? session.downloadTask(with: request)
        task.taskDescription = id.uuidString
        tasks[id] = task
        task.resume()
    }

    /// Stops, and gives back what is needed to go on later. Not every server allows that.
    func pause(_ id: UUID) async -> Data? {
        checked.remove(id)
        return await tasks.removeValue(forKey: id)?.cancelByProducingResumeData()
    }

    func drop(_ id: UUID) {
        checked.remove(id)
        tasks.removeValue(forKey: id)?.cancel()
    }

    /// The system started PPlay for these. Returns once all of it has been handled.
    func catchUp(_ way: Way) async {
        _ = session(way)
        let end = ContinuousClock.now + .seconds(20)
        while !caughtUp.contains(way), !Task.isCancelled, .now < end { try? await Task.sleep(for: .milliseconds(100)) }
        caughtUp.remove(way)
    }

    /// Not one that another took the place of. After a start, what ended in the meantime comes before `takeOver` knows it.
    private func current(_ task: URLSessionTask) -> UUID? {
        guard let id = task.download, tasks[id] == nil || tasks[id] === task else { return nil }
        return id
    }
}

extension LinkFetcher: URLSessionDownloadDelegate {
    // All of these come on the main thread, which is the queue that the sessions got.

    nonisolated func urlSession(_ session: URLSession, downloadTask task: URLSessionDownloadTask, didWriteData bytes: Int64,
                                totalBytesWritten total: Int64, totalBytesExpectedToWrite size: Int64) {
        MainActor.assumeIsolated {
            guard let id = task.download, tasks[id] === task else { return }
            if checked.insert(id).inserted, let problem = DownloadProblem.of(task.response) {
                drop(id)
                return tell(id, .refused(problem))
            }
            tell(id, .got(bytes: total, size: size > 0 ? size : nil))
        }
    }

    nonisolated func urlSession(_ session: URLSession, downloadTask task: URLSessionDownloadTask, didFinishDownloadingTo file: URL) {
        MainActor.assumeIsolated {
            guard let id = task.download else { return }
            let problem = DownloadProblem.of(task.response)
            // A complete film is welcome from any of them.
            guard problem == nil || current(task) != nil else { return }
            if tasks[id] === task { tasks[id] = nil }
            drop(id)
            tell(id, problem.map(Event.refused) ?? .finished(file, task.response))
        }
    }

    nonisolated func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let error = error as NSError? else { return }
        MainActor.assumeIsolated {
            guard let id = current(task) else { return }
            // Closing PPlay in the app switcher cancels too, but then the system gives a reason.
            let isOurs = error.code == NSURLErrorCancelled && error.userInfo[NSURLErrorBackgroundTaskCancelledReasonKey] == nil
            guard !isOurs else { return }
            checked.remove(id)
            tasks[id] = nil
            tell(id, .stopped(error, resume: error.userInfo[NSURLSessionDownloadTaskResumeData] as? Data))
        }
    }

    nonisolated func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        MainActor.assumeIsolated {
            if let way = sessions.first(where: { $0.value === session })?.key { caughtUp.insert(way) }
        }
    }
}

extension URLSessionTask {
    fileprivate var download: UUID? { taskDescription.flatMap(UUID.init(uuidString:)) }
}
