#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRangeReader.h"
#import "../Engine/Apple/SMPVRemux.h"
#include "FilmSite.h"
#include <fcntl.h>
#include <sys/resource.h>

/// Sites whose requests hang now and then, and films that are opened again. On EJ's iPad each hung request once stopped the film for
/// 13 seconds.
@interface HangingTests : XCTestCase
@end

@implementation HangingTests

- (std::string)film {
    NSString *folder=[[@__FILE__ stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"Films"];
    NSData *data=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:@"anime.mkv"]];
    XCTAssertGreaterThan(data.length,2000000u);
    return std::string((const char *)data.bytes,data.length);
}
- (NSURL *)link:(const FilmSite &)site named:(NSString *)name { return [NSURL URLWithString:@(site.link(name.UTF8String).c_str())]; }

- (void)testAHungRequestIsAskedAgainElsewhere {
    const std::string film=[self film];
    FilmSite site(film);
    site.mutes=3;
    SMPVRangeReader *reader=[[SMPVRangeReader alloc] initWithURL:[self link:site named:@"film"] headers:nil];
    double longest=0;
    for (int i=0;i<12;i++) {
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        NSData *part=[reader read:(uint64_t)i*150000 count:150000 while:nil];
        longest=MAX(longest,CFAbsoluteTimeGetCurrent()-began);
        XCTAssertEqual(part.length,150000u);
        XCTAssertTrue(part && !memcmp(part.bytes,film.data()+i*150000,150000),@"Part %d is another",i);
    }
    XCTAssertGreaterThan((int)site.quiet,2);
    XCTAssertGreaterThan(reader.passed,2);
    XCTAssertLessThan(longest,9,@"It waited for a request that hangs");      // about a second. GitHub's Macs can be slow
    [reader close];
}

- (void)testOneThatStopsInTheMiddleGoesOnElsewhere {
    const std::string film=[self film];
    FilmSite site(film);
    site.halves=2;
    SMPVRangeReader *reader=[[SMPVRangeReader alloc] initWithURL:[self link:site named:@"film"] headers:nil];
    for (int i=0;i<4;i++) {
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        NSData *part=[reader read:(uint64_t)i*500000 count:500000 while:nil];
        XCTAssertLessThan(CFAbsoluteTimeGetCurrent()-began,15,@"It waited for one that had stopped");
        XCTAssertEqual(part.length,500000u);
        XCTAssertTrue(part && !memcmp(part.bytes,film.data()+i*500000,500000),@"Part %d is another",i);
    }
    XCTAssertGreaterThan((int)site.quiet,0);
    [reader close];
}

static int openFiles(void) {
    rlimit most{};
    getrlimit(RLIMIT_NOFILE,&most);
    int open=0;
    for (int i=0;i<(int)MIN(most.rlim_cur,(rlim_t)10000);i++) open+=fcntl(i,F_GETFD)!=-1;
    return open;
}
/// On EJ's iPad no film at all came in for two minutes, after an evening with many films. So none may leave anything open.
- (void)testClosedFilmsLeaveNothingOpen {
#ifndef GNUSTEP      // there the sessions themselves stay
    FilmSite silent([self film]), site([self film]);
    silent.mutes=1;
    NSPointerArray *all=[NSPointerArray weakObjectsPointerArray];
    int before=0;
    for (int i=0;i<44;i++) @autoreleasepool {
        if (i==4) before=openFiles();
        FilmSite &where=i%2 ? site : silent;
        SMPVRangeReader *reader=[[SMPVRangeReader alloc] initWithURL:[self link:where named:[NSString stringWithFormat:@"%d",i]] headers:nil];
        [all addPointer:(__bridge void *)reader];
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        [reader keep:300000 count:500000];
        [reader read:0 count:100000 while:^BOOL{ return CFAbsoluteTimeGetCurrent()-began<1; }];
        [reader close];
    }
    int after=0, left=0;
    for (int wait=0;wait<100;wait++) {
        after=openFiles();
        left=0;
        for (NSUInteger i=0;i<all.count;i++) @autoreleasepool { left+=[all pointerAtIndex:i]!=nil; }
        if (after<=before+4 && !left) break;
        [NSThread sleepForTimeInterval:.1];
    }
    XCTAssertEqual(left,0,@"readers are still there");
    XCTAssertLessThan(after,before+5,@"there were %d files open before",before);
#endif
}

- (void)testItSaysHowFarASilentRequestCame {
#ifndef GNUSTEP      // which doesn't measure them
    FilmSite site([self film]);
    site.mutes=1;
    SMPVRangeReader *reader=[[SMPVRangeReader alloc] initWithURL:[self link:site named:@"film"] headers:nil];
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    XCTAssertNil([reader read:0 count:100000 while:^BOOL{ return CFAbsoluteTimeGetCurrent()-began<2; }]);
    [reader keep:0 count:100000];
    [NSThread sleepForTimeInterval:.5];
    XCTestExpectation *said=[self expectationWithDescription:@"said"];
    [reader explain:^(NSString *words) {
        XCTAssertTrue([words containsString:@"asked without an answer"],@"%@",words);
        XCTAssertFalse([words containsString:@"localhost"]);
        [said fulfill];
    }];
    [self waitForExpectations:@[said] timeout:10];
    [reader close];
#endif
}

- (void)testAFilmGoesOnAtANewAddress {
    const std::string film=[self film];
    FilmSite old(film), site(film), other(film+std::string(1000,0));
    SMPVRangeReader *reader=[[SMPVRangeReader alloc] initWithURL:[self link:old named:@"film"] headers:nil];
    XCTAssertEqual([reader read:0 count:100000 while:nil].length,100000u);
    old.mutes=1;                             // from now on it answers nobody
    NSData *(^part)(uint64_t)=^NSData *(uint64_t from) {
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        NSData *part=[reader read:from count:100000 while:^BOOL{ return CFAbsoluteTimeGetCurrent()-began<40; }];
        XCTAssertLessThan(CFAbsoluteTimeGetCurrent()-began,20);
        XCTAssertTrue(part.length==100000 && !memcmp(part.bytes,film.data()+from,100000),@"It isn’t what is at %llu",from);
        return part;
    };
    void (^soon)(FilmSite *)=^(FilmSite *there) {
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,3*NSEC_PER_SEC),dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
            XCTAssertTrue(reader.asking);
            XCTAssertGreaterThan(reader.silent,1.5);
            [reader renew:[self link:*there named:@"film"] headers:nil];
        });
    };
    FilmSite *const known=&site;
    void (^wakes)(void)=^{
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,6*NSEC_PER_SEC),dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ known->mutes=0; });
    };
    soon(&site);
    part(200000);
    XCTAssertGreaterThan((int)site.asked,0);
    XCTAssertEqual(reader.silent,0);
    XCTAssertTrue([[reader account] containsString:@"asked again"]);
    // One that leads to another file isn't used, and the one before it counts again.
    site.mutes=1;
    wakes();
    soon(&other);
    part(400000);
    XCTAssertGreaterThan((int)other.asked,0);
    XCTAssertEqual(reader.length,film.size());
    // Nor is one that says no.
    FilmSite closed(film);
    closed.refusals=1000;
    site.mutes=1;
    wakes();
    soon(&closed);
    part(600000);
    XCTAssertLessThan((int)closed.refusals,1000);
    [reader close];
}

/// Opens it and gives back its playlists and when a piece begins, without the address they are at. Not the pictures: Apple's encoder
/// writes something of its own into them, which differs every time, and how many go out at once depends on how they come in.
- (NSString *)open:(NSURL *)link at:(double)place piece:(int)piece {
    SMPVRemux *remux=[[SMPVRemux alloc] initWithURL:link headers:nil];
    remux.warms=YES;
    remux.near=place;
    __block NSURL *playlist=nil;
    XCTestExpectation *opened=[self expectationWithDescription:@"opened"];
    [remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [remux openAudio:0 startAt:place completion:^(NSURL *found,NSString *reason) {
            XCTAssertNotNil(found,@"%@",reason);
            playlist=found;
            [opened fulfill];
        }];
    }];
    [self waitForExpectations:@[opened] timeout:60];
    NSMutableString *all=[NSMutableString string];
    for (NSString *name in playlist ? @[@"master.m3u8",@"v.m3u8",@"v.mp4",[NSString stringWithFormat:@"v_%d.m4s",piece]] : @[]) {
        XCTestExpectation *here=[self expectationWithDescription:name];
        [[NSURLSession.sharedSession dataTaskWithURL:[NSURL URLWithString:name relativeToURL:playlist] completionHandler:^(NSData *data,NSURLResponse *,NSError *error) {
            XCTAssertNil(error);
            const BOOL whole=![name hasSuffix:@"m4s"];
            XCTAssertGreaterThan(data.length,whole ? 100u : 10000u,@"%@",name);
            [all appendFormat:@"%@ %@\n",name,[whole ? data : [data subdataWithRange:NSMakeRange(MIN((NSUInteger)72,data.length),MIN((NSUInteger)20,data.length-MIN((NSUInteger)72,data.length)))] base64EncodedStringWithOptions:0]];
            [here fulfill];
        }] resume];
        [self waitForExpectations:@[here] timeout:60];
    }
    [remux close];
    return all;
}

- (void)testAFilmIsOpenedAgainWithWhatIsKnownOfIt {
    NSString *name=[NSUUID.UUID.UUIDString stringByAppendingString:@".mkv"];
    const std::string film=[self film];
    NSString *first=nil;
    int asked=0;
    {
        FilmSite site(film);
        first=[self open:[self link:site named:name] at:20 piece:3];
        asked=site.asked;
        XCTAssertGreaterThan(asked,2,@"The start, the end and the piece");
    }
    [NSThread sleepForTimeInterval:1];       // it is written down in the background
    {
        // The address differs, as with every link of an add-on.
        FilmSite site(film);
        NSString *again=[self open:[self link:site named:name] at:20 piece:3];
        XCTAssertEqualObjects(again,first);
        XCTAssertLessThan((int)site.asked,asked,@"Only what plays has to come");
    }
    {
        // Another file has taken its place.
        FilmSite site(film+std::string(1000,0));
        XCTAssertGreaterThan([self open:[self link:site named:name] at:20 piece:3].length,1000u);
        XCTAssertGreaterThan((int)site.asked,2,@"What was known isn’t about this one");
    }
}
@end
