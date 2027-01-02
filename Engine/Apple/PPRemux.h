#import <AVFoundation/AVFoundation.h>
#import "PPSound.h"
@class PPSecondLayer, SMPVSubtitles;

NS_ASSUME_NONNULL_BEGIN

typedef NS_ENUM(NSInteger, PPFilmCodec) {
    PPFilmCodecOther, PPFilmCodecH264 NS_SWIFT_NAME(h264), PPFilmCodecHEVC NS_SWIFT_NAME(hevc), PPFilmCodecAV1 NS_SWIFT_NAME(av1)
};
typedef NS_ENUM(NSInteger, PPFilmLight) { PPFilmLightSDR NS_SWIFT_NAME(sdr), PPFilmLightPQ NS_SWIFT_NAME(pq), PPFilmLightHLG NS_SWIFT_NAME(hlg) };

/// What the start of a file says about its video.
@interface PPFilmInfo : NSObject
@property(nonatomic,readonly) PPFilmCodec codec;             // Other when it couldn't be read, too
@property(nonatomic,readonly) PPFilmLight light;
@property(nonatomic,readonly) NSInteger width, height, bits;
@property(nonatomic,readonly) NSInteger dolbyProfile;        // as Apple's player gets it, so an MKV's 7 is 8
@property(nonatomic,readonly) BOOL subsampled;               // 4:2:0
@property(nonatomic,readonly) BOOL interlaced;
@property(nonatomic,readonly) BOOL halves;                   // may be interlaced, though the file doesn't say so
@property(nonatomic,readonly) BOOL atmos;                    // only looked up where it decides something
@property(nonatomic,readonly) BOOL redrawn;                  // Apple has no decoder for it, so PPRemux stores its pictures again
@property(nonatomic,readonly) BOOL turned;                   // an MP4 that has to be turned or mirrored, which Apple's player does by itself
@property(nonatomic,readonly) BOOL playlist;                 // a list of pieces, for AVPlayer. Nothing else is known then
@end

/// One of the own sound tracks or subtitles of a film that is converted.
@interface PPRemuxTrack : NSObject
@property(nonatomic,readonly,copy) NSString *name, *language, *codec;
@property(nonatomic,readonly) BOOL usual;                    // the file asks players to start with it
@property(nonatomic,readonly) BOOL forced;                   // only for what isn't in the film's own language
@property(nonatomic,readonly) BOOL commentary, deaf, described; // what the file says it is for
@property(nonatomic,readonly) BOOL original;                 // the language that the film was made in
@property(nonatomic,readonly) NSInteger channels;            // of a sound track
- (instancetype)initWithName:(NSString *)name language:(NSString *)language codec:(NSString *)codec usual:(BOOL)usual forced:(BOOL)forced
                  commentary:(BOOL)commentary deaf:(BOOL)deaf described:(BOOL)described original:(BOOL)original channels:(NSInteger)channels;
@end

/// Where a part of the film starts, in seconds. The name can be empty.
@interface PPRemuxChapter : NSObject
@property(nonatomic,readonly,copy) NSString *title;
@property(nonatomic,readonly) double start;
- (instancetype)initWithTitle:(NSString *)title start:(double)start;
@end

/// Reads the start of a film, and converts what AVPlayer can't open by itself, like an MKV. Everything calls back on
/// the main queue.
@interface PPRemux : NSObject
- (instancetype)init NS_UNAVAILABLE;
- (instancetype)initWithURL:(NSURL *)url headers:(nullable NSDictionary<NSString *,NSString *> *)headers NS_DESIGNATED_INITIALIZER;
/// Where the film will start. Set it before anything else.
@property(nonatomic) double near;
/// Whether to fetch what playing from there needs as soon as the film is wanted.
@property(nonatomic) BOOL warms;
/// Leaves the height out of sound that is converted, for when AVPlayer refused it.
@property(nonatomic) BOOL flat;
/// For whom the film's list is written. Set before opening.
/// 0: this device's own player. 1: a receiver, with everything it may know. 2: a receiver that took nothing from that list: one sound
/// in stereo, no subtitles, nothing about Dolby Vision. 3: one that took nothing from that either: H.264, at most 1080p, eight bits, SDR, stereo.
@property(nonatomic) NSInteger receiver;
@property(nonatomic) BOOL receiverIsApple;       // once it has said so. Any time
/// Whether 3 can be made of this film. Known once it has been inspected. Without it, 3 gives the same picture as 2.
@property(nonatomic,readonly) BOOL canSimplify;
/// The list that is open has the versions which setSound:delay: chooses between. Without them the film has to be opened again.
@property(nonatomic,readonly) BOOL offersSound;
/// Leaves out sounds and names in plain subtitles there, like SMPVSubtitles does. Any time.
@property(atomic) BOOL hidesSounds;
/// Says as little about the film's pictures and codecs as it can, for when AVPlayer refused what was said. It then looks for itself.
@property(nonatomic) BOOL unnamed;
/// Reads from a server that can't prove who it is, because the viewer said so. AVPlayer never does, so MP4s are converted too.
@property(nonatomic) BOOL trusts;
/// Converts an MP4 too. Some have sound that AVPlayer can't play, like DTS.
@property(nonatomic) BOOL repacks;
/// Stores the pictures again even if AVPlayer should know them, for when it didn't.
@property(nonatomic) BOOL redraws;

/// Whether this device has a decoder for H.264 with ten bits. Looks for itself the first time, which can take a quarter of a second.
@property(class,nonatomic,readonly) BOOL decodesDeepH264;

/// wants is called in the background, more than once. A film to convert that it says yes to goes on to load its index.
- (void)inspectWanting:(BOOL (^)(PPFilmInfo *film))wants completion:(void (^)(BOOL wanted))completion NS_SWIFT_NAME(inspect(wanting:completion:));
/// These are known once that has called back. There are no tracks if AVPlayer opens the film by itself.
@property(nonatomic,readonly) PPFilmInfo *film;
@property(nonatomic,readonly) BOOL matroska;                 // an MKV, or read as if it were one. Only these are converted
@property(nonatomic,readonly) NSArray<PPRemuxTrack *> *audioTracks, *subtitleTracks;

/// Looks whether an MP4 has a track that AVPlayer can't play. AVPlayer says so too, but only once it has read all of the header.
- (void)lookForForeignTracks:(void (^)(BOOL found))completion NS_SWIFT_NAME(lookForForeignTracks(completion:));

/// Only of a film that is converted.
- (void)loadChapters:(void (^)(NSArray<PPRemuxChapter *> *chapters))completion NS_SWIFT_NAME(loadChapters(completion:));

/// Offers AVPlayer a subtitle file besides the film's own, for the small window and a television. Before opening.
- (void)offer:(NSURL *)file name:(NSString *)name language:(NSString *)language NS_SWIFT_NAME(offer(_:name:language:));
/// And one more after those, for a file that is found while the film plays: the one that is lent at the moment.
- (void)offerSpare;
@property(nonatomic,copy,nullable) NSURL *lent;
/// How much later than they say AVPlayer shows subtitles there, in seconds.
@property(nonatomic) double captionDelay;
/// How much longer than they say everything takes in the files offered, before that delay.
@property(nonatomic) double captionRate;
/// Gives AVPlayer something to open, or nil if it can't play the film. That closes it.
/// index is one of audioTracks, or -1. Tracks and options are counted from 0.
- (void)openAudio:(NSInteger)index startAt:(double)seconds completion:(void (^)(NSURL * _Nullable playlist))completion NS_SWIFT_NAME(open(audio:at:completion:));
/// Why there was nothing to open.
@property(nonatomic,readonly,copy,nullable) NSString *problem;
/// What the film is made of and how it was described to AVPlayer, for PlayerLog. No names or addresses.
@property(nonatomic,readonly,copy) NSString *made;
@property(nonatomic,readonly) double framesPerSecond;
@property(nonatomic,readonly) double megabits;               // a second, of the whole file, or 0 when nobody knows
@property(nonatomic,readonly) double givenMegabits;          // of what the player gets, which is more where the pictures are stored again
@property(nonatomic,readonly) BOOL raised;                   // some converted sound has height
- (BOOL)hasHeight:(NSInteger)index NS_SWIFT_NAME(hasHeight(_:));
/// What the viewer wants done to the sound, and how many seconds later it should come. Any time.
/// Every track is offered in several versions, and audioOptionForIndex: then points to the one that has all this.
- (void)setSound:(PPSoundLook)look delay:(double)seconds;
/// NO when one of the file's own tracks can only play as it is.
- (BOOL)canShape:(NSInteger)index NS_SWIFT_NAME(canShape(_:));
/// Which of AVPlayer's options one of the file's own tracks is, or -1 if it isn't there. Files offered come after those.
/// For sound this changes with setSound:delay:.
- (NSInteger)audioOptionForIndex:(NSInteger)index NS_SWIFT_NAME(audioOption(for:));
- (NSInteger)subtitleOptionForIndex:(NSInteger)index NS_SWIFT_NAME(subtitleOption(for:));
/// When the lines of one of its own subtitles begin, in seconds, as far as they were read. On any thread.
- (NSArray<NSNumber *> *)lineStartsOfSubtitle:(NSInteger)index NS_SWIFT_NAME(lineStarts(of:));
/// Lets ear hear what has come of one of the file's own sounds, if canShape: says yes. That is some time ahead of what plays.
/// It takes a moment, so not on the main thread.
- (void)hear:(NSInteger)index with:(PPEar *)ear NS_SWIFT_NAME(hear(_:with:));

@property(nonatomic,readonly) BOOL arriving;                 // some of the file came in, or was stored again, during the last seconds
@property(nonatomic,readonly) BOOL asking;                   // something is waited for
@property(nonatomic,readonly) BOOL repeats;                  // what gets no answer is asked again
@property(nonatomic,readonly) double silent;                 // for how many seconds nothing has come in, while something is waited for
/// The same file at another address, for when this one says nothing any more. What plays goes on with it.
- (void)renew:(NSURL *)url headers:(nullable NSDictionary<NSString *,NSString *> *)headers NS_SWIFT_NAME(renew(_:headers:));
/// How far its requests had come that got no answer, on the main thread after half a second. For PlayerLog.
- (void)explain:(void (^)(NSString *words))done;
@property(nonatomic,readonly) NSString *account;             // how the connection was since this was last asked, for PlayerLog
@property(nonatomic,readonly) BOOL answered;                 // something came in at all
@property(nonatomic,readonly) NSInteger hung;                // how many requests got no answer, so that one on another connection brought it
@property(nonatomic,readonly) double answer;                 // how many seconds the first answer took, or 0
@property(nonatomic,readonly) BOOL live;                     // a stream without an end, of which only the last minutes are there
@property(nonatomic,readonly) BOOL cutOff;                   // the connection failed, and nothing came in since
/// Lets go of what was converted and has been handed on already, for when the system wants memory back.
- (void)giveBack;
@property(nonatomic,readonly) NSUInteger held;               // how many bytes of the film are kept, converted
- (void)close;

/// Keeps the second picture layer of a Dolby Vision film in profile 7, for secondLayerAbove:fps:. Before opening.
- (void)keepSecondLayer;
/// Draws that layer over the player's own picture. nil for other films, and on a device that can't.
- (nullable PPSecondLayer *)secondLayerAbove:(AVPlayerLayer *)layer fps:(double)fps NS_SWIFT_NAME(secondLayer(above:fps:));

/// Draws subtitles over a player. remux is nil for a file that AVPlayer opens itself.
+ (SMPVSubtitles *)subtitlesForPlayer:(AVPlayer *)player remux:(nullable PPRemux *)remux fonts:(nullable NSString *)folder NS_SWIFT_NAME(subtitles(for:remux:fonts:));
/// An item can be ready to play a moment before its tracks are known.
+ (BOOL)knowsTracksOfItem:(AVPlayerItem *)item NS_SWIFT_NAME(knowsTracks(of:));
/// The Dolby Vision profile AVPlayer found, -1 for one it doesn't say, 0 for none.
+ (NSInteger)dolbyProfileOfItem:(AVPlayerItem *)item NS_SWIFT_NAME(dolbyProfile(of:));
/// The format of the sound that plays, or 0 when there is none.
+ (AudioFormatID)soundOfItem:(AVPlayerItem *)item NS_SWIFT_NAME(sound(of:));
/// That sound is Dolby Digital Plus with Atmos.
+ (BOOL)hasHeightInItem:(AVPlayerItem *)item NS_SWIFT_NAME(hasHeight(in:));
+ (BOOL)hasHeightInSound:(nullable CMFormatDescriptionRef)sound NS_SWIFT_NAME(hasHeight(inSound:));
@end

NS_ASSUME_NONNULL_END
