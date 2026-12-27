#import <AVFoundation/AVFoundation.h>
#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRemux.h"
#include "FilmSite.h"

/// Converts small films for Apple's player, from a site as slow and awkward as real ones. Only runs when asked:
///     TEST_RUNNER_PPLAY_FILMS=<folder> xcodebuild test … -only-testing:PPlayTests/RemuxTests
/// The folder needs signs.mkv (24 seconds in pieces of six, 2.5 megabits a second, no sound, with the subtitles of
/// signs.ass), signs.ass and soundfirst.mp4 (HEVC, 1080p, after an hour or more of sound).
@interface RemuxTests : XCTestCase <AVPlayerItemLegibleOutputPushDelegate>
@end

@implementation RemuxTests {
    NSURL *_films;
    SMPVRemux *_remux;
    NSURL *_playlist;
    NSURLSession *_session;
    NSMutableDictionary<NSString *,NSNumber *> *_said;      // when Apple's player showed each line
}

- (BOOL)setUpWithError:(NSError **)error {
    NSString *folder=NSProcessInfo.processInfo.environment[@"PPLAY_FILMS"];
    XCTSkipUnless(folder,@"No films");
    _films=[NSURL fileURLWithPath:folder isDirectory:YES];
    _session=[NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    _said=[NSMutableDictionary dictionary];
    return YES;
}
- (void)tearDown {
    [_remux close];
    [_session invalidateAndCancel];
}

- (std::string)read:(NSString *)name {
    NSData *data=[NSData dataWithContentsOfURL:[_films URLByAppendingPathComponent:name]];
    XCTAssertGreaterThan(data.length,0u,@"%@ is missing",name);
    return std::string((const char *)data.bytes,data.length);
}
- (NSURL *)link:(const FilmSite &)site { return [NSURL URLWithString:@(site.link().c_str())]; }

/// Leaves _playlist empty when the film can't be opened.
- (void)open:(NSURL *)film offering:(NSURL *)subtitles {
    _remux=[[SMPVRemux alloc] initWithURL:film headers:nil];
    _remux.warms=YES;
    XCTestExpectation *opened=[self expectationWithDescription:@"opened"];
    [_remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        if (subtitles) [self->_remux offer:subtitles name:@"Offered" language:@"en"];
        [self->_remux openAudio:-1 startAt:0 completion:^(NSURL *playlist,NSString *reason) {
            if (!playlist) NSLog(@"Not opened: %@",reason);
            self->_playlist=playlist;
            [opened fulfill];
        }];
    }];
    [self waitForExpectations:@[opened] timeout:30];
}

- (NSURLSessionDataTask *)ask:(NSString *)name then:(void (^)(NSData *))answer {
    NSURL *link=[NSURL URLWithString:name relativeToURL:_playlist];
    NSURLSessionDataTask *task=[_session dataTaskWithURL:link completionHandler:^(NSData *data,NSURLResponse *,NSError *error) { answer(error ? nil : data); }];
    [task resume];
    return task;
}
/// Nil when it was cut off.
- (NSData *)get:(NSString *)name {
    XCTestExpectation *here=[self expectationWithDescription:name];
    __block NSData *found=nil;
    [self ask:name then:^(NSData *data) { found=data; [here fulfill]; }];
    [self waitForExpectations:@[here] timeout:40];
    return found;
}
- (NSString *)text:(NSString *)name { return [[NSString alloc] initWithData:[self get:name] ?: NSData.data encoding:NSUTF8StringEncoding]; }
- (void)rest:(double)seconds { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }

- (void)testLinesAreThereBeforeAllOfTheirPiece {
    FilmSite site([self read:@"signs.mkv"]);
    site.speed=300000;
    [self open:[self link:site] offering:nil];
    __block NSData *piece=nil;
    XCTestExpectation *whole=[self expectationWithDescription:@"the piece"];
    [self ask:@"v_0.m4s" then:^(NSData *data) { dispatch_async(dispatch_get_main_queue(),^{ piece=data; [whole fulfill]; }); }];
    NSMutableDictionary *seen=[NSMutableDictionary dictionary];
    NSMutableArray<NSNumber *> *starts=[NSMutableArray array];
    void (^look)(void)=^{ [self->_remux subtitlesFor:0 except:seen add:^(NSData *,int64_t start,int64_t) { [starts addObject:@(start)]; }]; };
    for (int i=0;i<200 && !starts.count && !piece;i++) { [self rest:.1]; look(); }
    XCTAssertEqualObjects(starts.firstObject,@500);
    XCTAssertNil(piece,@"The first line came with the end of its piece");
    [self waitForExpectations:@[whole] timeout:30];
    XCTAssertNotNil(piece);
    look();
    XCTAssertEqualObjects(starts,(@[@500,@3000,@3200]),@"Every line once");
}

- (void)testAPieceLeftBehindStopsLoading {
    FilmSite site([self read:@"signs.mkv"]);
    site.speed=300000;
    [self open:[self link:site] offering:nil];
    NSURLSessionDataTask *first=[self ask:@"v_0.m4s" then:^(NSData *) {}];
    [self rest:1];
    [first cancel];
    XCTestExpectation *there=[self expectationWithDescription:@"the other place"];
    __block NSData *piece=nil;
    [self ask:@"v_3.m4s" then:^(NSData *data) { piece=data; [there fulfill]; }];
    [self rest:2];
    XCTAssertEqual((int)site.open,1,@"The first piece still loads");
    [self waitForExpectations:@[there] timeout:30];
    XCTAssertGreaterThan(piece.length,1000000u);
    XCTAssertGreaterThan([self get:@"v_0.m4s"].length,1000000u,@"It can still be had");
}

- (void)testABusySiteGetsThePauseItAsksFor {
    FilmSite site([self read:@"signs.mkv"]);
    [self open:[self link:site] offering:nil];
    XCTAssertGreaterThan([self get:@"v_0.m4s"].length,1000000u);
    const int before=site.asked;
    site.refusals=1000;
    FilmSite *busy=&site;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,5*(int64_t)NSEC_PER_SEC),dispatch_get_main_queue(),^{ busy->refusals=0; });
    XCTAssertGreaterThan([self get:@"v_2.m4s"].length,1000000u);
    XCTAssertLessThan(site.asked-before,7);
    if (site.refusals) [self rest:5];
}

- (void)testASiteThatDoesNotSayHowLongTheFilmIs {
    FilmSite site([self read:@"signs.mkv"]);
    site.hidesLength=true;
    [self open:[self link:site] offering:nil];
    XCTAssertNotNil(_playlist);
    XCTAssertGreaterThan([self get:@"v_3.m4s"].length,1000000u);
}

- (void)testStyledSubtitlesReachApplesPlayerAsText {
    [self open:[_films URLByAppendingPathComponent:@"signs.mkv"] offering:[_films URLByAppendingPathComponent:@"signs.ass"]];
    for (NSString *own : @[@"s0",@"s1"]) {               // the film's own, then the file
        NSString *text=[self text:[own stringByAppendingString:@"_0.vtt"]];
        XCTAssertTrue([text containsString:@"00:00:00.500 --> 00:00:01.500\nFirst\n\n"],@"%@",text);
        XCTAssertTrue([text containsString:@"00:00:03.000 --> 00:00:04.000 line:5%\nTop\n\n"],@"%@",text);
        XCTAssertFalse([text containsString:@"m 0 0"],@"%@",text);
        XCTAssertTrue([[self text:[own stringByAppendingString:@"_1.vtt"]] containsString:@"Eight"]);
    }
    _remux.captionDelay=2;
    XCTAssertTrue([[self text:@"s0_0.vtt"] hasPrefix:@"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:180000,LOCAL:00:00:00.000\n\n"]);
    _remux.captionDelay=-3;
    NSString *early=[self text:@"s1_0.vtt"];
    XCTAssertTrue([early hasPrefix:@"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:0,LOCAL:00:00:03.000\n\n"],@"%@",early);
    XCTAssertTrue([early containsString:@"Eight"],@"What is said at 8 shows at 5");
    _remux.captionDelay=0;
    _remux.captionRate=1.5;
    XCTAssertTrue([[self text:@"s1_0.vtt"] containsString:@"00:00:00.750 --> 00:00:02.250\nFirst\n\n"]);
    XCTAssertTrue([[self text:@"s1_2.vtt"] containsString:@"00:00:12.000 -->"],@"What is said at 8 shows at 12");
    XCTAssertTrue([[self text:@"s0_0.vtt"] containsString:@"00:00:00.500 --> 00:00:01.500\nFirst\n\n"],@"The film's own fit");
}

- (void)testASubtitleFileThatFailsOnceComesLater {
    FilmSite site([self read:@"signs.ass"]);
    site.refusals=1;
    [self open:[_films URLByAppendingPathComponent:@"signs.mkv"] offering:[NSURL URLWithString:@(site.link("signs.ass").c_str())]];
    XCTAssertFalse([[self text:@"s1_0.vtt"] containsString:@"First"]);
    [self rest:5.5];
    XCTAssertTrue([[self text:@"s1_0.vtt"] containsString:@"First"]);
    XCTAssertTrue([[self text:@"s1_1.vtt"] containsString:@"Eight"]);
    XCTAssertEqual((int)site.asked,2);
}

- (void)testAnMP4WithItsSoundFirstIsRecognised {
    _remux=[[SMPVRemux alloc] initWithURL:[_films URLByAppendingPathComponent:@"soundfirst.mp4"] headers:nil];
    XCTestExpectation *known=[self expectationWithDescription:@"known"];
    [_remux inspectFor:^BOOL(const playback::Film &) { return NO; } completion:^(BOOL) { [known fulfill]; }];
    [self waitForExpectations:@[known] timeout:10];
    XCTAssertTrue(_remux.film.known());
    XCTAssertTrue(_remux.film.codec==playback::Film::Codec::HEVC);
    XCTAssertEqual(_remux.film.width,1920);
}

#pragma mark - With Apple's player

- (void)legibleOutput:(AVPlayerItemLegibleOutput *)output didOutputAttributedStrings:(NSArray<NSAttributedString *> *)lines
  nativeSampleBuffers:(NSArray *)buffers forItemTime:(CMTime)time {
    for (NSAttributedString *line in lines) if (!_said[line.string]) _said[line.string]=@(CMTimeGetSeconds(time));
}

/// Plays the first ten seconds, and changes the delay after two of them when asked.
- (void)playWithDelay:(double)delay then:(double)later {
    [self open:[_films URLByAppendingPathComponent:@"signs.mkv"] offering:nil];
    XCTAssertNotNil(_playlist);
    _remux.captionDelay=delay;
    AVPlayerItem *item=[AVPlayerItem playerItemWithURL:_playlist];
    AVPlayer *player=[AVPlayer playerWithPlayerItem:item];
    player.muted=YES;
    AVPlayerItemLegibleOutput *output=[AVPlayerItemLegibleOutput new];
    [output setDelegate:self queue:dispatch_get_main_queue()];
    [item addOutput:output];
    XCTestExpectation *chosen=[self expectationWithDescription:@"subtitles"];
    __block AVMediaSelectionGroup *all=nil;
    [item.asset loadMediaSelectionGroupForMediaCharacteristic:AVMediaCharacteristicLegible completionHandler:^(AVMediaSelectionGroup *group,NSError *) {
        dispatch_async(dispatch_get_main_queue(),^{
            all=group;
            if (group.options.count) [item selectMediaOption:group.options[0] inMediaSelectionGroup:group];
            [chosen fulfill];
        });
    }];
    [self waitForExpectations:@[chosen] timeout:10];
    // macOS 27.4 adds one that it writes down itself.
    NSPredicate *own=[NSPredicate predicateWithBlock:^BOOL(AVMediaSelectionOption *option,NSDictionary *) { return ![option hasMediaCharacteristic:@"public.machine-generated"]; }];
    XCTAssertEqual([all.options filteredArrayUsingPredicate:own].count,1u);
    [player play];
    for (int i=0;i<300 && CMTimeGetSeconds(player.currentTime)<10.5;i++) {
        [self rest:.1];
        if (later==delay || CMTimeGetSeconds(player.currentTime)<2) continue;
        _remux.captionDelay=delay=later;
        [item selectMediaOption:nil inMediaSelectionGroup:all];
        [item selectMediaOption:all.options[0] inMediaSelectionGroup:all];
    }
    [player pause];
    NSLog(@"Lines with a delay of %g: %@",delay,_said);
}

- (void)testApplesPlayerShowsLinesLater {
    [self playWithDelay:2 then:2];
    XCTAssertEqualWithAccuracy(_said[@"First"].doubleValue,2.5,.1);
    XCTAssertEqualWithAccuracy(_said[@"Top"].doubleValue,5,.1);
    XCTAssertEqualWithAccuracy(_said[@"Eight"].doubleValue,10,.1);
}
- (void)testApplesPlayerShowsLinesEarlier {
    [self playWithDelay:-1 then:-1];
    XCTAssertEqualWithAccuracy(_said[@"Top"].doubleValue,2,.1);
    XCTAssertEqualWithAccuracy(_said[@"Eight"].doubleValue,7,.1);
}
- (void)testANewDelayCountsForWhatIsAlreadyLoaded {
    [self playWithDelay:0 then:1.5];
    XCTAssertEqualWithAccuracy(_said[@"First"].doubleValue,.5,.1);
    XCTAssertEqualWithAccuracy(_said[@"Eight"].doubleValue,9.5,.1);
}
@end
