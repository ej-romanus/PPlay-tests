#import <AVFoundation/AVFoundation.h>

NS_ASSUME_NONNULL_BEGIN

/// What the viewer wants done to the sound.
typedef struct {
    BOOL voices;        // clearer speech
    BOOL night;         // loud parts softer, quiet ones louder
    BOOL level;         // every film about as loud
    BOOL bass;
    BOOL stereo;        // surround mixed down here instead of by the system
    BOOL spatial;       // headphones may spread stereo around the listener
    float boost;        // above 1 for more than full volume
} PPSoundLook;

/// Does it where samples can be reached on their way out: at mpv's sound output, and in Apple's player for MP4 files. MKV
/// files get theirs there while they are repackaged.
@interface PPSound : NSObject
/// Safe from any thread. Heard within a tenth of a second or so.
@property(class) PPSoundLook look;
/// Takes its place in front of mpv's output. Once is enough.
+ (void)connect;
/// Another film begins, so what was learned about the last one no longer counts.
+ (void)forget;
/// For an AVPlayerItem that plays one of these. It follows look from then on, in all but the mixing down.
+ (nullable AVAudioMix *)mixForTracks:(NSArray<AVAssetTrack *> *)tracks NS_SWIFT_NAME(mix(for:));
@end

NS_ASSUME_NONNULL_END
