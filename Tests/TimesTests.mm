#import <XCTest/XCTest.h>
#import "../Engine/Apple/SMPVRemux.h"
#include "../Engine/Apple/Matroska.h"
#include "FilmSite.h"

/// An MKV gives its times in whole milliseconds. Every picture still has to be shown at its own time and for as long as the others,
/// and each piece has to end where the next begins.
@interface TimesTests : XCTestCase
@end

@implementation TimesTests

/// The times of an index, as an MKV rounds them, with a keyframe every now and then.
static std::vector<int64_t> Keys(double each,double seconds,double first=0) {
    std::vector<int64_t> keys;
    for (int64_t i=0,n=0;(double)i*each<seconds*1e3;i+=60+37*(n++%5)) keys.push_back(llround(first+(double)i*each));
    return keys;
}

- (void)testTheGridOfRealRates {
    const double hours=3*3600;
    // How long a picture stays as real files say it, in nanoseconds, and as it is, in milliseconds.
    struct Rate { uint64_t said; double each; };
    for (const Rate &r : {Rate{41708333,1001/24.},{41708332,1001/24.},{41708375,1001/24.},{41666666,1000/24.},{41666667,1000/24.},{40000000,40},{33366666,1001/30.},
                          {33366667,1001/30.},{33366700,1001/30.},{33333333,1000/30.},{20000000,20},{16683333,1001/60.},{16683350,1001/60.},{16666667,1000/60.},{41708375,1e3/23.976}})
        for (double first : {0.,83.4}) {
            const mkv::Grid grid=mkv::gridOf(Keys(r.each,hours,first),r.said,1e6);
            XCTAssertEqualWithAccuracy(grid.each/1e6,r.each,1e-9,@"%llu",(unsigned long long)r.said);
            // Sound stays in step to the end.
            double most=0;
            for (int64_t i=0;(double)i*r.each<hours*1e3;i+=7) most=fmax(most,fabs(grid.time(grid.place(round(first+(double)i*r.each)*1e6))/1e6-first-(double)i*r.each));
            XCTAssertLessThan(most,.6,@"%llu",(unsigned long long)r.said);
        }
}

- (void)testAGridOnlyWhereItIsRight {
    const double film=1001/24.;
    XCTAssertTrue(mkv::gridOf(Keys(film,3600),41708333,1e6).each>0);
    XCTAssertEqualWithAccuracy(mkv::gridOf(Keys(film,3600),41666667,1e6).each/1e6,film,1e-9,@"It says 24 and has 23.976");
    XCTAssertTrue(mkv::gridOf(Keys(film,3600),41000000,1e6).each==0,@"No known rate");
    XCTAssertTrue(mkv::gridOf(Keys(film,3600),0,1e6).each==0);
    XCTAssertTrue(mkv::gridOf({0,5005,10010},41708333,1e6).each==0,@"Too few to tell");
    std::vector<int64_t> joined=Keys(film,3600);
    for (size_t i=joined.size()/2;i<joined.size();i++) joined[i]+=17;
    XCTAssertTrue(mkv::gridOf(joined,41708333,1e6).each==0,@"Joined from two");
    std::vector<int64_t> changing=Keys(film,600);
    for (const int64_t key : Keys(1001/30.,600)) changing.push_back(600600+key);
    XCTAssertTrue(mkv::gridOf(changing,41708333,1e6).each==0,@"Its rate changes");
    // Pictures between two keyframes can have another rate. Then all of those stay as they are.
    const mkv::Grid grid=mkv::gridOf(Keys(film,3600),41708333,1e6);
    XCTAssertTrue(grid.holds({0,42,125,83,167},1e6));
    XCTAssertFalse(grid.holds({0,33,67,100,133,167},1e6));
    XCTAssertFalse(grid.holds({0,42,42},1e6));
}

struct Shown { std::vector<int64_t> starts; int64_t end=0; };     // of the pictures in the order they are decoded
static uint32_t Number(const uint8_t *p) { return (uint32_t)p[0]<<24|(uint32_t)p[1]<<16|(uint32_t)p[2]<<8|p[3]; }
/// Adds what the first track of a piece says. NO if one part doesn't go on where the one before ended.
static BOOL Read(const uint8_t *p,size_t n,Shown &all) {
    BOOL joins=YES;
    bool first=true, mine=false;
    std::function<void(const uint8_t *,size_t)> walk=[&](const uint8_t *p,size_t n) {
        for (size_t at=0;at+8<=n;) {
            const size_t size=Number(p+at);
            const std::string kind((const char *)p+at+4,4);
            const uint8_t *body=p+at+8;
            if (size<8 || size>n-at) return;
            if (kind=="moof" || kind=="traf") walk(body,size-8);
            if (kind=="tfhd") mine=Number(body+4)==1;
            if (kind=="tfdt" && mine) {
                const int64_t time=(int64_t)((uint64_t)Number(body+4)<<32|Number(body+8));
                if (!first && time!=all.end) joins=NO;
                all.end=time; first=false;
            }
            if (kind=="trun" && mine) for (uint32_t i=0;i<Number(body+4);i++) { all.starts.push_back(all.end); all.end+=Number(body+12+16*i); }
            at+=size;
        }
    };
    walk(p,n);
    return joins;
}

/// How long the last picture of a part stays, in 90000 a second, as its film's pictures do. next is how long after it the next one comes,
/// if that is known.
static int64_t Last(uint64_t said,std::vector<int64_t> steps,int64_t next=0) {
    mkv::Track video;
    video.type=1; video.defaultDuration=said;
    std::vector<mkv::Frame> frames{{0,1,0,true,90000}};
    for (const int64_t step : steps) frames.push_back({0,1,0,false,frames.back().sample+step});
    const uint8_t nothing=0;
    mkv::Samples some{&video,&frames};
    if (next) some.next=frames.back().sample+next;
    const mkv::Bytes part=mkv::fragment(1,&nothing,1e9/90000,{some});
    Shown all;
    Read((const uint8_t *)part.data(),part.size(),all);
    return all.starts.empty() ? -1 : all.end-all.starts.back();
}

- (void)testTheLastPictureStaysUntilTheNext {
    const std::vector<int64_t> sixty{1440,1530,1530,1440,1530};
    XCTAssertEqual(Last(41666667,sixty,1530),1530,@"It says 24 and has 60");
    // Of a film whose rate changes, the header says what is usual.
    XCTAssertEqual(Last(30668000,sixty,1530),1530);
    // Pictures can be missing before one that comes late. Then it stays as long as the film says.
    XCTAssertEqual(Last(30668000,sixty,3000),2760);
    XCTAssertEqual(Last(30668000,{3000,2970,3060,3000},3000),3000);
    XCTAssertEqual(Last(30668000,sixty,2700),2700);
    XCTAssertEqual(Last(30668000,sixty,4500),2760);
    // So it does where nobody knows the next one.
    XCTAssertEqual(Last(30668000,sixty),2760);
    // Those of the piece before are hidden just ahead of the first one that is shown, and that says nothing about the last.
    XCTAssertEqual(Last(16666667,{1,1,1,391,1440,1530,1530,1530}),1500);
}

- (void)pieces:(NSString *)name step:(double)step {
    NSString *folder=[[@__FILE__ stringByDeletingLastPathComponent] stringByAppendingPathComponent:@"Films"];
    NSData *film=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:name]];
    XCTAssertNotNil(film);
    FilmSite site(std::string((const char *)film.bytes,film.length));
    SMPVRemux *remux=[[SMPVRemux alloc] initWithURL:[NSURL URLWithString:@(site.link().c_str())] headers:nil];
    __block NSURL *playlist=nil;
    XCTestExpectation *opened=[self expectationWithDescription:@"opened"];
    [remux inspectFor:^BOOL(const playback::Film &) { return YES; } completion:^(BOOL) {
        [remux openAudio:-1 startAt:0 completion:^(NSURL *found,NSString *reason) {
            XCTAssertNotNil(found,@"%@",reason);
            playlist=found;
            [opened fulfill];
        }];
    }];
    [self waitForExpectations:@[opened] timeout:60];
    // The second first, as after a jump.
    __block Shown one, two;
    for (int i=1;i>=0 && playlist;i--) {
        XCTestExpectation *here=[self expectationWithDescription:@"piece"];
        NSURL *link=[NSURL URLWithString:[NSString stringWithFormat:@"v_%d.m4s",i] relativeToURL:playlist];
        [[NSURLSession.sharedSession dataTaskWithURL:link completionHandler:^(NSData *data,NSURLResponse *,NSError *error) {
            XCTAssertNil(error);
            XCTAssertTrue(Read((const uint8_t *)data.bytes,data.length,i ? two : one),@"%@: the parts of piece %d don’t meet",name,i);
            [here fulfill];
        }] resume];
        [self waitForExpectations:@[here] timeout:60];
    }
    XCTAssertGreaterThan(one.starts.size(),20u);
    XCTAssertGreaterThan(two.starts.size(),20u);
    if (!two.starts.empty()) XCTAssertEqual(one.end,two.starts[0],@"%@: one piece doesn’t end where the next begins",name);
    int wrong=0;
    for (const Shown *piece : {&one,&two}) for (size_t i=0;i<piece->starts.size();i++) {
        const int64_t next=i+1<piece->starts.size() ? piece->starts[i+1] : piece->end;
        wrong+=fabs((double)(next-piece->starts[i])-step)>1.01;       // of 90000 a second
    }
    XCTAssertEqual(wrong,0,@"%@",name);
    [remux close];
}
/// This one says that it has 24 pictures a second.
- (void)testTwoPiecesMeet { [self pieces:@"counts.mkv" step:3753.75]; }
- (void)testTwoPiecesMeetWhenPicturesAreStoredAgain { [self pieces:@"anime.mkv" step:3753.75]; }
@end
