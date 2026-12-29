#import <XCTest/XCTest.h>
#include <random>
#include "../Engine/Apple/Shaders/PPChanges.h"

/// What is new in a picture of a drawn film: all of that, and little else.
@interface ChangesTests : XCTestCase
@end

using changes::Drawn;
namespace {
struct Shot {
    int w, h; bool deep;
    std::vector<uint16_t> planes[2];        // each value in its upper eight bits, or two values in one
    template<typename F> Shot(int w,int h,bool deep,F value) : w(w), h(h), deep(deep) {
        for (int plane=0;plane<2;plane++) {
            const int rows=h/(plane+1);
            planes[plane].resize((size_t)w*rows);
            for (int y=0;y<rows;y++) for (int x=0;x<w;x++) {
                const uint8_t v=(uint8_t)value(plane ? x/2*2 : x,y*(plane+1),plane);
                if (deep) planes[plane][(size_t)y*w+x]=(uint16_t)(v<<8); else ((uint8_t *)planes[plane].data())[(size_t)y*w+x]=v;
            }
        }
    }
    Drawn::Answer look(Drawn &drawn,double part,std::vector<PPArea> &areas) const {
        const size_t row=(size_t)w*(deep ? 2 : 1);
        const changes::Plane all[2]={{(const uint8_t *)planes[0].data(),row,(size_t)w,(size_t)h},{(const uint8_t *)planes[1].data(),row,(size_t)w,(size_t)h/2}};
        return drawn.look(all,deep,60,part,areas);
    }
};
int still(int x,int y,int plane) { return plane ? 120 : (x/40+y/30)%2 ? 60 : 180; }
bool within(const std::vector<PPArea> &areas,int x,int y) {
    for (const PPArea &a:areas) if (x>=(int)a.x && x<(int)(a.x+a.width) && y>=(int)a.y && y<(int)(a.y+a.height)) return true;
    return false;
}
}

@implementation ChangesTests
- (void)testFindsAllThatMoved {
    std::mt19937 random(3);
    const int sizes[][2]={{1920,1080},{1440,1080},{1920,802},{642,360}};
    for (bool deep:{false,true}) for (auto &size:sizes) {
        const int w=size[0], h=size[1];
        const Shot first(w,h,deep,still);
        for (int turn=0;turn<6;turn++) {
            Drawn drawn;
            std::vector<PPArea> areas;
            XCTAssertEqual(first.look(drawn,.6,areas),Drawn::All);
            XCTAssertEqual(first.look(drawn,.6,areas),Drawn::Same);
            const int across=40+(int)(random()%160), down=40+(int)(random()%120), left=(int)(random()%(unsigned)(w-across)), top=(int)(random()%(unsigned)(h-down)), kind=turn%3;
            const Shot next(w,h,deep,[&](int x,int y,int plane) {
                return still(x,y,plane)+(x>=left && x<left+across && y>=top && y<top+down && kind!=1-plane ? 40 : 0);
            });
            const auto answer=next.look(drawn,.6,areas);
            XCTAssertNotEqual(answer,Drawn::Same);
            if (answer!=Drawn::Parts) continue;
            // Less than a field at its edge may be too little to tell.
            for (int y=top+16;y<top+down-16;y+=3) for (int x=left+16;x<left+across-16;x+=3) XCTAssertTrue(within(areas,x,y),@"%d, %d of %d by %d",x,y,w,h);
            for (const PPArea &a:areas) XCTAssertTrue((int)(a.x+a.width)<=w && (int)(a.y+a.height)<=h);
            XCTAssertLessThan(Drawn::sizeOf(areas,0,w,h),(across+64)*(down+64)/(double)(w*h)+.02);
            XCTAssertEqual(next.look(drawn,.6,areas),Drawn::Same);
        }
    }
}

- (void)testTellsWhatStaysFromWhatFades {
    const Shot first(1920,1080,false,still);
    auto after=[&](double part,int (^change)(int x,int y)) {
        Drawn drawn;
        std::vector<PPArea> areas;
        first.look(drawn,part,areas);
        const Shot next(1920,1080,false,[&](int x,int y,int plane) { return still(x,y,plane)+(plane ? 0 : change(x,y)); });
        const auto answer=next.look(drawn,part,areas);
        return std::make_pair(answer,areas);
    };
    // Two mouths far apart are two areas.
    const auto two=after(.5,^(int x,int y) { return (x>=100 && x<180 && y>=200 && y<260) || (x>=1600 && x<1680 && y>=800 && y<860) ? 50 : 0; });
    XCTAssertEqual(two.first,Drawn::Parts);
    XCTAssertEqual(two.second.size(),2u);
    // A film with black bars moves everywhere but there.
    const auto bars=after(.9,^(int x,int y) { return y>=138 && y<942 ? 50 : 0; });
    XCTAssertEqual(bars.first,Drawn::Parts);
    XCTAssertEqual(bars.second.size(),1u);
    XCTAssertTrue(within(bars.second,0,138) && within(bars.second,1919,941) && !within(bars.second,0,100) && !within(bars.second,0,980));
    // How it was stored, a fade of one step, another scene, and a part where none are wanted.
    XCTAssertEqual(after(.5,^(int x,int y) { return (x*31+y*17)%11==0 ? 1 : 0; }).first,Drawn::Same);
    XCTAssertEqual(after(.5,^(int x,int y) { return 1; }).first,Drawn::All);
    XCTAssertEqual(after(.5,^(int x,int y) { return 60; }).first,Drawn::All);
    XCTAssertEqual(after(0,^(int x,int y) { return x<40 && y<40 ? 60 : 0; }).first,Drawn::All);
}

/// It runs for every picture, beside everything else that the app does.
- (void)testIsQuick {
    const Shot first(1920,1080,false,still), next(1920,1080,false,[](int x,int y,int plane) { return still(x,y,plane)+(!plane && x<200 && y<200 ? 60 : 0); });
    Drawn drawn;
    std::vector<PPArea> areas;
    first.look(drawn,.5,areas);
    const double began=CFAbsoluteTimeGetCurrent();
    for (int i=0;i<50;i++) { next.look(drawn,.5,areas); first.look(drawn,.5,areas); }
    const double each=(CFAbsoluteTimeGetCurrent()-began)*10;
    NSLog(@"RESULT changes %.2f ms a picture",each);
    XCTAssertLessThan(each,15);
}
@end
