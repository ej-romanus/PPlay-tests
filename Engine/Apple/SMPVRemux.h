#import <Foundation/Foundation.h>
#include "../PlaybackPolicy.h"
#include "SoundEar.h"
#include "SoundShape.h"
#include <memory>
namespace dolby { class Store; }
@class PPRemuxTrack, PPRemuxChapter;

NS_ASSUME_NONNULL_BEGIN

/// Repackages a film as fragmented MP4 while it plays, so AVPlayer can open it: an MKV by itself, and other
/// kinds of files and streams with the help of FilmSource. Video is copied, never re-encoded. So is audio, unless Apple can't play its
/// format. Then it is stored as FLAC, without loss, or uncompressed if it has height. AVPlayer reads an HLS
/// playlist from a loopback-only server; each segment is fetched when it is asked for.
@interface SMPVRemux : NSObject
@property(atomic,readonly) NSInteger dolbyProfile;
@property(atomic,readonly) BOOL convertsDolby;   // profile 7, sent to AVPlayer as 8.1
@property(atomic,readonly) BOOL matroska;        // the stream is an MKV, or read as if it were one
// Before anything else:
@property(atomic) BOOL trusts;                   // the viewer takes the film from a server that can't prove who it is. AVPlayer never would, so MP4s are converted too
@property(atomic) BOOL repacks;                  // do that to an MP4 too, which AVPlayer could open itself
@property(atomic) BOOL redraws;                  // and store the pictures again even if AVPlayer should know them
@property(atomic) double near;                   // where it is playing. Looks there first
@property(atomic,readonly) BOOL arriving;        // some of the file came in during the last seconds
@property(atomic,readonly) BOOL asking;          // something is waited for
@property(atomic,readonly) BOOL repeats;         // what gets no answer is asked again
@property(atomic,readonly) double silent;        // for how many seconds nothing has come in, while something is waited for
/// The same file at another address, for when this one says nothing any more. What plays goes on with it.
- (void)renew:(NSURL *)url headers:(nullable NSDictionary<NSString *,NSString *> *)headers;
@property(nonatomic,readonly) NSString *account; // how the connection was since this was last asked, for PlayerLog
- (void)explain:(void (^)(NSString *))done;       // how far its requests had come that got no answer. Close it then
@property(atomic,readonly) int hung;                 // how many requests got no answer, so that another one brought it
@property(atomic,readonly) double answer;            // how long the first answer took, or 0
@property(atomic,readonly) BOOL answered;        // something came in at all
@property(atomic,readonly) BOOL interrupted;     // the network failed or was slow, so retrying may help
@property(atomic,readonly) BOOL live;            // a stream without an end, of which only the last minutes are there
@property(atomic,readonly) BOOL cutOff;          // the connection failed, and nothing has come in since
/// The file's own, in its order. Set before the completion of inspectFor: runs, and only if it is repackaged.
@property(atomic,readonly,copy,nullable) NSArray<PPRemuxTrack *> *audioTracks, *subtitleTracks;
- (instancetype)initWithURL:(NSURL *)url headers:(nullable NSDictionary<NSString *,NSString *> *)headers;
/// Reads the start of the file, MKV or MP4. wants is called in the background, and its last answer is handed to
/// completion, on the main queue. An MKV it said yes to goes on to load its index.
- (void)inspectFor:(BOOL (^)(const playback::Film &film))wants completion:(void (^)(BOOL wanted))completion;
/// What the start of the file said. Known once the completion has run.
@property(nonatomic,readonly) playback::Film film;
/// Whether to fetch what playing from near needs, before AVPlayer asks for it.
@property(atomic) BOOL warms;
/// Offers AVPlayer a subtitle file besides the film's own, for where nothing can be drawn over the picture.
/// Before openAudio:. The file is read once AVPlayer wants it.
- (void)offer:(NSURL *)file name:(NSString *)name language:(NSString *)language;
/// The same for a file that nobody knows of yet, which `lent` says later. AVPlayer never learns of tracks that come after opening.
- (void)offerSpare;
@property(atomic,copy,nullable) NSURL *lent;
/// How much later than they say AVPlayer shows subtitles, in seconds. Pieces it already has keep theirs.
@property(atomic) double captionDelay;
/// How much longer than they say everything takes in the files offered, before that delay.
@property(atomic) double captionRate;
/// Calls back on the main queue with a playlist URL, or a short reason it cannot play.
/// audioIndex is the position among the file's own audio tracks, or -1.
- (void)openAudio:(NSInteger)audioIndex startAt:(double)seconds
       completion:(void (^)(NSURL * _Nullable playlist,NSString * _Nullable reason))completion;
/// The video's own, 0 when the file doesn't say. This and the rest is known once openAudio: has called back.
@property(nonatomic,readonly) double framesPerSecond;
@property(nonatomic,readonly) double megabits;              // a second, of the whole file, or 0
@property(nonatomic,readonly) double givenMegabits;         // of what the player gets, which is more where the pictures are stored again
/// Leaves the height out of sound that is converted. Set it before openAudio:, when Apple's player refused it.
@property(atomic) BOOL flat;
/// For whom the film's list is written. Set before openAudio:.
/// 0: this device's own player. 1: a receiver, with everything it may know. 2: a receiver that took nothing from that list: one sound
/// in stereo, no subtitles, nothing about Dolby Vision. 3: one that took nothing from that either: H.264, at most 1080p, eight bits, SDR, stereo.
@property(atomic) NSInteger receiver;
@property(atomic) BOOL receiverIsApple;          // once it has said so. Any time
/// Whether 3 can be made of this film. Known once it has been inspected. Without it, 3 gives the same picture as 2.
@property(atomic,readonly) BOOL canSimplify;
/// The list that is open has the versions which setSound:delay: chooses between. Without them the film has to be opened again.
@property(atomic,readonly) BOOL offersSound;
/// Leaves out sounds and names in plain subtitles there, like SMPVSubtitles does. Any time.
@property(atomic) BOOL hidesSounds;
@property(atomic) BOOL unnamed;                  // says as little about the pictures and codecs as it can, for when AVPlayer refused what was said
@property(atomic,readonly,copy,nullable) NSString *codecs, *made;        // what AVPlayer was told, once it is open
/// Whether any of the sounds offered has height that was converted.
@property(atomic,readonly) BOOL raised;
/// Position among the sounds AVPlayer offers of one of the file's own audio tracks, or -1 if it can't play.
- (NSInteger)audioOptionForIndex:(NSInteger)index;
/// Position among the subtitles AVPlayer offers of one of the file's own tracks, or -1 if it is
/// an image format that cannot be carried over. The files offered come after the file's own.
- (NSInteger)subtitleOptionForIndex:(NSInteger)index;
- (void)close;
@end

/// What is in the film. In SMPVRemuxReading.mm.
@interface SMPVRemux (Reading)
/// Whether an MP4 has a track that AVPlayer can't play and that can be converted. Calls back on the main queue.
- (void)lookForForeignTracks:(void (^)(BOOL found))completion;
@end

/// Its sound. In SMPVRemuxSound.mm.
@interface SMPVRemux (Sound)
/// YES when one of the file's own audio tracks has sounds overhead that Apple's player gets.
- (BOOL)hasHeight:(NSInteger)index;
/// What the sound options come to, and how much later the sound should come, in seconds. Any time, from any thread.
/// Each audio track is offered in several versions, and the one with these options is where audioOptionForIndex: points.
- (void)setSound:(shape::Look)look delay:(double)seconds;
/// NO when one of the file's own audio tracks can only play as it is.
- (BOOL)canShape:(NSInteger)index;
/// Puts into memory how loud voices are in what has come of one of the file's own audio tracks, as far as that wasn't done
/// before. Only of one that canShape: says yes to. It decodes, so not on the main thread.
- (void)hear:(NSInteger)index into:(ear::Memory &)memory;
@end

/// Dolby Vision’s second layer, piece by piece. In SMPVRemuxPieces.mm.
@interface SMPVRemux (Pieces)
/// Keeps the second picture layer of a profile 7 film for whoever draws it. Before openAudio:.
- (void)keepSecondLayer;
/// What has arrived of it, by piece, or nothing for as long as it adds nothing to the picture.
- (std::shared_ptr<dolby::Store>)secondLayer;
/// Lets go of the pieces that nobody waits for, for when the system wants memory back. The newest stays, and what can't be seen has a limit of its own.
- (void)giveBack;
/// How many bytes of pieces are kept.
@property(nonatomic,readonly) NSUInteger held;
/// The piece that has this moment, in seconds. Once openAudio: has called back.
- (size_t)pieceAt:(double)seconds;
@end

/// Its subtitles, chapters and fonts. In SMPVRemuxWords.mm.
@interface SMPVRemux (Words)
/// The setup of one of the file's own subtitle tracks, pictures included, for drawing over the video.
- (nullable NSString *)subtitleCodec:(NSInteger)index setup:(NSData * _Nullable * _Nullable)setup;
/// Calls add with what has arrived of a track, in milliseconds. seen remembers how much of each piece was already given.
- (void)subtitlesFor:(NSInteger)index except:(NSMutableDictionary<NSNumber *,NSNumber *> *)seen add:(void (^)(NSData *packet,int64_t start,int64_t duration))add;
/// Calls back on the main queue with the file's chapters, in order. None is an answer too.
- (void)loadChapters:(void (^)(NSArray<PPRemuxChapter *> *chapters))completion;
/// Calls back on the main queue with the fonts stored in the file, by name.
- (void)loadFonts:(void (^)(NSDictionary<NSString *,NSData *> *fonts))completion;
@end

NS_ASSUME_NONNULL_END
