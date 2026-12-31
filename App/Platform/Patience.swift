import Foundation

/// What this gives, or `nil` if it takes longer than that. It goes on by itself then, so whoever asks for the same later finds it done.
func within<Value: Sendable>(_ time: Duration, _ work: @escaping @Sendable () async -> Value) async -> Value? {
    let (answers, answer) = AsyncStream.makeStream(of: Value?.self)
    Task { answer.yield(await work()) }
    let clock = Task {
        try? await Task.sleep(for: time)
        answer.yield(nil)
    }
    defer { clock.cancel() }
    for await first in answers { return first }
    return nil
}
