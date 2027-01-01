#import "PPRemux.h"
#import "Mp4Probe.h"
#import "PPSoundPlaces.h"
#import "SMPVDecoders.h"
#import "SMPVDolbyTrack.h"
#import "Shaders/PPSecondLayer.h"
#import "SMPVRemux.h"
#import "SMPVSubtitles.h"

@implementation PPFilmInfo
- (instancetype)initWithFilm:(const playback::Film &)film {
    if ((self=[super init])) {
        using Film=playback::Film;
        const Film::Codec codec=film.known() ? film.codec : Film::Codec::Other;
        _codec=codec==Film::Codec::H264 ? PPFilmCodecH264 : codec==Film::Codec::HEVC ? PPFilmCodecHEVC : codec==Film::Codec::AV1 ? PPFilmCodecAV1 : PPFilmCodecOther;
        _light=film.light==Film::Light::PQ ? PPFilmLightPQ : film.light==Film::Light::HLG ? PPFilmLightHLG : PPFilmLightSDR;
        _width=film.width; _height=film.height; _bits=film.bits; _dolbyProfile=film.dolby;
        _subsampled=film.subsampled; _interlaced=film.interlaced; _halves=film.halves; _atmos=film.raised; _playlist=film.playlist; _turned=film.turned; _redrawn=film.redrawn;
    }
    return self;
}
@end

@implementation PPRemuxTrack
- (instancetype)initWithName:(NSString *)name language:(NSString *)language codec:(NSString *)codec usual:(BOOL)usual forced:(BOOL)forced
                  commentary:(BOOL)commentary deaf:(BOOL)deaf described:(BOOL)described original:(BOOL)original channels:(NSInteger)channels {
    if ((self=[super init])) {
        _name=[name copy]; _language=[language copy]; _codec=[codec copy]; _usual=usual; _forced=forced; _channels=channels;
        _commentary=commentary; _deaf=deaf; _described=described; _original=original;
    }
    return self;
}
@end

@implementation PPRemuxChapter
- (instancetype)initWithTitle:(NSString *)title start:(double)start {
    if ((self=[super init])) { _title=[title copy]; _start=start; }
    return self;
}
@end

@implementation PPRemux { SMPVRemux *_remux; }

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if ((self=[super init])) _remux=[[SMPVRemux alloc] initWithURL:url headers:headers];
    return self;
}
- (void)dealloc { [_remux close]; }

- (double)near { return _remux.near; }
- (void)setNear:(double)near { _remux.near=near; }
- (BOOL)warms { return _remux.warms; }
- (void)setWarms:(BOOL)warms { _remux.warms=warms; }
- (BOOL)flat { return _remux.flat; }
- (void)setFlat:(BOOL)flat { _remux.flat=flat; }
- (NSInteger)receiver { return _remux.receiver; }
- (void)setReceiver:(NSInteger)receiver { _remux.receiver=receiver; }
- (BOOL)receiverIsApple { return _remux.receiverIsApple; }
- (void)setReceiverIsApple:(BOOL)is { _remux.receiverIsApple=is; }
- (BOOL)canSimplify { return _remux.canSimplify; }
- (BOOL)offersSound { return _remux.offersSound; }
- (BOOL)hidesSounds { return _remux.hidesSounds; }
- (void)setHidesSounds:(BOOL)hides { _remux.hidesSounds=hides; }
- (BOOL)unnamed { return _remux.unnamed; }
- (void)setUnnamed:(BOOL)unnamed { _remux.unnamed=unnamed; }
- (BOOL)trusts { return _remux.trusts; }
- (void)setTrusts:(BOOL)trusts { _remux.trusts=trusts; }
- (BOOL)repacks { return _remux.repacks; }
- (void)setRepacks:(BOOL)repacks { _remux.repacks=repacks; }
+ (BOOL)decodesDeepH264 { return SMPVHasDeepH264(); }
- (BOOL)redraws { return _remux.redraws; }
- (void)setRedraws:(BOOL)redraws { _remux.redraws=redraws; }
- (double)captionDelay { return _remux.captionDelay; }
- (void)setCaptionDelay:(double)delay { _remux.captionDelay=delay; }
- (double)captionRate { return _remux.captionRate; }
- (void)setCaptionRate:(double)rate { _remux.captionRate=rate; }

- (void)inspectWanting:(BOOL (^)(PPFilmInfo *))wants completion:(void (^)(BOOL))completion {
    [_remux inspectFor:^BOOL(const playback::Film &film) { return wants([[PPFilmInfo alloc] initWithFilm:film]); } completion:completion];
}
- (PPFilmInfo *)film { return [[PPFilmInfo alloc] initWithFilm:_remux.film]; }
- (BOOL)matroska { return _remux.matroska; }
- (NSArray<PPRemuxTrack *> *)audioTracks { return _remux.audioTracks ?: @[]; }
- (NSArray<PPRemuxTrack *> *)subtitleTracks { return _remux.subtitleTracks ?: @[]; }

- (void)lookForForeignTracks:(void (^)(BOOL))completion { [_remux lookForForeignTracks:completion]; }
- (void)loadChapters:(void (^)(NSArray<PPRemuxChapter *> *))completion { [_remux loadChapters:completion]; }
- (void)offer:(NSURL *)file name:(NSString *)name language:(NSString *)language { [_remux offer:file name:name language:language]; }
- (void)offerSpare { [_remux offerSpare]; }
- (NSURL *)lent { return _remux.lent; }
- (void)setLent:(NSURL *)file { _remux.lent=file; }
- (void)openAudio:(NSInteger)index startAt:(double)seconds completion:(void (^)(NSURL *))completion {
    [_remux openAudio:index startAt:seconds completion:^(NSURL *playlist,NSString *reason) {
        self->_problem=[reason copy];
        completion(playlist);
    }];
}
- (NSString *)made {
    NSMutableArray<NSString *> *refused=[NSMutableArray array];
    for (NSString *codec in [_remux.codecs componentsSeparatedByString:@","])
        if (codec.length && ![AVURLAsset isPlayableExtendedMIMEType:[NSString stringWithFormat:@"video/mp4; codecs=\"%@\"",codec]]) [refused addObject:codec];
    NSString *made=_remux.made ?: @"nothing yet";
    return refused.count ? [made stringByAppendingFormat:@", unknown here: %@",[refused componentsJoinedByString:@" "]] : made;
}
- (double)framesPerSecond { return _remux.framesPerSecond; }
- (double)megabits { return _remux.megabits; }
- (double)givenMegabits { return _remux.givenMegabits; }
- (BOOL)raised { return _remux.raised; }
- (BOOL)hasHeight:(NSInteger)index { return [_remux hasHeight:index]; }
- (void)setSound:(PPSoundLook)look delay:(double)seconds { [_remux setSound:PPShape(look) delay:seconds]; }
- (BOOL)canShape:(NSInteger)index { return [_remux canShape:index]; }
- (NSInteger)audioOptionForIndex:(NSInteger)index { return [_remux audioOptionForIndex:index]; }
- (NSInteger)subtitleOptionForIndex:(NSInteger)index { return [_remux subtitleOptionForIndex:index]; }

- (NSArray<NSNumber *> *)lineStartsOfSubtitle:(NSInteger)index {
    NSMutableArray<NSNumber *> *starts=[NSMutableArray array];
    const BOOL pictures=index>=0 && index<(NSInteger)self.subtitleTracks.count && [self.subtitleTracks[(NSUInteger)index].codec containsString:@"PGS"];
    [_remux subtitlesFor:index except:[NSMutableDictionary dictionary] add:^(NSData *packet,int64_t start,__unused int64_t duration) {
        const uint8_t *data=(const uint8_t *)packet.bytes;
        // Picture subtitles say with a packet of their own that the last line is over. It places no pictures.
        if (!packet.length || (pictures && packet.length>13 && data[0]==0x16 && !data[13])) return;
        [starts addObject:@(start/1000.)];
    }];
    return starts;
}
- (void)hear:(NSInteger)index with:(PPEar *)ear { [_remux hear:index into:*PPMemory(ear)]; }

- (BOOL)arriving { return _remux.arriving; }
- (BOOL)asking { return _remux.asking; }
- (BOOL)repeats { return _remux.repeats; }
- (double)silent { return _remux.silent; }
- (void)renew:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers { [_remux renew:url headers:headers]; }
- (void)explain:(void (^)(NSString *))done { [_remux explain:^(NSString *words) { dispatch_async(dispatch_get_main_queue(),^{ done(words); }); }]; }
- (NSString *)account { return [_remux account]; }
- (BOOL)answered { return _remux.answered; }
- (NSInteger)hung { return _remux.hung; }
- (double)answer { return _remux.answer; }
- (BOOL)live { return _remux.live; }
- (BOOL)cutOff { return _remux.cutOff; }
- (void)giveBack { [_remux giveBack]; }
- (NSUInteger)held { return _remux.held; }
- (void)close { [_remux close]; }

- (void)keepSecondLayer { [_remux keepSecondLayer]; }
- (PPSecondLayer *)secondLayerAbove:(AVPlayerLayer *)layer fps:(double)fps {
    return _remux.convertsDolby ? [[PPSecondLayer alloc] initWithRemux:_remux above:layer fps:fps] : nil;
}

+ (SMPVSubtitles *)subtitlesForPlayer:(AVPlayer *)player remux:(PPRemux *)remux fonts:(NSString *)folder {
    return [[SMPVSubtitles alloc] initWithPlayer:player remux:remux ? remux->_remux : nil fonts:folder];
}
+ (BOOL)knowsTracksOfItem:(AVPlayerItem *)item {
    for (AVPlayerItemTrack *track in item.tracks) if (!track.assetTrack.formatDescriptions.count) return NO;
    return item.tracks.count>0;
}
+ (NSInteger)dolbyProfileOfItem:(AVPlayerItem *)item { return SMPVDolbyTrackProfile(item); }
static CMFormatDescriptionRef SoundOf(AVPlayerItem *item) {
    for (AVPlayerItemTrack *track in item.tracks)
        if (track.enabled && [track.assetTrack.mediaType isEqual:AVMediaTypeAudio])
            return (__bridge CMFormatDescriptionRef)track.assetTrack.formatDescriptions.firstObject;
    return nullptr;
}
+ (AudioFormatID)soundOfItem:(AVPlayerItem *)item {
    CMFormatDescriptionRef sound=SoundOf(item);
    return sound ? CMFormatDescriptionGetMediaSubType(sound) : 0;
}
+ (BOOL)hasHeightInItem:(AVPlayerItem *)item { return [self hasHeightInSound:SoundOf(item)]; }
+ (BOOL)hasHeightInSound:(CMFormatDescriptionRef)sound {
    // Only Dolby Digital Plus says so here. The older one's setup can look the same by chance.
    if (!sound || CMFormatDescriptionGetMediaSubType(sound)>>16!='ec') return NO;
    NSDictionary *atoms=(__bridge NSDictionary *)CMFormatDescriptionGetExtension(sound,kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms);
    id setup=[atoms isKindOfClass:NSDictionary.class] ? atoms[@"dec3"] : nil;
    if (![setup isKindOfClass:NSData.class]) {
        size_t size=0;
        const void *cookie=CMAudioFormatDescriptionGetMagicCookie(sound,&size);
        setup=cookie ? [NSData dataWithBytes:cookie length:size] : nil;
    }
    // As the file has it, in a box.
    const uint32_t size=CFSwapInt32HostToBig((uint32_t)[setup length]+8);
    NSMutableData *box=[NSMutableData dataWithBytes:&size length:4];
    [box appendBytes:"dec3" length:4];
    if (setup) [box appendData:setup];
    return mp4::raised((const uint8_t *)box.bytes,box.length);
}
@end
