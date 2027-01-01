import Foundation
#if canImport(Accelerate)
import Accelerate
#endif

/// The numbers of a small neural network that PPlay trained itself. It is told how the speech in a film goes, and says of
/// each moment how much speaks for a line that is shown then, for one that begins and for one that ends. How it was trained
/// is in scripts/speech/README.md.
struct LineNet {
    /// What it is told of each moment: how likely speech is, twice, how fast the loudness changes, and how loud it is.
    static let told = 4
    private static let wide = 16
    private let layers: [(count: Int, from: Int, to: Int, weights: [Float], bias: [Float])]
    /// How much there has to be before it counts for more than chance, and how much more with each root of a second.
    private let doubt: (Float, Float)

    static let shared = Bundle.main.url(forResource: "Lines", withExtension: "bin").flatMap { try? Data(contentsOf: $0) }.flatMap(LineNet.init)

    init?(_ data: Data) {
        let sizes = [(13, Self.told, Self.wide), (9, Self.wide, Self.wide), (25, Self.wide, 3)]
        let count = sizes.reduce(2) { $0 + $1.0 * $1.1 * $1.2 + $1.2 }
        guard data.count == 4 + 4 * count, data.prefix(4).elementsEqual(Array("LNN1".utf8)) else { return nil }
        let numbers: [Float] = data.withUnsafeBytes { raw in
            (0..<count).map { Float(bitPattern: UInt32(littleEndian: raw.loadUnaligned(fromByteOffset: 4 + 4 * $0, as: UInt32.self))) }
        }
        var at = 0
        func take(_ many: Int) -> [Float] {
            defer { at += many }
            return Array(numbers[at..<at + many])
        }
        layers = sizes.map { size in (size.0, size.1, size.2, take(size.0 * size.1 * size.2), take(size.2)) }
        let rest = take(2)
        doubt = (rest[0], rest[1])
    }

    /// How much has to speak for a place before a file that belongs to another film is less likely.
    func doubt(after seconds: Double) -> Double { Double(doubt.0) + Double(doubt.1) * seconds.squareRoot() }

    /// Three numbers for each moment: shown, begins, ends.
    func worth(_ told: [Float]) -> [Float] {
        var line = told
        for (place, layer) in layers.enumerated() {
            let moments = line.count / layer.from, half = layer.count / 2
            var next = [Float](repeating: 0, count: moments * layer.to)
            for moment in 0..<moments { for one in 0..<layer.to { next[moment * layer.to + one] = layer.bias[one] } }
            line.withUnsafeBufferPointer { line in layer.weights.withUnsafeBufferPointer { weights in next.withUnsafeMutableBufferPointer { next in
                guard let line = line.baseAddress, let weights = weights.baseAddress, let next = next.baseAddress else { return }
                for step in 0..<layer.count {
                    // What was there that many moments before or after. There is nothing beyond the ends.
                    let off = step - half, begins = max(0, -off), ends = min(moments, moments - off)
                    guard ends > begins else { continue }
                    Many.add(line + (begins + off) * layer.from, times: weights + step * layer.from * layer.to, to: next + begins * layer.to,
                             rows: ends - begins, inner: layer.from, columns: layer.to)
                }
            } } }
            if place < layers.count - 1 { Many.bend(&next) }
            line = next
        }
        return line
    }
}

/// Many numbers at once.
enum Many {
    /// to += line x times, as matrices.
    static func add(_ line: UnsafePointer<Float>, times: UnsafePointer<Float>, to: UnsafeMutablePointer<Float>, rows: Int, inner: Int, columns: Int) {
        #if canImport(Accelerate)
        var made = [Float](repeating: 0, count: rows * columns)
        vDSP_mmul(line, 1, times, 1, &made, 1, vDSP_Length(rows), vDSP_Length(columns), vDSP_Length(inner))
        vDSP_vadd(to, 1, made, 1, to, 1, vDSP_Length(rows * columns))
        #else
        for row in 0..<rows { for one in 0..<inner {
            let value = line[row * inner + one], from = times + one * columns, into = to + row * columns
            for column in 0..<columns { into[column] += value * from[column] }
        } }
        #endif
    }

    /// The hyperbolic tangent of each.
    static func bend(_ line: inout [Float]) {
        #if canImport(Accelerate)
        var count = Int32(line.count)
        let from = line
        vvtanhf(&line, from, &count)
        #else
        for place in line.indices { line[place] = tanhf(line[place]) }
        #endif
    }

    /// Adds, or takes away.
    static func add(_ from: UnsafePointer<Float>, times: Float, to: inout [Float]) {
        #if canImport(Accelerate)
        var times = times
        let before = to
        vDSP_vsma(from, 1, &times, before, 1, &to, 1, vDSP_Length(to.count))
        #else
        to.withUnsafeMutableBufferPointer { to in for place in to.indices { to[place] += from[place] * times } }
        #endif
    }

    /// Adds to each a part of the ones beside it.
    static func shift(_ from: UnsafePointer<Float>, times: Float, to: UnsafeMutablePointer<Float>, count: Int) {
        #if canImport(Accelerate)
        var times = times
        vDSP_vsma(from, 1, &times, to + 1, 1, to + 1, 1, vDSP_Length(count - 1))
        vDSP_vsma(from + 1, 1, &times, to, 1, to, 1, vDSP_Length(count - 1))
        #else
        for place in 1..<count { to[place] += from[place - 1] * times }
        for place in 0..<count - 1 { to[place] += from[place + 1] * times }
        #endif
    }

    /// Each times e to the power of its other, less most.
    static func raise(_ line: inout [Float], by powers: inout [Float], less most: Float) {
        #if canImport(Accelerate)
        var less = -most, count = Int32(powers.count)
        let before = powers
        vDSP_vsadd(before, 1, &less, &powers, 1, vDSP_Length(powers.count))
        let shifted = powers, old = line
        vvexpf(&powers, shifted, &count)
        vDSP_vmul(old, 1, powers, 1, &line, 1, vDSP_Length(line.count))
        #else
        line.withUnsafeMutableBufferPointer { line in powers.withUnsafeBufferPointer { powers in
            for place in line.indices { line[place] *= expf(powers[place] - most) }
        } }
        #endif
    }

    static func sum(_ line: [Float]) -> Float {
        #if canImport(Accelerate)
        vDSP.sum(line)
        #else
        line.withUnsafeBufferPointer { $0.reduce(0, +) }
        #endif
    }

    static func most(_ line: [Float]) -> Float {
        #if canImport(Accelerate)
        vDSP.maximum(line)
        #else
        line.withUnsafeBufferPointer { $0.max() ?? 0 }
        #endif
    }

    /// Each times a number, and one more.
    static func scale(_ line: inout [Float], by times: Float, plus: Float) {
        #if canImport(Accelerate)
        var times = times, plus = plus
        let before = line
        vDSP_vsmsa(before, 1, &times, &plus, &line, 1, vDSP_Length(line.count))
        #else
        line.withUnsafeMutableBufferPointer { line in for place in line.indices { line[place] = line[place] * times + plus } }
        #endif
    }
}
