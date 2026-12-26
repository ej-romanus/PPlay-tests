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
    BOOL _unnamed;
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
    [_remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [self->_remux openAudio:self->_remux.audioTracks.count ? 0 : -1 startAt:0 completion:^(NSURL *found,NSString *reason) { playlist=found; problem=reason; done=YES; }];
    }];
    const BOOL opened=[self wait:40 until:^BOOL{ return done; }];
    // scripts/cloud-run.sh then writes down what every thread waits for, and takes the note away.
    if (!opened && !access("/tmp/pplay-watched",F_OK) && [@(getpid()).stringValue writeToFile:@"/tmp/pplay-stuck" atomically:YES encoding:NSUTF8StringEncoding error:nil])
        [self wait:30 until:^BOOL{ return access("/tmp/pplay-stuck",F_OK)!=0; }];
    XCTAssertTrue(opened,@"%@ never opened",name);
    XCTAssertNotNil(playlist,@"%@: %@",name,problem);
    if (!playlist) return NO;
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
    if (!picture) return -1;
    CVPixelBufferLockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    const auto *line=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(picture,0)+8*CVPixelBufferGetBytesPerRowOfPlane(picture,0);
    double sum=0;
    for (int x=8;x<40;x++) sum+=line[x];
    CVPixelBufferUnlockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    CVPixelBufferRelease(picture);
    return (sum/32-40)/14;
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
