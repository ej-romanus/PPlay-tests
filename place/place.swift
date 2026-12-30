// Where Apple's decoder says that a film's colour lies: one file that says it, one that doesn't, one that says "left".
import AVFoundation
import VideoToolbox
func look(_ path: String) async throws {
    let asset = AVURLAsset(url: URL(fileURLWithPath: path)), track = try await asset.loadTracks(withMediaType: .video)[0]
    let form = try await track.load(.formatDescriptions)[0], keys = CMFormatDescriptionGetExtensions(form) as? [String: Any] ?? [:]
    print(path, "| film:", keys["CVImageBufferChromaLocationTopField"] ?? "says nothing", "| light:", keys["CVImageBufferTransferFunction"] ?? "-")
    let reader = try AVAssetReader(asset: asset), out = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange])
    reader.add(out); reader.startReading()
    guard let sample = out.copyNextSampleBuffer(), let picture = CMSampleBufferGetImageBuffer(sample) else { return print("  no picture", reader.error ?? "") }
    let all = CVBufferCopyAttachments(picture, .shouldPropagate) as? [String: Any] ?? [:]
    print("  picture:", all["CVImageBufferChromaLocationTopField"] ?? "says nothing", "| all keys:", all.keys.sorted().joined(separator: " "))
}
let done = DispatchSemaphore(value: 0)
Task { for path in CommandLine.arguments.dropFirst() { do { try await look(path) } catch { print(path, error) } }; done.signal() }
done.wait()
