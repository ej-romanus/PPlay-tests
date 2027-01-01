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

/// Remembers of each moment of one film how loud voices were, and whether somebody spoke, so that subtitles can be put where
/// people talk. Safe from any thread. What goes into it is in SoundEar.h.
@interface PPEar : NSObject
/// Floats in decibels, fifty for each second of the film. One that is no number wasn't heard yet.
@property(nonatomic,readonly) NSData *levels;
/// The same moments: how likely a neural network thinks it that somebody spoke, from 0 to 1. Empty without the network.
@property(nonatomic,readonly) NSData *voices;
@end

/// Does it where samples can be reached on their way out: at mpv's sound output, and in Apple's player for MP4 files. MKV
/// files get theirs there while they are repackaged.
@interface PPSound : NSObject
/// Safe from any thread. Heard within a tenth of a second or so.
@property(class) PPSoundLook look;
/// Takes its place in front of mpv's output. Once is enough.
+ (void)connect;
/// Another film begins, so what was learned about the last one no longer counts.
+ (void)forget;
/// From now on ear hears what mpv plays. It says where in the film its sound is right now, and how fast it plays. After a
/// jump that has to be said again.
+ (void)hearWith:(PPEar *)ear at:(double)seconds speed:(double)speed NS_SWIFT_NAME(hear(with:at:speed:));
+ (void)stopHearing;
/// For an AVPlayerItem that plays one of these. It follows look from then on, in all but the mixing down.
/// ear hears it too, if there is one.
+ (nullable AVAudioMix *)mixForTracks:(NSArray<AVAssetTrack *> *)tracks ear:(nullable PPEar *)ear NS_SWIFT_NAME(mix(for:ear:));
@end

NS_ASSUME_NONNULL_END
