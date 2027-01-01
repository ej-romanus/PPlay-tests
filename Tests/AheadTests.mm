#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRemux.h"
#include "FilmSite.h"

/// What the converter fetches before Apple's player asks for it, what it finds after a jump, and what it lets go of when memory runs out.
@interface AheadTests : XCTestCase
@end

@implementation AheadTests {
    SMPVRemux *_remux;
    NSURL *_playlist;
    NSURLSession *_session;
}

- (void)tearDown {
    [_remux close];
    _remux=nil;
    [_session invalidateAndCancel];
}

- (std::string)read:(NSString *)name {
    NSString *folder=[[@__FILE__ stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"Films"];
    NSData *data=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
    XCTAssertGreaterThan(data.length,0u,@"%@ is missing",name);
    return std::string((const char *)data.bytes,data.length);
}
- (void)open:(const FilmSite &)site named:(NSString *)name repacks:(BOOL)repacks {
    _remux=[[SMPVRemux alloc] initWithURL:[NSURL URLWithString:@(site.link(name.UTF8String).c_str())] headers:nil];
    _remux.repacks=repacks;
    _session=[NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    XCTestExpectation *opened=[self expectationWithDescription:@"opened"];
    [_remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [self->_remux openAudio:0 startAt:0 completion:^(NSURL *playlist,NSString *) {
            self->_playlist=playlist;
            [opened fulfill];
        }];
    }];
    [self waitForExpectations:@[opened] timeout:30];
    XCTAssertNotNil(_playlist);
}
- (void)ask:(NSString *)name then:(void (^)(NSData *))answer {
    [[_session dataTaskWithURL:[NSURL URLWithString:name relativeToURL:_playlist].absoluteURL completionHandler:^(NSData *data,NSURLResponse *,NSError *error) { answer(error ? nil : data); }] resume];
}
- (NSData *)get:(NSString *)name {
    XCTestExpectation *here=[self expectationWithDescription:name];
    __block NSData *found=nil;
    [self ask:name then:^(NSData *data) { found=data; [here fulfill]; }];
    [self waitForExpectations:@[here] timeout:40];
    return found;
}
- (NSData *)piece:(size_t)number { return [self get:[NSString stringWithFormat:@"v_%zu.m4s",number]]; }

static uint32_t number(const uint8_t *p) { return (uint32_t)p[0]<<24 | (uint32_t)p[1]<<16 | (uint32_t)p[2]<<8 | p[3]; }
/// How many pictures a piece has, and when the first of them is decoded, in the units of its track. The pictures are track 1.
static void look(const uint8_t *p,size_t size,uint32_t &track,int &pictures,int64_t &first) {
    for (size_t at=0;at+8<=size;) {
        const size_t length=number(p+at);
        const std::string kind((const char *)p+at+4,4);
        if (length<8 || at+length>size) return;
        const uint8_t *in=p+at+8;
        if (kind=="moof" || kind=="traf") look(in,length-8,track,pictures,first);
        else if (kind=="tfhd") track=number(in+4);
        else if (kind=="tfdt" && track==1 && first<0) first=in[0] ? (int64_t)number(in+4)<<32 | number(in+8) : number(in+4);
        else if (kind=="trun" && track==1) pictures+=(int)number(in+4);
        at+=length;
    }
}

/// The list says when a picture is decoded, and whoever looks for one by that has to come out at it, also when the next keyframe is close.
- (void)testAKeyframeRightAfterAnother {
    FilmSite site([self read:@"cuts.mp4"]);
    [self open:site named:@"cuts" repacks:YES];
    if (!_playlist) return;
    NSString *list=[[NSString alloc] initWithData:[self get:@"v.m3u8"] ?: NSData.data encoding:NSUTF8StringEncoding];
    const int count=(int)[list componentsSeparatedByString:@"#EXTINF"].count-1;
    XCTAssertGreaterThan(count,2);
    std::vector<int64_t> starts((size_t)count,-1);
    int all=0;
    // From the last to the first, so that each has to be looked for.
    for (int i=count;i--;) {
        NSData *piece=[self piece:(size_t)i];
        uint32_t track=0;
        int pictures=0;
        look((const uint8_t *)piece.bytes,piece.length,track,pictures,starts[(size_t)i]);
        XCTAssertGreaterThan(pictures,0,@"piece %d has no pictures",i);
        all+=pictures;
    }
    XCTAssertEqual(all,300,@"Every picture once");
    for (size_t i=1;i<starts.size();i++) XCTAssertGreaterThan(starts[i],starts[i-1],@"piece %d",(int)i);
}

/// A server can take a second to answer. The player only asks once it has all of the piece before.
- (void)testTheNextPieceComesBeforeItIsAskedFor {
    FilmSite site([self read:@"talk.mkv"]);
    site.speed=600000;
    [self open:site named:@"next" repacks:NO];
    if (!_playlist) return;
    XCTAssertGreaterThan([self piece:1].length,1000u);
    [NSThread sleepForTimeInterval:2];
    const long long sent=site.sent;
    const int asked=site.asked;
    XCTAssertGreaterThan([self piece:2].length,1000u);
    XCTAssertLessThan(site.sent-sent,20000,@"It was there already");
    XCTAssertEqual((int)site.asked,asked,@"It was asked for twice");
    // Only one, or all of the film would come although nobody watches it.
    [NSThread sleepForTimeInterval:2];
    const int then=site.asked;
    [NSThread sleepForTimeInterval:1];
    XCTAssertEqual((int)site.asked,then,@"It goes on by itself");
    XCTAssertGreaterThan([self piece:4].length,1000u);
}

/// Some servers only allow one request at a time. Each that comes too early would be refused, and has to wait for two seconds then.
- (void)testABusyServerIsAskedForNothingAhead {
    FilmSite site([self read:@"talk.mkv"]);
    [self open:site named:@"busy" repacks:NO];
    if (!_playlist) return;
    site.speed=100000; site.thinks=400; site.most=1;
    for (size_t i=1;i<6;i++) XCTAssertGreaterThan([self piece:i].length,1000u);
    XCTAssertLessThan((int)site.refused,3,@"The first refusal says enough");
}

- (void)testWithPlentyInHandNothingIsFetchedAhead {
    FilmSite site([self read:@"talk.mkv"]);
    [self open:site named:@"plenty" repacks:NO];
    if (!_playlist) return;
    const size_t last=[_remux pieceAt:32];
    XCTAssertGreaterThan([self piece:last-1].length,1000u);
    [NSThread sleepForTimeInterval:1];
    const long long sent=site.sent;
    XCTAssertGreaterThan([self piece:last].length,1000u);
    XCTAssertGreaterThan(site.sent-sent,5000,@"It came for nothing");
}

/// The system can ask for memory back at any moment, also while a piece is on its way to the player.
- (void)testGivesBackWhatNobodyWaitsFor {
    FilmSite site([self read:@"talk.mkv"]);
    [self open:site named:@"memory" repacks:NO];
    if (!_playlist) return;
    NSData *before=[self piece:0];
    for (size_t i=1;i<4;i++) XCTAssertGreaterThan([self piece:i].length,1000u);
    [NSThread sleepForTimeInterval:1];
    const NSUInteger held=_remux.held;
    [_remux giveBack];
    XCTAssertGreaterThan(_remux.held,0u,@"The newest stays");
    XCTAssertLessThan(_remux.held,held*9/10,@"The pictures of the others go. Their sound is small and stays");
    XCTAssertEqualObjects([self piece:0],before,@"It can still be had");

    site.speed=100000;
    const size_t far=[_remux pieceAt:20];
    XCTestExpectation *came=[self expectationWithDescription:@"the piece"];
    __block NSData *piece=nil;
    [self ask:[NSString stringWithFormat:@"v_%zu.m4s",far] then:^(NSData *data) { piece=data; [came fulfill]; }];
    for (int i=0;i<20;i++) { [NSThread sleepForTimeInterval:.1]; [_remux giveBack]; }
    [self waitForExpectations:@[came] timeout:30];
    XCTAssertGreaterThan(piece.length,1000u);
    site.speed=0;
    XCTAssertEqualObjects([self piece:far],piece);
}
@end
