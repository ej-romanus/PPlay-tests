import Foundation
import os

/// Does a piece of work once for everyone who wants it at the same time, and stops it when nobody does any more.
final class OnceForAll<Key: Hashable & Sendable, Value: Sendable>: @unchecked Sendable {
    private struct Job {
        let id: UUID
        let task: Task<Value?, Never>
        var waiting = 1
    }

    private let jobs = OSAllocatedUnfairLock(uncheckedState: [Key: Job]())

    /// `nil` if the work gives nothing, or was stopped.
    func value(_ key: Key, _ work: @escaping @Sendable () async -> Value?) async -> Value? {
        let (id, task) = jobs.withLockUnchecked { jobs in
            if let job = jobs[key] {
                jobs[key]?.waiting += 1
                return (job.id, job.task)
            }
            let id = UUID()
            let task = Task { [self] in
                let value = await work()
                self.jobs.withLockUnchecked { if $0[key]?.id == id { $0[key] = nil } }
                return value
            }
            jobs[key] = Job(id: id, task: task)
            return (id, task)
        }
        return await withTaskCancellationHandler { await task.value } onCancel: { [self] in
            let isLast = jobs.withLockUnchecked { jobs in
                guard let job = jobs[key], job.id == id else { return false }
                jobs[key]?.waiting -= 1
                if job.waiting > 1 { return false }
                jobs[key] = nil
                return true
            }
            if isLast { task.cancel() }
        }
    }
}
