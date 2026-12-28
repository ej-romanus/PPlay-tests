#import <XCTest/XCTest.h>
#include "../Engine/Apple/Shaders/PPShares.h"

/// How much of a picture the neural engine does, on a device with an M1 Pro's times and other programs on its graphics chip.
@interface SharesTests : XCTestCase
@end

@implementation SharesTests
static std::vector<double> all() {
    std::vector<double> shares;
    for (int rows=7;rows<22;rows++) shares.push_back((rows*48+4)/1080.);
    shares.push_back(1);
    return shares;
}
/// Where it ends up, and what a picture takes there, if the graphics chip has this much time for it.
static std::pair<double,double> settled(double share,double free,double jump=0) {
    PPShares tried;
    double took=0;
    for (int i=0;i<12;i++) {
        const double drawn=33.8/free*(1-.58*share), beside=28.3*share+(jump>0 && fabs(share-jump)<.01 ? 15 : 0);
        took=MAX(drawn,beside);
        share=tried.better(share,drawn,beside,.58,23,all());
    }
    return {share,took};
}

- (void)testStaysWhereThereIsTime {
    const auto calm=settled(.626,1);
    XCTAssertEqual(calm.first,.626);
}
/// The more that others do on the graphics chip, the less it gets, and it gets it back.
- (void)testFollowsWhatElseTheDeviceDoes {
    const auto busy=settled(.626,.65), busier=settled(.626,.45), again=settled(1,1);
    XCTAssertGreaterThan(busy.first,.8);
    XCTAssertLessThan(busy.second,27);
    XCTAssertGreaterThan(busier.first,.95);
    XCTAssertLessThan(busier.second,33);
    XCTAssertLessThan(again.second,23);
}
/// Seconds after which it goes over to another share, over so many of them, where another is better at some of them.
static std::vector<int> changes(int seconds,bool urgent,bool (^better)(int second)) {
    PPShares tried;
    std::vector<int> all;
    double share=.7;
    for (int i=0;i<seconds;i++) {
        const double wanted=better(i) ? .9 : .7;
        if (tried.goes(share,wanted,i,urgent)) { all.push_back(i); share=wanted; }
    }
    return all;
}
/// A menu that is open for a few seconds changes nothing while pictures come in time.
- (void)testStaysWhileAMenuIsOpen {
    XCTAssertTrue(changes(300,false,^bool(int second) { return second%16<8; }).empty());
    const auto lasting=changes(60,false,^bool(int second) { return second>=5; });
    XCTAssertTrue(lasting==(std::vector<int>{15}));
}
/// Where they come late, it doesn't wait for long, but it doesn't change all the time either.
- (void)testHurriesWherePicturesComeLate {
    const auto lasting=changes(60,true,^bool(int second) { return second>=5; });
    XCTAssertTrue(lasting==(std::vector<int>{6}));
    const auto often=changes(300,true,^bool(int second) { return second%10<5; });
    XCTAssertLessThan(often.size(),25);
    const auto slowly=changes(300,false,^bool(int second) { return second%40<20; });
    XCTAssertLessThan(slowly.size(),10);
}
/// Some shares suddenly take a network much longer. That is only found out by trying.
- (void)testLeavesAShareThatTakesLong {
    const double bad=settled(.626,.65).first;
    const auto other=settled(.626,.65,bad);
    XCTAssertGreaterThan(fabs(other.first-bad),.03);
    XCTAssertLessThan(other.second,29);
}
@end
