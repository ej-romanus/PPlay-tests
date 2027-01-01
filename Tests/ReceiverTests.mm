#import <AVFoundation/AVFoundation.h>
#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRemux.h"
#include "FilmSite.h"

/// The lists for televisions and speakers that get a film through AirPlay. Apple's player here stands in for theirs: it can't show what each of them takes, but
/// it follows the same rules, and a list that it refuses nobody else plays either.
@interface ReceiverTests : XCTestCase
@end

@implementation ReceiverTests {
    SMPVRemux *_remux;
    NSURL *_playlist;
    AVPlayer *_player;
    AVPlayerItemVideoOutput *_output;
    std::unique_ptr<FilmSite> _site;
    void (^_before)(SMPVRemux *);            // what is set before the film opens
}

- (void)tearDown {
    [_player replaceCurrentItemWithPlayerItem:nil];
    _player=nil;
    [_remux close];
    _remux=nil;
    _output=nil;             // XCTest keeps this object, and too many of those leave later films without a picture
    _site.reset();
}

- (std::string)read:(NSString *)name {
    NSString *folder=[[@__FILE__ stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"Films"];
    NSData *data=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
    XCTAssertGreaterThan(data.length,0u,@"%@ is missing",name);
    return std::string((const char *)data.bytes,data.length);
}
- (BOOL)wait:(double)seconds until:(BOOL (^)(void))there {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    while (!there()) {
        if (CFAbsoluteTimeGetCurrent()-began>seconds) return NO;
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.05]];
    }
    return YES;
}

- (BOOL)open:(NSString *)name film:(std::string)film for:(NSInteger)receiver {
    [self tearDown];
    _site=std::make_unique<FilmSite>(std::move(film));
    _remux=[[SMPVRemux alloc] initWithURL:[NSURL URLWithString:@(_site->link(name.UTF8String).c_str())] headers:nil];
    _remux.warms=YES;
    _remux.repacks=YES;
    _remux.receiver=receiver;
    if (_before) _before(_remux);
    __block NSURL *playlist=nil;
    __block NSString *problem=nil;
    __block BOOL done=NO;
    [_remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [self->_remux openAudio:self->_remux.audioTracks.count ? 0 : -1 startAt:0 completion:^(NSURL *found,NSString *reason) { playlist=found; problem=reason; done=YES; }];
    }];
    XCTAssertTrue([self wait:40 until:^BOOL{ return done; }],@"%@ never opened",name);
    XCTAssertNotNil(playlist,@"%@: %@",name,problem);
    _playlist=playlist;
    return playlist!=nil;
}
- (BOOL)open:(NSString *)name for:(NSInteger)receiver { return [self open:name film:[self read:name] for:receiver]; }

/// The whole answer to a request, as it comes: its head and what follows. Nothing here hangs up before that, because it would be taken for a visitor that left.
- (std::string)ask:(NSString *)name with:(std::string)verb and:(std::string)more {
    const int fd=socket(AF_INET,SOCK_STREAM,0);
    sockaddr_in a{};
    a.sin_family=AF_INET; a.sin_addr.s_addr=htonl(INADDR_LOOPBACK); a.sin_port=htons((uint16_t)_playlist.port.intValue);
    const timeval silence{20,0};
    setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&silence,sizeof silence);
    std::string all;
    if (!connect(fd,(sockaddr *)&a,sizeof a)) {
        NSString *path=[_playlist.path.stringByDeletingLastPathComponent stringByAppendingPathComponent:name];
        const std::string request=verb+" "+path.UTF8String+" HTTP/1.1\r\nHost: here\r\n"+more+"\r\n";
        send(fd,request.data(),request.size(),0);
        char part[65536];
        size_t begins=0, length=0;
        // Signs of life alone don't count as an answer.
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        for (ssize_t n;CFAbsoluteTimeGetCurrent()-began<30 && (n=recv(fd,part,sizeof part,0))>0;) {
            all.append(part,(size_t)n);
            if (!begins) {
                const size_t end=all.find("\r\n\r\n");
                if (end==std::string::npos) continue;
                begins=end+4;
                const size_t said=all.find("Content-Length: ");
                length=verb=="HEAD" ? begins : said<end ? begins+(size_t)atoll(all.c_str()+said+16) : 0;
            }
            if (length ? all.size()>=length : all.size()>begins+4 && !all.compare(all.size()-5,5,"0\r\n\r\n")) break;
        }
    }
    close(fd);
    return all;
}
- (NSString *)text:(NSString *)name {
    __block NSString *text=nil;
    __block BOOL done=NO;
    [[NSURLSession.sharedSession dataTaskWithURL:[NSURL URLWithString:name relativeToURL:_playlist] completionHandler:^(NSData *data,NSURLResponse *,NSError *) {
        text=[[NSString alloc] initWithData:data ?: NSData.data encoding:NSUTF8StringEncoding];
        dispatch_async(dispatch_get_main_queue(),^{ done=YES; });
    }] resume];
    XCTAssertTrue([self wait:40 until:^BOOL{ return done; }],@"%@ never came",name);
    return text;
}
/// The lines of the list that have something in them.
- (NSArray<NSString *> *)lines:(NSString *)with {
    return [[[self text:@"master.m3u8"] componentsSeparatedByString:@"\n"] filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSString *line,NSDictionary *) { return [line containsString:with]; }]];
}

/// Which second the picture on show belongs to. Its brightness says so.
- (double)secondShown {
    __block CVPixelBufferRef picture=NULL;
    [self wait:20 until:^BOOL{ return (picture=[self->_output copyPixelBufferForItemTime:self->_player.currentItem.currentTime itemTimeForDisplay:NULL])!=NULL; }];
    if (!picture) return -1;
    CVPixelBufferLockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    const auto *line=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(picture,0)+8*CVPixelBufferGetBytesPerRowOfPlane(picture,0);
    double sum=0;
    for (int x=8;x<40;x++) sum+=line[x];
    CVPixelBufferUnlockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
    CVPixelBufferRelease(picture);
    return (sum/32-40)/14;
}
/// Opens it in Apple's player, jumps, and goes on from there until pictures and sound have come for a while.
- (void)play:(NSString *)name {
    AVPlayerItem *item=[AVPlayerItem playerItemWithURL:_playlist];
    _output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)}];
    [item addOutput:_output];
    _player=[AVPlayer playerWithPlayerItem:item];
    _player.muted=YES;
    [self wait:40 until:^BOOL{ return item.status!=AVPlayerItemStatusUnknown; }];
    XCTAssertEqual(item.status,AVPlayerItemStatusReadyToPlay,@"%@ for %ld: %@ %@",name,(long)_remux.receiver,item.error,item.errorLog.events.lastObject.errorComment);
    if (item.status!=AVPlayerItemStatusReadyToPlay) return;
    for (double at : {7.5,2.5}) {
        __block BOOL there=NO;
        [_player seekToTime:CMTimeMakeWithSeconds(at,600) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero completionHandler:^(BOOL) { there=YES; }];
        XCTAssertTrue([self wait:30 until:^BOOL{ return there; }]);
        XCTAssertEqualWithAccuracy([self secondShown],floor(at),.4,@"%@ for %ld",name,(long)_remux.receiver);
    }
    [_player play];
    // Over the seam between two pieces
    XCTAssertTrue([self wait:30 until:^BOOL{ return CMTimeGetSeconds(item.currentTime)>6 || item.status==AVPlayerItemStatusFailed; }] && item.status!=AVPlayerItemStatusFailed,
                  @"%@ for %ld stopped at %.1f: %@",name,(long)_remux.receiver,CMTimeGetSeconds(item.currentTime),item.error);
    BOOL sound=NO, picture=NO;
    for (AVPlayerItemTrack *track in item.tracks) {
        sound|=[track.assetTrack.mediaType isEqual:AVMediaTypeAudio];
        picture|=[track.assetTrack.mediaType isEqual:AVMediaTypeVideo];
    }
    XCTAssertTrue(sound,@"%@ plays without its sound",name);
    XCTAssertTrue(picture,@"%@ plays without its pictures",name);
}

#pragma mark - What they play

- (void)testEveryListPlays {
    // DTS, which nobody else knows, and AC-3 in 5.1, which goes out as it is as well
    for (NSString *name in @[@"dts.mp4",@"hevc.m2ts"]) for (NSInteger receiver : {1,2,3}) if ([self open:name for:receiver]) [self play:name];
}
/// Its pictures are stored again for everybody.
- (void)testWhatHasToBeRedrawnPlaysToo {
    for (NSInteger receiver : {1,2,3}) if ([self open:@"mpeg2.mpg" for:receiver]) [self play:@"mpeg2.mpg"];
}
- (void)testSoundOptionsAreHeardInEveryGroup {
    _before=^(SMPVRemux *remux) {
        shape::Look look;
        look.night=true;
        [remux setSound:look delay:.1];
    };
    if (![self open:@"talk.mkv" for:1]) return;
    XCTAssertTrue(_remux.offersSound);
    [self play:@"talk.mkv"];
}

#pragma mark - What the lists say

- (void)testAReceiverGetsAACBesideTheFilmsOwnSound {
    if (![self open:@"dts.mp4" for:1]) return;
    XCTAssertFalse(_remux.offersSound);
    NSArray<NSString *> *versions=[self lines:@"#EXT-X-STREAM-INF"], *sounds=[self lines:@"TYPE=AUDIO"];
    XCTAssertEqual(versions.count,2u,@"%@",versions);
    XCTAssertEqual(sounds.count,2u,@"Without options nothing but the film's sound is offered: %@",sounds);
    if (versions.count!=2 || sounds.count!=2) return;
    XCTAssertTrue([versions[0] containsString:@"fLaC\""] && [versions[0] containsString:@"SCORE=2.0"],@"%@",versions[0]);
    XCTAssertTrue([versions[1] containsString:@",mp4a.40.2\""] && [versions[1] containsString:@"SCORE=1.0"] && ![versions[1] containsString:@"fLaC"],@"%@",versions[1]);
    for (NSString *sound in sounds) XCTAssertTrue([sound containsString:@"URI="],@"Its sound is never inside the pictures' pieces: %@",sound);
}
- (void)testWhatIsAACAlreadyIsOfferedOnce {
    if (![self open:@"h264.ts" for:1]) return;
    XCTAssertEqual([self lines:@"#EXT-X-STREAM-INF"].count,1u);
    XCTAssertEqual([self lines:@"TYPE=AUDIO"].count,1u);
}
- (void)testTheSecondListSaysAsLittleAsItCan {
    if (![self open:@"voice.mkv" for:2]) return;
    XCTAssertEqual([self lines:@"#EXT-X-STREAM-INF"].count,1u);
    XCTAssertTrue([[self lines:@"#EXT-X-STREAM-INF"].firstObject containsString:@",mp4a.40.2\""]);
    XCTAssertEqual([self lines:@"TYPE=AUDIO"].count,1u);
    XCTAssertTrue([[self lines:@"TYPE=AUDIO"].firstObject containsString:@"CHANNELS=\"2\""]);
    XCTAssertEqual([self lines:@"TYPE=SUBTITLES"].count,0u);
}
/// HDR with ten bits becomes what every television shows. What is that already is copied.
- (void)testTheThirdListIsH264 {
    if (![self open:@"greys.mp4" for:3]) return;
    XCTAssertTrue(_remux.canSimplify);
    NSString *version=[self lines:@"#EXT-X-STREAM-INF"].firstObject;
    XCTAssertTrue([version containsString:@"avc1."],@"%@",version);
    XCTAssertFalse([version containsString:@"VIDEO-RANGE"],@"%@",version);
    if (![self open:@"dts.mp4" for:3]) return;
    XCTAssertTrue(_remux.canSimplify);
    XCTAssertFalse(_remux.film.redrawn);
    XCTAssertEqualObjects([[_remux.codecs componentsSeparatedByString:@","] lastObject],@"mp4a.40.2");
}
- (void)testThisDevicesOwnListStaysAsItWas {
    if (![self open:@"dts.mp4" for:0]) return;
    XCTAssertTrue(_remux.offersSound);
    XCTAssertEqual([self lines:@"#EXT-X-STREAM-INF"].count,1u);
    XCTAssertFalse([[self text:@"master.m3u8"] containsString:@"SCORE"]);
    XCTAssertTrue([[self text:@"master.m3u8"] containsString:@"GROUP-ID=\"audio\""]);
}

#pragma mark - How they are served

- (void)testPartsAndLengths {
    if (![self open:@"dts.mp4" for:1]) return;
    const std::string whole=[self ask:@"v.mp4" with:"GET" and:""];
    const std::string film=whole.substr(whole.find("\r\n\r\n")+4);
    XCTAssertTrue(whole.find("Accept-Ranges: bytes")!=std::string::npos);
    const std::string two=[self ask:@"v.mp4" with:"GET" and:"Range: bytes=4-7\r\n"];
    XCTAssertTrue(two.find("HTTP/1.1 206")==0 && two.find("Content-Range: bytes 4-7/"+std::to_string(film.size()))!=std::string::npos,@"%s",two.c_str());
    XCTAssertTrue(two.substr(two.find("\r\n\r\n")+4)==film.substr(4,4));
    XCTAssertTrue([self ask:@"v.mp4" with:"GET" and:"Range: bytes=99999999-\r\n"].find("HTTP/1.1 416")==0);
    // The first time it may still arrive. After that all of it is there, and says how long it is.
    [self ask:@"v_0.m4s" with:"GET" and:""];
    const std::string head=[self ask:@"v_0.m4s" with:"HEAD" and:""];
    XCTAssertTrue(head.find("Content-Length: ")!=std::string::npos,@"%s",head.c_str());
    XCTAssertTrue(head.size()==head.find("\r\n\r\n")+4,@"HEAD has no body");
}
/// One that asks and then takes nothing. The others, and the iPad itself, go on. The sound is noise, so that a piece of it is far more than
/// the system keeps for a visitor that reads nothing.
- (void)testAStuckVisitorHoldsNobodyUp {
    if (![self open:@"noise.mkv" for:1]) return;
    std::vector<int> stuck;
    for (NSString *name in @[@"v_0.m4s",@"a0_0.m4s",@"a0_1.m4s",@"a1_0.m4s",@"a1_1.m4s"]) {
        const int fd=socket(AF_INET,SOCK_STREAM,0), room=2048;
        setsockopt(fd,SOL_SOCKET,SO_RCVBUF,&room,sizeof room);
        sockaddr_in a{};
        a.sin_family=AF_INET; a.sin_addr.s_addr=htonl(INADDR_LOOPBACK); a.sin_port=htons((uint16_t)_playlist.port.intValue);
        connect(fd,(sockaddr *)&a,sizeof a);
        const std::string request="GET "+std::string([_playlist.path.stringByDeletingLastPathComponent stringByAppendingPathComponent:name].UTF8String)+" HTTP/1.1\r\n\r\n";
        send(fd,request.data(),request.size(),0);
        stuck.push_back(fd);
    }
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    for (NSString *name in @[@"v_0.m4s",@"a0_0.m4s",@"a0_1.m4s",@"a0_2.m4s",@"a1_0.m4s",@"a1_1.m4s"]) {
        const std::string all=[self ask:name with:"GET" and:""];
        XCTAssertGreaterThan(all.size(),[name hasPrefix:@"a0"] ? 1500000u : 1000u,@"%@",name);
        XCTAssertTrue(all.find("Content-Length: ")!=std::string::npos || (all.size()>5 && !all.compare(all.size()-5,5,"0\r\n\r\n")),@"%@ isn't whole",name);
    }
    XCTAssertLessThan(CFAbsoluteTimeGetCurrent()-began,15);
    for (int fd : stuck) close(fd);
}

#pragma mark - Subtitles

/// An MP4 with two subtitles, called eng and ger there.
- (void)testSubtitlesAreCalledWhatTheirLanguageIsCalled {
    if (![self open:@"lines.mp4" for:1]) return;
    NSArray<NSString *> *lines=[self lines:@"TYPE=SUBTITLES"];
    XCTAssertEqual(lines.count,2u,@"%@",lines);
    if (lines.count!=2) return;
    XCTAssertTrue([lines[0] containsString:@"NAME=\"English\",LANGUAGE=\"en\""],@"%@",lines[0]);
    XCTAssertTrue([lines[1] containsString:@"NAME=\"Deutsch\",LANGUAGE=\"de\""],@"%@",lines[1]);
    XCTAssertTrue([self ask:@"s0_0.vtt" with:"GET" and:""].find("Content-Type: text/plain")!=std::string::npos);
    XCTAssertTrue([[[self text:@"s0_0.vtt"] stringByAppendingString:[self text:@"s0_1.vtt"]] containsString:@"-->"]);
}
/// Signs that are typeset in layers come several times, and what is only heard can be left out at any time.
- (void)testLinesComeOnceAndWithoutSoundsWhenAsked {
    NSURL *file=[NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:@"receiver.srt"]];
    [@"1\n00:00:01,000 --> 00:00:02,000\nA sign\n\n2\n00:00:01,000 --> 00:00:02,000\nA sign\n\n3\n00:00:01,100 --> 00:00:02,000\n[door slams]\n\n4\n00:00:01,200 --> 00:00:02,000\n- [sighs] Come in.\n"
        writeToURL:file atomically:YES encoding:NSUTF8StringEncoding error:nil];
    _before=^(SMPVRemux *remux) { [remux offer:file name:@"Offered" language:@"en"]; };
    if (![self open:@"dts.mp4" for:1]) return;
    NSString *all=[self text:@"s0_0.vtt"];
    XCTAssertEqual([all componentsSeparatedByString:@"A sign"].count,2u,@"%@",all);
    XCTAssertTrue([all containsString:@"door slams"],@"%@",all);
    _remux.hidesSounds=YES;
    NSString *said=[self text:@"s0_0.vtt"];
    XCTAssertFalse([said containsString:@"door slams"] || [said containsString:@"sighs"],@"%@",said);
    XCTAssertTrue([said containsString:@"Come in."] && [said containsString:@"A sign"],@"%@",said);
}
/// The file of subtitles takes long. Apple's player gives up after ten silent seconds, so the head and a sign of life come first.
- (void)testSubtitlesThatTakeLongAreNotSilent {
    FilmSite slow("1\n00:00:01,000 --> 00:00:02,000\nLate\n");
    slow.resumes=1<<20;
    NSURL *file=[NSURL URLWithString:@(slow.link("late.srt").c_str())];
    _before=^(SMPVRemux *remux) { [remux offer:file name:@"Late" language:@"en"]; };
    if (![self open:@"dts.mp4" for:1]) return;
    FilmSite *site=&slow;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,6*(int64_t)NSEC_PER_SEC),dispatch_get_main_queue(),^{ site->resumes=0; });
    __block std::string all;
    __block double quiet=0;
    __block BOOL done=NO;
    const int port=_playlist.port.intValue;
    const std::string path=[_playlist.path.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"s0_0.vtt"].UTF8String;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
        const int fd=socket(AF_INET,SOCK_STREAM,0);
        sockaddr_in a{};
        a.sin_family=AF_INET; a.sin_addr.s_addr=htonl(INADDR_LOOPBACK); a.sin_port=htons((uint16_t)port);
        connect(fd,(sockaddr *)&a,sizeof a);
        const std::string request="GET "+path+" HTTP/1.1\r\n\r\n";
        send(fd,request.data(),request.size(),0);
        const timeval silence{15,0};
        setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&silence,sizeof silence);
        char part[4096];
        CFTimeInterval last=CFAbsoluteTimeGetCurrent();
        while (all.find("0\r\n\r\n")==std::string::npos) {
            const ssize_t n=recv(fd,part,sizeof part,0);
            quiet=MAX(quiet,CFAbsoluteTimeGetCurrent()-last);
            last=CFAbsoluteTimeGetCurrent();
            if (n<=0) break;
            all.append(part,(size_t)n);
        }
        close(fd);
        dispatch_async(dispatch_get_main_queue(),^{ done=YES; });
    });
    XCTAssertTrue([self wait:40 until:^BOOL{ return done; }]);
    XCTAssertLessThan(quiet,5);
    XCTAssertTrue(all.find("Late")!=std::string::npos,@"%s",all.c_str());
}
@end
