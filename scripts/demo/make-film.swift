// Makes a film for the demo: 1920 x 1080, a gradient that moves, the time in the middle, a silent sound track and five
// chapters.
//
//     swift make-film.swift <file.mp4> [minutes]
//
// Without a number it lasts one minute. After its first minute a film has one picture a second, so that two hours are
// made quickly and stay small.
import AVFoundation
import CoreText

let arguments = CommandLine.arguments
let minutes = arguments.count > 2 ? Int(arguments[2]) ?? 0 : 1
guard arguments.count > 1, arguments[1].hasSuffix(".mp4"), minutes > 0 else {
    print("How to use this: swift make-film.swift <file.mp4> [minutes]")
    exit(1)
}

let file = URL(fileURLWithPath: arguments[1])
let width = 1920, height = 1080, rate = 24, smoothSeconds = 60, soundRate = 48_000
let colours = CGColorSpace(name: CGColorSpace.sRGB)!

func stop(_ reason: String) -> Never {
    print(reason)
    exit(1)
}

func write(_ line: CTLine, at height: CGFloat, in context: CGContext) {
    let wide = CTLineGetTypographicBounds(line, nil, nil, nil)
    context.textPosition = CGPoint(x: (CGFloat(width) - wide) / 2, y: height)
    CTLineDraw(line, context)
}

func line(_ text: String, size: CGFloat) -> CTLine {
    let look: [NSAttributedString.Key: Any] = [
        NSAttributedString.Key(kCTFontAttributeName as String): CTFontCreateWithName("Menlo-Bold" as CFString, size, nil),
        NSAttributedString.Key(kCTForegroundColorAttributeName as String): CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 0.9),
    ]
    return CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: look))
}

func draw(_ seconds: Double, in picture: CVPixelBuffer) {
    CVPixelBufferLockBaseAddress(picture, [])
    defer { CVPixelBufferUnlockBaseAddress(picture, []) }
    guard let context = CGContext(
        data: CVPixelBufferGetBaseAddress(picture), width: width, height: height, bitsPerComponent: 8,
        bytesPerRow: CVPixelBufferGetBytesPerRow(picture), space: colours,
        bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
    ) else { stop("There is no memory for a picture.") }
    let turn = seconds / 12 * 2 * Double.pi
    let shades = [
        CGColor(srgbRed: 0.05, green: 0.16 + 0.05 * sin(turn), blue: 0.20, alpha: 1),
        CGColor(srgbRed: 0.55 + 0.20 * sin(turn / 2), green: 0.30, blue: 0.32 + 0.12 * cos(turn / 3), alpha: 1),
    ]
    guard let gradient = CGGradient(colorsSpace: colours, colors: shades as CFArray, locations: nil) else { return }
    let middle = CGPoint(x: Double(width) / 2, y: Double(height) / 2)
    let reach = CGPoint(x: cos(turn) * 1100, y: sin(turn) * 1100)
    context.drawLinearGradient(gradient, start: CGPoint(x: middle.x - reach.x, y: middle.y - reach.y),
                               end: CGPoint(x: middle.x + reach.x, y: middle.y + reach.y),
                               options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    let whole = Int(seconds)
    write(line(String(format: "%d:%02d:%02d", whole / 3600, whole / 60 % 60, whole % 60), size: 190), at: middle.y - 60, in: context)
    write(line("PPlay demo", size: 40), at: middle.y - 170, in: context)
}

func silence(from second: Int) -> CMSampleBuffer {
    var kind = AudioStreamBasicDescription(
        mSampleRate: Double(soundRate), mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked,
        mBytesPerPacket: 4, mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 2, mBitsPerChannel: 16, mReserved: 0)
    var format: CMAudioFormatDescription?
    CMAudioFormatDescriptionCreate(allocator: nil, asbd: &kind, layoutSize: 0, layout: nil, magicCookieSize: 0,
                                   magicCookie: nil, extensions: nil, formatDescriptionOut: &format)
    var bytes: CMBlockBuffer?
    let length = soundRate * 4
    CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: length, blockAllocator: nil,
                                       customBlockSource: nil, offsetToData: 0, dataLength: length,
                                       flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &bytes)
    guard let format, let bytes else { stop("There is no memory for the sound.") }
    CMBlockBufferFillDataBytes(with: 0, blockBuffer: bytes, offsetIntoDestination: 0, dataLength: length)
    var sound: CMSampleBuffer?
    CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: nil, dataBuffer: bytes, formatDescription: format, sampleCount: soundRate,
        presentationTimeStamp: CMTime(value: CMTimeValue(second), timescale: 1), packetDescriptions: nil, sampleBufferOut: &sound)
    guard let sound else { stop("The sound could not be made.") }
    return sound
}

func bytes(_ number: Int, _ count: Int) -> [UInt8] { (0..<count).reversed().map { UInt8(truncatingIfNeeded: number >> ($0 * 8)) } }

/// Timed text as MP4 has it. It needs a font and a colour, though nobody sees them.
let wordKind: CMFormatDescription = {
    let font: [UInt8] = bytes(18, 4) + Array("ftab".utf8) + bytes(1, 2) + bytes(1, 2) + [5] + Array("Arial".utf8)
    let style: [UInt8] = bytes(0, 2) + bytes(0, 2) + bytes(1, 2) + [0, 12] + [255, 255, 255, 255]
    let look: [UInt8] = bytes(0, 6) + bytes(1, 2) + bytes(0, 4) + [1, 255] + bytes(0, 4) + bytes(0, 8) + style + font
    let all = bytes(look.count + 8, 4) + Array("tx3g".utf8) + look
    var kind: CMTextFormatDescription?
    CMTextFormatDescriptionCreateFromBigEndianTextDescriptionData(
        allocator: nil, bigEndianTextDescriptionData: all, size: all.count, flavor: nil, mediaType: kCMMediaType_Text, formatDescriptionOut: &kind)
    guard let kind else { stop("The chapters could not be described.") }
    return kind
}()

func chapter(_ name: String, from start: Int, to end: Int) -> CMSampleBuffer {
    let text = Array(name.utf8), all = bytes(text.count, 2) + text
    var data: CMBlockBuffer?
    CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: all.count, blockAllocator: nil, customBlockSource: nil,
                                       offsetToData: 0, dataLength: all.count, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &data)
    guard let data else { stop("There is no memory for a chapter.") }
    CMBlockBufferReplaceDataBytes(with: all, blockBuffer: data, offsetIntoDestination: 0, dataLength: all.count)
    var timing = CMSampleTimingInfo(duration: CMTime(value: CMTimeValue(end - start), timescale: 1),
                                    presentationTimeStamp: CMTime(value: CMTimeValue(start), timescale: 1), decodeTimeStamp: .invalid)
    var size = all.count, sample: CMSampleBuffer?
    CMSampleBufferCreateReady(allocator: nil, dataBuffer: data, formatDescription: wordKind, sampleCount: 1, sampleTimingEntryCount: 1,
                              sampleTimingArray: &timing, sampleSizeEntryCount: 1, sampleSizeArray: &size, sampleBufferOut: &sample)
    guard let sample else { stop("A chapter could not be made.") }
    return sample
}

try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
try? FileManager.default.removeItem(at: file)
let writer = try AVAssetWriter(outputURL: file, fileType: .mp4)
// The film's index goes to the front, so a player needs only one request to begin.
writer.shouldOptimizeForNetworkUse = true

let pictures = AVAssetWriterInput(mediaType: .video, outputSettings: [
    AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
    AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 2_000_000, AVVideoMaxKeyFrameIntervalDurationKey: 4],
])
let canvas = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: pictures, sourcePixelBufferAttributes: [
    kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
    kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height,
])
let sound = AVAssetWriterInput(mediaType: .audio, outputSettings: [
    AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: soundRate, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: 96_000,
])
// The chapters are a track of words, and the pictures point to it.
let words = AVAssetWriterInput(mediaType: .text, outputSettings: nil, sourceFormatHint: wordKind)
words.marksOutputTrackAsEnabled = false
for input in [pictures, sound, words] {
    input.expectsMediaDataInRealTime = false
    writer.add(input)
}
pictures.addTrackAssociation(withTrackOf: words, type: AVAssetTrack.AssociationType.chapterList.rawValue)

func check(_ worked: Bool) {
    if !worked { stop("Writing failed: \(writer.error?.localizedDescription ?? "no reason given")") }
}

check(writer.startWriting())
writer.startSession(atSourceTime: .zero)
let seconds = minutes * 60
// When each picture comes, counted in the pictures of a smooth second.
let moments = (0..<seconds).flatMap { second in stride(from: 0, to: rate, by: second < smoothSeconds ? 1 : rate).map { second * rate + $0 } }
let chapters = ["The Call", "Night Shift", "The Long Way Down", "The Reply", "Morning"]
var sounds = 0, shown = 0, named = 0
// The writer holds back whichever is ahead until the other has caught up, so each goes in when it is wanted.
while sounds < seconds || shown < moments.count || named < chapters.count {
    check(writer.status == .writing)
    var isWaiting = true
    if sounds < seconds, sound.isReadyForMoreMediaData {
        check(sound.append(silence(from: sounds)))
        sounds += 1
        if sounds == seconds { sound.markAsFinished() }
        isWaiting = false
    }
    if shown < moments.count, pictures.isReadyForMoreMediaData {
        autoreleasepool {
            var picture: CVPixelBuffer?
            guard let pool = canvas.pixelBufferPool, CVPixelBufferPoolCreatePixelBuffer(nil, pool, &picture) == kCVReturnSuccess,
                  let picture else { stop("There is no memory for a picture.") }
            draw(Double(moments[shown]) / Double(rate), in: picture)
            check(canvas.append(picture, withPresentationTime: CMTime(value: CMTimeValue(moments[shown]), timescale: CMTimeScale(rate))))
        }
        shown += 1
        if shown == moments.count { pictures.markAsFinished() }
        isWaiting = false
    }
    if named < chapters.count, words.isReadyForMoreMediaData {
        check(words.append(chapter(chapters[named], from: seconds * named / chapters.count, to: seconds * (named + 1) / chapters.count)))
        named += 1
        if named == chapters.count { words.markAsFinished() }
        isWaiting = false
    }
    if isWaiting { usleep(1000) }
}
writer.endSession(atSourceTime: CMTime(value: CMTimeValue(seconds), timescale: 1))
let finished = DispatchSemaphore(value: 0)
writer.finishWriting { finished.signal() }
finished.wait()
check(writer.status == .completed)
print("Made \(file.path)")
