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

/// Cancels an active collection promptly, including in-flight network reads, or one that is about to begin.
/// Safe from any thread. Afterwards this object collects nothing more.
- (void)cancel;

/// Matches frames.py's slug rule (lowercase ASCII + hyphens, up to 48 chars, fallback "film").
+ (NSString *)sanitizeName:(NSString *)name;

/// Reads lightweight metadata from any saved .npz file (created by PPlay or frames.py).
+ (nullable PPHDRFrameSummary *)inspectFile:(NSURL *)file;
@end

NS_ASSUME_NONNULL_END
