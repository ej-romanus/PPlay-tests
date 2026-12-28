#import <AVFoundation/AVFoundation.h>
#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRemux.h"
#include "FilmSite.h"
#include <sys/resource.h>

/// Plays small films of every kind in Apple's player, the way the app hands them over, and looks at the pictures that come out.
/// Tests/Films/make.sh made them. Their brightness says which second it is.
@interface EveryFormatTests : XCTestCase
@end

@implementation EveryFormatTests {
    SMPVRemux *_remux;
    AVPlayer *_player;
    AVPlayerItemVideoOutput *_output;
    std::unique_ptr<FilmSite> _site;
    BOOL _unnamed, _spare;
    NSInteger _sound;
    int _asked;                              // requests before there was anything to play
}

- (void)tearDown {
    [_player replaceCurrentItemWithPlayerItem:nil];
    _player=nil;
    [_remux close];
    _remux=nil;
    _site.reset();
}

- (std::string)read:(NSString *)name {
    NSString *folder=[[@__FILE__ stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"Films"];
    NSData *data=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
    XCTAssertGreaterThan(data.length,0u,@"%@ is missing",name);
    return std::string((const char *)data.bytes,data.length);
}
- (void)rest:(double)seconds { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }
- (BOOL)wait:(double)seconds until:(BOOL (^)(void))there {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    while (!there()) {
        if (CFAbsoluteTimeGetCurrent()-began>seconds) return NO;
        [self rest:.05];
    }
    return YES;
}

/// NO when it can't be opened, or when Apple's player doesn't get as far as knowing the film.
- (BOOL)open:(NSString *)name {
    NSURL *link=[NSURL URLWithString:@(_site->link(name.UTF8String).c_str())];
    _remux=[[SMPVRemux alloc] initWithURL:link headers:nil];
    _remux.warms=YES;
    _remux.repacks=YES;
    _remux.unnamed=_unnamed;
    __block NSURL *playlist=nil;
    __block NSString *problem=nil;
    __block BOOL done=NO;
    if (_spare) [_remux offerSpare];
    [_remux inspectFor:^BOOL(const playback::Film &) {
        // The app says this once more when it takes over what was read, which may not change what was found out.
        self->_remux.redraws=NO;
        return YES;
    } completion:^(BOOL) {
        [self->_remux openAudio:self->_remux.audioTracks.count ? self->_sound : -1 startAt:0 completion:^(NSURL *found,NSString *reason) { playlist=found; problem=reason; done=YES; }];
    }];
    const BOOL opened=[self wait:40 until:^BOOL{ return done; }];
    // scripts/cloud-run.sh then writes down what every thread waits for, and takes the note away.
    if (!opened && !access("/tmp/pplay-watched",F_OK) && [@(getpid()).stringValue writeToFile:@"/tmp/pplay-stuck" atomically:YES encoding:NSUTF8StringEncoding error:nil])
        [self wait:30 until:^BOOL{ return access("/tmp/pplay-stuck",F_OK)!=0; }];
    XCTAssertTrue(opened,@"%@ never opened",name);
    XCTAssertNotNil(playlist,@"%@: %@",name,problem);
    if (!playlist) return NO;
    _asked=_site->asked;
    XCTAssertFalse([_remux.codecs hasPrefix:@","],@"%@ has no name for its pictures: %@",name,_remux.codecs);
    AVPlayerItem *item=[AVPlayerItem playerItemWithURL:playlist];
    _output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)}];
    [item addOutput:_output];
    _player=[AVPlayer playerWithPlayerItem:item];
    _player.muted=YES;
    [self wait:40 until:^BOOL{ return item.status!=AVPlayerItemStatusUnknown; }];
    XCTAssertEqual(item.status,AVPlayerItemStatusReadyToPlay,@"%@: %@",name,item.error ?: item.errorLog.events.lastObject.errorComment);
    return item.status==AVPlayerItemStatusReadyToPlay;
}

/// Which second the picture on show belongs to, or -1 when none comes.
- (double)secondShown {
    __block CVPixelBufferRef picture=NULL;
    [self wait:20 until:^BOOL{
        picture=[self->_output copyPixelBufferForItemTime:self->_player.currentItem.currentTime itemTimeForDisplay:NULL];
        return picture!=NULL;
    }];
    return picture ? [self secondIn:picture] : -1;
}
- (double)secondIn:(CVPixelBufferRef)picture {
    CVPixelBufferLockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    const auto *line=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(picture,0)+8*CVPixelBufferGetBytesPerRowOfPlane(picture,0);
    double sum=0;
    for (int x=8;x<40;x++) sum+=line[x];
    CVPixelBufferUnlockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    CVPixelBufferRelease(picture);
    return (sum/32-40)/14;
}

/// The same when the film played until just before. The output can then still give a picture from before the jump, so it gets a few
/// seconds to go on to the right one. If that never comes, this is the last one that did.
- (double)secondShownAfterPlaying:(double)wanted {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    __block double shown=[self secondShown];
    const double first=shown;
    [self wait:5 until:^BOOL{
        if (fabs(shown-wanted)<.4) return YES;
        CVPixelBufferRef next=[self->_output copyPixelBufferForItemTime:self->_player.currentItem.currentTime itemTimeForDisplay:NULL];
        if (next) shown=[self secondIn:next];
        return NO;
    }];
    // scripts/cloud-run.sh shows this although the test passes.
    if (FILE *said=first!=shown && !access("/tmp/pplay-watched",F_OK) ? fopen("/tmp/pplay-said","a") : nullptr) {
        fprintf(said,"RESULT the output gave second %.1f before %.1f, for %.1f seconds\n",first,shown,CFAbsoluteTimeGetCurrent()-began);
        fclose(said);
    }
    return shown;
}

- (void)seek:(double)seconds {
    __block BOOL done=NO;
    [_player seekToTime:CMTimeMakeWithSeconds(seconds,600) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero completionHandler:^(BOOL) { done=YES; }];
    XCTAssertTrue([self wait:30 until:^BOOL{ return done; }],@"going to %.1f never ended",seconds);
}

/// Back and forth, and then to its end.
- (void)watch:(NSString *)name long:(double)length {
    if (![self open:name]) return;
    AVPlayerItem *item=_player.currentItem;
    XCTAssertEqualWithAccuracy(item.duration.value/(double)MAX(1,item.duration.timescale),length,.7,@"%@",name);
    XCTAssertGreaterThan(_remux.audioTracks.count,0u,@"%@ has a sound",name);
    for (double at : {7.5,2.5,5.5}) {
        [self seek:at];
        XCTAssertEqualWithAccuracy([self secondShown],floor(at),.4,@"%@ at %.1f",name,at);
    }
    [self seek:length-2];
    __block BOOL ended=NO;
    id watch=[NSNotificationCenter.defaultCenter addObserverForName:AVPlayerItemDidPlayToEndTimeNotification object:item queue:NSOperationQueue.mainQueue
                                                         usingBlock:^(NSNotification *) { ended=YES; }];
    [_player play];
    XCTAssertTrue([self wait:20 until:^BOOL{ return ended || item.status==AVPlayerItemStatusFailed; }] && ended,@"%@ stopped at %.1f: %@",name,CMTimeGetSeconds(item.currentTime),item.error);
    [NSNotificationCenter.defaultCenter removeObserver:watch];
    BOOL sound=NO;
    for (AVPlayerItemTrack *track in item.tracks) sound|=[track.assetTrack.mediaType isEqual:AVMediaTypeAudio];
    XCTAssertTrue(sound,@"%@ plays without its sound",name);
}
- (void)watch:(NSString *)name { [self watch:name redrawn:NO]; }
- (void)watch:(NSString *)name redrawn:(BOOL)redrawn {
    _site=std::make_unique<FilmSite>([self read:name]);
    [self watch:name long:12];
    XCTAssertEqual((BOOL)_remux.film.redrawn,redrawn,@"%@",name);
}

// Pictures that are handed on as they are stored
- (void)testBroadcastWithUnevenKeyframes { [self watch:@"h264.ts"]; }
- (void)testBluRayStream { [self watch:@"hevc.m2ts"]; }
- (void)testFlash { [self watch:@"h264.flv"]; }
- (void)testMP4WithDTS { [self watch:@"dts.mp4"]; }
- (void)testMP4WithTrueHD { [self watch:@"truehd.mp4"]; }
- (void)testMKVThatWasNeverFinished { [self watch:@"unfinished.mkv"]; }

// Pictures that are stored again
- (void)testXvid { [self watch:@"xvid.avi" redrawn:YES]; }
- (void)testWindowsMedia { [self watch:@"wmv2.wmv" redrawn:YES]; }
- (void)testMPEG2 { [self watch:@"mpeg2.mpg" redrawn:YES]; }
/// Its pictures are in two halves of different moments, and the file doesn't say so. Without a repair every other row is another moment's.
- (void)testRepairsHalvesThatNobodyMentioned { [self watchCombs:@"combs.mkv"]; }
/// In a format that Apple's player would show as it is.
- (void)testRepairsHalvesInH264 { [self watchCombs:@"halves.mkv"]; }
- (void)watchCombs:(NSString *)name {
    [self watch:name redrawn:YES];
    [self seek:5.5];
    __block CVPixelBufferRef picture=NULL;
    [self wait:20 until:^BOOL{ return (picture=[self->_output copyPixelBufferForItemTime:self->_player.currentItem.currentTime itemTimeForDisplay:NULL])!=NULL; }];
    XCTAssert(picture);
    if (!picture) return;
    CVPixelBufferLockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    const auto *dots=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(picture,0);
    const size_t row=CVPixelBufferGetBytesPerRowOfPlane(picture,0);
    double next=0,second=0;
    for (size_t y=40;y<140;y++) for (size_t x=40;x<280;x++) {
        next+=abs(dots[y*row+x]-dots[(y+1)*row+x]);
        second+=abs(dots[y*row+x]-dots[(y+2)*row+x]);
    }
    CVPixelBufferUnlockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    CVPixelBufferRelease(picture);
    XCTAssertLessThan(next/24000,second/24000+2);
}
- (void)testVP9 { [self watch:@"vp9.webm" redrawn:YES]; }
- (void)testH264WithTenBits { [self watch:@"deep.mkv" redrawn:YES]; }
- (void)testHEVCWithTwelveBits { [self watch:@"full.mkv" redrawn:YES]; }
// AVPlayer isn't told what they are, because it refused what it was told
- (void)testWithoutNames {
    _unnamed=YES;
    [self watch:@"dts.mp4"];
    [self tearDown];
    [self watch:@"mpeg2.mpg" redrawn:YES];
}
- (void)testProRes {
    _site=std::make_unique<FilmSite>([self read:@"prores.mov"]);
    [self watch:@"prores.mov" long:8];
}
- (void)testAV1 {
    _site=std::make_unique<FilmSite>([self read:@"av1.mkv"]);
    [self watch:@"av1.mkv" long:12];
}

// Films whose index leaves something out. Nobody may have to wait while that is looked up: The Walking Dead S06E16 goes on for six
// minutes after its last picture, and reading through those took 23 seconds, every time.

/// Leaves these seconds out of an MKV's index.
static void hide(std::string &film,double from,double to) {
    size_t at=film.rfind("\x1C\x53\xBB\x6B")+4;
    auto number=[&](bool raw) {
        const auto first=(uint8_t)film[at];
        int length=1;
        while (length<8 && !(first&(0x80>>(length-1)))) length++;
        uint64_t value=raw ? first : first&((0x80>>(length-1))-1);
        for (int i=1;i<length;i++) value=value<<8|(uint8_t)film[at+(size_t)i];
        at+=(size_t)length;
        return value;
    };
    const uint64_t size=number(false);
    for (const size_t end=at+size;at<end;) {
        const size_t start=at;
        const uint64_t name=number(true), length=number(false), next=at+length;
        if (name==0xBB) {
            number(true);
            double time=0;
            for (uint64_t left=number(false);left--;) time=time*256+(uint8_t)film[at++];
            if (time/1000>=from && time/1000<to) film[start]=(char)0xEC;       // padding, which everybody skips
        }
        at=next;
    }
}
/// Seconds 0 to 70 have pictures, and there is sound until 140. It has to start without most of the film, which can be 100 GB.
- (void)watchLong:(NSString *)name film:(std::string)film places:(std::vector<double>)places {
    const size_t whole=film.size();
    _site=std::make_unique<FilmSite>(std::move(film));
    _site->stops=whole*4/10;
    _site->resumes=whole-(300<<10);
    if (![self open:name]) return;
    _site->resumes=0;
    XCTAssertLessThan(_asked,6,@"It asked too often before it could start");
    [self goThrough:places];
}
- (void)watchLong:(std::string)film { [self watchLong:@"longsound.mkv" film:std::move(film) places:{33.5,12.5,58.5,64.5}]; }
- (void)goThrough:(std::vector<double>)places {
    AVPlayerItem *item=_player.currentItem;
    for (double at : places) {
        [self seek:at];
        XCTAssertEqualWithAccuracy([self secondShown],fmod(floor(at),12),.4,@"at %.1f",at);
    }
    // Where the last keyframe is far behind, and on from the pictures into what has none
    __block BOOL ended=NO;
    id watch=[NSNotificationCenter.defaultCenter addObserverForName:AVPlayerItemDidPlayToEndTimeNotification object:item queue:NSOperationQueue.mainQueue
                                                         usingBlock:^(NSNotification *) { ended=YES; }];
    BOOL (^reaches)(double)=^BOOL(double place) {
        return [self wait:30 until:^BOOL{ return CMTimeGetSeconds(item.currentTime)>place || item.status==AVPlayerItemStatusFailed; }] && item.status!=AVPlayerItemStatusFailed;
    };
    for (auto [from,to] : {std::pair(20.,28.),{67.5,80.},{110.,113.}}) {
        [self seek:from];
        [_player play];
        XCTAssertTrue(reaches(to),@"from %.1f it stopped at %.1f: %@",from,CMTimeGetSeconds(item.currentTime),item.error);
    }
    [self seek:138];
    [_player play];
    XCTAssertTrue([self wait:20 until:^BOOL{ return ended || item.status==AVPlayerItemStatusFailed; }] && ended,@"it stopped at %.1f: %@",CMTimeGetSeconds(item.currentTime),item.error);
    [NSNotificationCenter.defaultCenter removeObserver:watch];
}
/// Whoever goes on with a film has the piece from there asked for along with the start, once the film was open before.
- (void)testGoesOnWithoutWaitingForTheIndex {
    [NSFileManager.defaultManager removeItemAtURL:[[NSFileManager.defaultManager URLsForDirectory:NSCachesDirectory inDomains:NSUserDomainMask].firstObject URLByAppendingPathComponent:@"Places"] error:nil];
    _site=std::make_unique<FilmSite>([self read:@"longsound.mkv"]);
    int asked[2]={};
    for (int &each : asked) {
        [_remux close];
        [self rest:.5];
        // Of the start only the first bytes come, so what is asked for now doesn't follow from what it says. Without any,
        // Apple's side doesn't even tell that there is an answer.
        _site->stops=1; _site->resumes=200000; _site->asked=0;
        _remux=[[SMPVRemux alloc] initWithURL:[NSURL URLWithString:@(_site->link("a-film-with-a-name.mkv").c_str())] headers:nil];
        _remux.warms=YES;
        _remux.near=40;
        __block NSURL *playlist=nil;
        [_remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
            [self->_remux openAudio:self->_remux.audioTracks.count ? 0 : -1 startAt:40 completion:^(NSURL *found,NSString *) { playlist=found; }];
        }];
        [self rest:1.5];
        each=_site->asked;
        _site->resumes=0;
        XCTAssertTrue([self wait:20 until:^BOOL{ return playlist!=nil; }]);
    }
    XCTAssertEqual(asked[1],asked[0]+1);
}
/// Add-ons can find subtitles after the film has opened, and the small window and a television show those too.
- (void)testSubtitlesThatAreFoundLaterTakeTheSparePlace {
    _spare=YES;
    _site=std::make_unique<FilmSite>([self read:@"deep.mkv"]);
    _site->others["late.srt"]="1\n00:00:01,000 --> 00:00:02,000\nFound later\n";
    if (![self open:@"deep.mkv"]) return;
    NSURL *playlist=((AVURLAsset *)_player.currentItem.asset).URL;
    const NSInteger option=[_remux subtitleOptionForIndex:(NSInteger)_remux.subtitleTracks.count];
    XCTAssertGreaterThanOrEqual(option,0);
    NSString *(^lines)(void)=^NSString *{
        __block NSString *found=nil;
        NSURL *part=[NSURL URLWithString:[NSString stringWithFormat:@"s%ld_0.vtt",(long)option] relativeToURL:playlist];
        [[NSURLSession.sharedSession dataTaskWithURL:part completionHandler:^(NSData *data,NSURLResponse *,NSError *) {
            NSString *text=[[NSString alloc] initWithData:data ?: NSData.data encoding:NSUTF8StringEncoding];
            dispatch_async(dispatch_get_main_queue(),^{ found=text; });
        }] resume];
        [self wait:20 until:^BOOL{ return found!=nil; }];
        return found;
    };
    NSString *before=lines();
    XCTAssertTrue([before hasPrefix:@"WEBVTT"] && ![before containsString:@"-->"],@"%@",before);
    _remux.lent=[NSURL URLWithString:@(_site->link("late.srt").c_str())];
    NSString *after=lines();
    XCTAssertTrue([after containsString:@"Found later"],@"%@",after);
}
- (void)testSoundThatGoesOnWithoutPictures { [self watchLong:[self read:@"longsound.mkv"]]; }
- (void)testSoundThatGoesOnWithoutPicturesAsItIsStored { _sound=1; [self watchLong:[self read:@"longsound.mkv"]]; }
- (void)testIndexWithAHole {
    std::string film=[self read:@"longsound.mkv"];
    hide(film,3,64);
    [self watchLong:film];
}
- (void)testNoIndex {
    std::string film=[self read:@"longsound.mkv"];
    hide(film,0,1000);
    [self watchLong:film];
}
/// A film that was loaded with a hole in it. The picture before it stays, and then the film goes on.
- (void)testADamagedPlaceIsPlayedOver {
    self.executionTimeAllowance=300;         // a busy Mac's simulator once took more than two minutes, and then nobody hears why
    std::string film=[self read:@"longsound.mkv"];
    size_t at=0;                             // the cluster at 24.9 seconds
    for (int i=0;i<15;i++) at=film.find("\x1F\x43\xB6\x75",at+1);
    film.replace(at-10,4010,4010,'\xFF');
    _site=std::make_unique<FilmSite>(std::move(film));
    if (![self open:@"longsound.mkv"]) return;
    AVPlayerItem *item=_player.currentItem;
    [self seek:22];
    [_player play];
    XCTAssertTrue([self wait:30 until:^BOOL{ return CMTimeGetSeconds(item.currentTime)>29 || item.status==AVPlayerItemStatusFailed; }] && item.status!=AVPlayerItemStatusFailed,
                  @"it stopped at %.1f: %@",CMTimeGetSeconds(item.currentTime),item.error);
    [_player pause];
    [self seek:28.5];
    XCTAssertEqualWithAccuracy([self secondShownAfterPlaying:4],4,.4);
}
/// Not a test: tells what is on show after a jump back, with the damaged film and the whole one, and what the player knows then.
- (void)testWhatIsShownAfterTheDamagedPlace {
    self.executionTimeAllowance=1500;
    self.continueAfterFailure=YES;
    auto say=[](NSString *line) {
        NSLog(@"%@",line);
        if (FILE *said=fopen("/tmp/pplay-said","a")) { fprintf(said,"RESULT %s\n",line.UTF8String); fclose(said); }
    };
    auto newOutput=[&] { return [[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)}]; };
    for (int round=0;round<12;round++) {
        const bool damaged=round%2==0, pulls=round%4>=2;
        std::string film=[self read:@"longsound.mkv"];
        size_t at=0;
        for (int i=0;i<15;i++) at=film.find("\x1F\x43\xB6\x75",at+1);
        if (damaged) film.replace(at-10,4010,4010,'\xFF');
        _site=std::make_unique<FilmSite>(std::move(film));
        if (![self open:@"longsound.mkv"]) { say([NSString stringWithFormat:@"round %d never opened",round]); [self tearDown]; continue; }
        AVPlayerItem *item=_player.currentItem;
        NSMutableString *played=[NSMutableString string];
        __block double last=-2;
        auto look=[&](double wait)->NSString * {
            __block NSString *found=@"none";
            [self wait:wait until:^BOOL{
                CMTime shown=kCMTimeInvalid;
                CVPixelBufferRef picture=[self->_output copyPixelBufferForItemTime:item.currentTime itemTimeForDisplay:&shown];
                if (!picture) return NO;
                found=[NSString stringWithFormat:@"second %.2f of %.3f",[self secondIn:picture],CMTimeGetSeconds(shown)];
                return NO;
            }];
            return found;
        };
        [self seek:22];
        [_player play];
        [self wait:40 until:^BOOL{
            if (pulls) if (CVPixelBufferRef picture=[self->_output copyPixelBufferForItemTime:item.currentTime itemTimeForDisplay:NULL]) {
                const double second=[self secondIn:picture];
                if (fabs(second-last)>.4) [played appendFormat:@" %.0f@%.2f",last=second,CMTimeGetSeconds(item.currentTime)];
            }
            return CMTimeGetSeconds(item.currentTime)>29 || item.status==AVPlayerItemStatusFailed;
        }];
        [_player pause];
        const double paused=CMTimeGetSeconds(item.currentTime);
        [self seek:28.5];
        NSString *first=look(3);
        NSMutableString *ranges=[NSMutableString string];
        for (NSValue *each in item.loadedTimeRanges) [ranges appendFormat:@" %.2f+%.2f",CMTimeGetSeconds(each.CMTimeRangeValue.start),CMTimeGetSeconds(each.CMTimeRangeValue.duration)];
        [self seek:28.5]; NSString *again=look(2);
        [self seek:28.9]; NSString *later=look(2);
        [self seek:30.5]; NSString *thirty=look(2);
        [self seek:28.5]; NSString *back=look(2);
        [item removeOutput:_output];
        _output=newOutput();
        [item addOutput:_output];
        [self seek:28.5]; NSString *fresh=look(3);
        say([NSString stringWithFormat:@"round %d %@%@: paused at %.2f, shows %@ (4 is right). Again: %@. 28.9 (4): %@. 30.5 (6): %@. Back: %@. New output: %@. Loaded%@. Errors: %@. Played:%@",
             round,damaged ? @"damaged" : @"whole",pulls ? @" pulled" : @"",paused,first,again,later,thirty,back,fresh,ranges,item.errorLog.events.lastObject.errorComment ?: @"none",played]);
        [self tearDown];
    }
}
- (void)testBroadcastWithRareKeyframes { [self watchLong:@"rarekeys.ts" film:[self read:@"rarekeys.ts"] places:{28.5,3.5,57.5,64.5}]; }
- (void)testMP4sThatNeedConverting {
    for (NSString *name in @[@"dts.mp4",@"truehd.mp4",@"talk.mp4"]) {
        _site=std::make_unique<FilmSite>([self read:name]);
        SMPVRemux *remux=[[SMPVRemux alloc] initWithURL:[NSURL URLWithString:@(_site->link(name.UTF8String).c_str())] headers:nil];
        __block int answer=-1;
        [remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
            [remux lookForForeignTracks:^(BOOL found) { answer=found; }];
        }];
        XCTAssertTrue([self wait:20 until:^BOOL{ return answer>=0; }]);
        XCTAssertFalse(remux.matroska,@"%@",name);
        XCTAssertEqual(answer,[name isEqual:@"talk.mp4"] ? 0 : 1,@"%@",name);
        [remux close];
    }
}

// Other ways to send a film
- (void)testServerThatOnlySendsAllOfIt {
    _site=std::make_unique<FilmSite>([self read:@"h264.ts"]);
    _site->onlyWhole=true;
    [self watch:@"h264.ts" long:12];
}
- (void)testDASH {
    _site=std::make_unique<FilmSite>([self read:@"film.mpd"]);
    for (NSString *name in @[@"dash_0",@"dash_1"]) {
        _site->others[[name stringByAppendingString:@".mp4"].UTF8String]=[self read:[name stringByAppendingString:@".mp4"]];
        for (int i=1;i<=([name hasSuffix:@"0"] ? 3 : 4);i++) {
            NSString *part=[NSString stringWithFormat:@"%@_%d.m4s",name,i];
            _site->others[part.UTF8String]=[self read:part];
        }
    }
    [self watch:@"film.mpd" long:12];
}
/// Nobody says how long it is, so what came in is all there is.
- (void)testLiveStream {
    _site=std::make_unique<FilmSite>([self read:@"h264.ts"]);
    _site->endless=true;
    _site->speed=25000;                      // a little faster than it plays
    if (![self open:@"live"]) return;
    XCTAssertTrue(_remux.live);
    [_player play];
    __block double shown=-1;
    XCTAssertTrue([self wait:30 until:^BOOL{ return CMTimeGetSeconds(self->_player.currentTime)>1.2; }],@"it doesn't play: %@",_player.currentItem.error);
    shown=[self secondShown];
    XCTAssertGreaterThanOrEqual(shown,.6);
    XCTAssertEqualWithAccuracy(shown,floor(CMTimeGetSeconds(_player.currentTime)),1.4);
}

/// Says how fast the pictures of cost-*.webm are stored again and how much work that is, and keeps what comes out beside them.
/// Runs when asked, like RemuxTests, and only means something while nothing else runs.
- (void)testWhatStoringAgainCosts {
    NSString *folder=NSProcessInfo.processInfo.environment[@"PPLAY_FILMS"];
    XCTSkipUnless(folder,@"No films");
    auto work=[] {
        rusage used{};
        getrusage(RUSAGE_SELF,&used);
        return used.ru_utime.tv_sec+used.ru_stime.tv_sec+(used.ru_utime.tv_usec+used.ru_stime.tv_usec)/1e6;
    };
    for (NSString *name in @[@"cost-1080.webm",@"cost-2160.webm"]) {
        NSURL *film=[[NSURL fileURLWithPath:folder isDirectory:YES] URLByAppendingPathComponent:name];
        if (![film checkResourceIsReachableAndReturnError:nil]) continue;
        SMPVRemux *remux=[[SMPVRemux alloc] initWithURL:film headers:nil];
        __block NSURL *playlist=nil;
        __block BOOL done=NO;
        [remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
            [remux openAudio:-1 startAt:0 completion:^(NSURL *found,NSString *reason) { playlist=found; done=YES; if (!found) NSLog(@"Not opened: %@",reason); }];
        }];
        [self wait:40 until:^BOOL{ return done; }];
        XCTAssertNotNil(playlist);
        if (!playlist) continue;
        XCTAssertTrue(remux.film.redrawn);
        NSURL *pictures=[NSURL URLWithString:@"v.m3u8" relativeToURL:playlist];
        NSString *list=[NSString stringWithContentsOfURL:pictures encoding:NSUTF8StringEncoding error:nil];
        NSMutableData *all=[NSMutableData dataWithContentsOfURL:[NSURL URLWithString:@"v.mp4" relativeToURL:playlist]];
        const double began=CFAbsoluteTimeGetCurrent(), worked=work();
        double length=0;
        for (NSString *line in [list componentsSeparatedByString:@"\n"]) {
            if ([line hasPrefix:@"#EXTINF:"]) length+=[line substringFromIndex:8].doubleValue;
            if (![line hasSuffix:@".m4s"]) continue;
            NSData *piece=[NSData dataWithContentsOfURL:[NSURL URLWithString:line relativeToURL:playlist]];
            XCTAssertGreaterThan(piece.length,0u,@"%@",line);
            if (piece) [all appendData:piece];
        }
        const double took=CFAbsoluteTimeGetCurrent()-began, cost=work()-worked;
        XCTAssertGreaterThan(length,0);
        NSLog(@"Cost of %@: %.1f s of film in %.2f s, %.1f times as fast as it plays, %.0f%% of one core while it plays, %.1f Mb/s",
              name,length,took,length/took,100*cost/length,all.length*8/length/1e6);
        [all writeToURL:[film.URLByDeletingPathExtension URLByAppendingPathExtension:@"mp4"] atomically:YES];
        [remux close];
    }
}
@end
