#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// NSError userInfo key identifying which side failed: "ordinary", "hdr", "both", or "pair".
extern NSString * const PPHDRFramesFailedSideKey;

typedef NS_ENUM(NSInteger, PPHDRFrameStage) {
    PPHDRFrameStageOpening = 0,
    PPHDRFrameStageMeasuring = 1,
    PPHDRFrameStageIndexingOrdinary = 2,
    PPHDRFrameStageIndexingHDR = 3,
    PPHDRFrameStageMatching = 4,
    PPHDRFrameStageSaving = 5,
    PPHDRFrameStageIndexing = 6,
};

@interface PPHDRFrameSource : NSObject
@property(nonatomic, strong) NSURL *url;
@property(nonatomic, copy) NSDictionary<NSString *, NSString *> *headers;
@property(nonatomic) BOOL trustsServer;
- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *, NSString *> *)headers trustsServer:(BOOL)trusts;
@end

@interface PPHDRFrameSummary : NSObject
@property(nonatomic, copy) NSString *film;
@property(nonatomic) NSInteger pairs;
@property(nonatomic) float meanLike;
@property(nonatomic) BOOL drawn;
@property(nonatomic) int64_t bytes;
@end

/// Extracts matched 128x64 SDR (BT.709) and HDR10 (Display P3 PQ) frame pairs from two local files or streaming URLs,
/// saving a compressed NumPy .npz file identical to PPlay's frames.py script without downloading full films to disk.
@interface PPHDRFrames : NSObject
/// Minimum video length in seconds (defaults to 60; tests may lower it for short synthetic clips).
@property(nonatomic) double minimumDuration;
/// Maximum number of matched pairs to keep (defaults to 240).
@property(nonatomic) NSInteger maximumPairs;
/// Minimum required matched pairs before saving (defaults to 20; tests may lower it).
@property(nonatomic) NSInteger minimumPairs;
/// Seconds after which it is content with 80 pairs, spread over the whole film (defaults to 26). With fewer it goes on.
/// More than 80 change nothing measurable in what the training learns, and a slow connection would take minutes for all of them.
@property(nonatomic) double timeLimit;
/// What the last collection did, for whoever measures it.
@property(nonatomic, copy, readonly) NSString *notes;

/// Runs synchronously on the calling background queue. Returns the saved .npz summary, or nil on error/cancellation.
- (nullable PPHDRFrameSummary *)collectOrdinary:(PPHDRFrameSource *)ordinary
                                            hdr:(PPHDRFrameSource *)hdr
                                           name:(NSString *)name
                                      outputDir:(NSURL *)outputDir
                                          drawn:(BOOL)drawn
                                       progress:(void (^ _Nullable)(PPHDRFrameStage stage, double fraction, NSInteger pairs))progress
                                          error:(NSError * _Nullable * _Nullable)error;

/// Pictures of one ordinary copy to save (defaults to 24), and how many there have to be (defaults to 12).
@property(nonatomic) NSInteger maximumPictures;
@property(nonatomic) NSInteger minimumPictures;
/// A copy that isn't about as wide as 1080p films are is refused (defaults to 1400; tests may lower it for small clips).
@property(nonatomic) NSInteger minimumWidth;

/// Saves single pictures in full size, spread over an ordinary copy and with every value as it is in the file, for training the anime network.
/// The .npz has y00.npy (height, width) and c00.npy (height / 2, width / 2, 2) for each, and t, bits, full, matrix and film.
/// Runs synchronously like the one above, with the same error codes. `pairs` is how many pictures there are.
- (nullable PPHDRFrameSummary *)collectPictures:(PPHDRFrameSource *)source
                                           name:(NSString *)name
                                      outputDir:(NSURL *)outputDir
                                       progress:(void (^ _Nullable)(PPHDRFrameStage stage, double fraction, NSInteger pictures))progress
                                          error:(NSError * _Nullable * _Nullable)error;

/// Cancels an active collection promptly, including in-flight network reads, or one that is about to begin.
/// Safe from any thread. Afterwards this object collects nothing more.
- (void)cancel;

/// Matches frames.py's slug rule (lowercase ASCII + hyphens, up to 48 chars, fallback "film").
+ (NSString *)sanitizeName:(NSString *)name;

/// The same for a file of pictures, but long enough for an episode's number and id behind the name.
+ (NSString *)picturesFileName:(NSString *)name;

/// Reads lightweight metadata from any saved .npz file (created by PPlay or frames.py).
+ (nullable PPHDRFrameSummary *)inspectFile:(NSURL *)file;
@end

NS_ASSUME_NONNULL_END
