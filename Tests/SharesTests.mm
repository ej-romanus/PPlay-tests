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
/// Some shares suddenly take a network much longer. That is only found out by trying.
- (void)testLeavesAShareThatTakesLong {
    const double bad=settled(.626,.65).first;
    const auto other=settled(.626,.65,bad);
    XCTAssertGreaterThan(fabs(other.first-bad),.03);
    XCTAssertLessThan(other.second,29);
}
@end
