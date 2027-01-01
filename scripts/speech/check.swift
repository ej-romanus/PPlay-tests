import Foundation
setvbuf(stdout, nil, _IOLBF, 0)
let raw = try! Data(contentsOf: URL(filePath: "films.bin")), net = LineNet(try! Data(contentsOf: URL(filePath: "Lines.net")))!
var at = 0
func take<T>(_ n: Int, _: T.Type) -> [T] { defer { at += n * MemoryLayout<T>.size }; return raw.withUnsafeBytes { r in (0..<n).map { r.loadUnaligned(fromByteOffset: at + $0 * MemoryLayout<T>.size, as: T.self) } } }
var films: [(Heard, [Range<Double>])] = []
while at < raw.count { let c = take(2, Int32.self).map(Int.init); let h = Heard(levels: take(c[0], Float.self), voices: take(c[0], Float.self)); let l = take(2 * c[1], Double.self); films.append((h, (0..<c[1]).map { l[2 * $0]..<max(l[2 * $0], l[2 * $0 + 1]) }.sorted { $0.lowerBound < $1.lowerBound })) }
let mode = CommandLine.arguments[1], part = Int(CommandLine.arguments[2])!, parts = Int(CommandLine.arguments[3])!
let delays = [-31.4, -6.3, 0.7, 12.2, 44], times = [60.0, 90, 120, 180, 300, 600]
var spent = 0.0, runs = 0
for (k, film) in films.enumerated() where k % parts == part {
    for t in times where Double(film.0.levels.count) / 50 >= t {
        let c0 = Date()
        guard let s = Speech(film.0, in: 0..<t, net: net) else { print("none", k, t); continue }
        if mode == "right" { for r in 0..<5 {
            let right = SubtitleTiming(delay: delays[(k + r) % 5], rate: SubtitleTiming.rates[r])
            let file = film.1.map { right.moment(at: $0.lowerBound)..<right.moment(at: $0.upperBound) }.filter { $0.lowerBound > 0 }
            let f = s.fit(file, at: t)
            print("R", k, t, r, f?.likely ?? -1, f.map { $0.timing.distance(to: right, at: t) } ?? 999)
            runs += 1
        } } else { for o in 1...6 { let j = (k + o * 3) % 24; if j == k { continue }
            let f = s.fit(films[j].1, at: t); print("O", k, t, j, f?.likely ?? -1, f?.timing.delay ?? 0); runs += 1 } }
        spent += Date().timeIntervalSince(c0)
    }
}
print("# each", spent / Double(runs))
