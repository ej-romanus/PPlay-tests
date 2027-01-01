#import <XCTest/XCTest.h>
#import <vector>
#import "../Engine/Apple/Shaders/PPKeeper.h"

/// What a network drew stays true to the film: a shade that it took for part of a line comes back, and the rims of a sharpened film don't.
@interface KeptTests : XCTestCase
@end

namespace {
constexpr int W=640, H=360;
// Black lines on white, each with a grey shade three dots of the film wide below it. `eaten`: at every fourth, the network drew two thirds of the shade
// as line.
float drawn(float x,float y,bool eaten) {
    const float from=y+x/16+48, at=fmodf(from,48);
    eaten=eaten && (int)(from/48)%4==1;
    if (at<8) return .1f;
    if (at<14) return eaten && at<12 ? .1f : .62f;
    return .92f;
}
std::vector<float> picture(bool eaten) {
    std::vector<float> all(4*W*H);
    // Eight looks at each dot, so that its edges are as even as a drawing's.
    for (int y=0;y<2*H;y++) for (int x=0;x<2*W;x++) for (int i=0;i<8;i++) all[y*2*W+x]+=drawn(x+.5f,y+i/8.f,eaten)/8;
    return all;
}
std::vector<float> film(const std::vector<float> &large,float wide,float sharper) {
    std::vector<float> a(W*H), s(W*H), b(W*H), c(W*H);
    for (int y=0;y<H;y++) for (int x=0;x<W;x++) a[y*W+x]=(large[2*y*2*W+2*x]+large[2*y*2*W+2*x+1]+large[(2*y+1)*2*W+2*x]+large[(2*y+1)*2*W+2*x+1])/4;
    kept::blurred(a,W,H,wide,kept::Reach,s,b);
    if (sharper==0) return b;
    kept::blurred(b,W,H,1.2f,kept::Reach,s,c);
    for (int k=0;k<W*H;k++) b[k]+=(b[k]-c[k])*sharper;
    return b;
}
}

@implementation KeptTests {
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
}
- (void)setUp { _device=MTLCreateSystemDefaultDevice(); _queue=[_device newCommandQueue]; }
- (id<MTLTexture>)texture:(const std::vector<float> &)light width:(int)width height:(int)height {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite; what.storageMode=MTLStorageModeShared;
    id<MTLTexture> made=[_device newTextureWithDescriptor:what];
    std::vector<uint16_t> halves(light.size());
    for (size_t i=0;i<light.size();i++) { const __fp16 value=light[i]; memcpy(&halves[i],&value,2); }
    [made replaceRegion:MTLRegionMake2D(0,0,width,height) mipmapLevel:0 withBytes:halves.data() bytesPerRow:width*2];
    return made;
}
- (std::vector<float>)keep:(const std::vector<float> &)large to:(const std::vector<float> &)film as:(const kept::Fit &)fit {
    return [self keep:large to:film as:fit lines:{}];
}
- (std::vector<float>)keep:(const std::vector<float> &)large to:(const std::vector<float> &)film as:(const kept::Fit &)fit lines:(const kept::Lines &)lines {
    PPKeeper *keeper=[[PPKeeper alloc] initWithDevice:_device];
    id<MTLTexture> out=[self texture:large width:2*W height:2*H];
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    XCTAssertTrue([keeper keep:out to:[self texture:film width:W height:H] as:fit lines:lines on:command]);
    [command commit]; [command waitUntilCompleted];
    std::vector<uint16_t> halves(large.size());
    [out getBytes:halves.data() bytesPerRow:2*W*2 fromRegion:MTLRegionMake2D(0,0,2*W,2*H) mipmapLevel:0];
    std::vector<float> all(large.size());
    for (size_t i=0;i<all.size();i++) { __fp16 value; memcpy(&value,&halves[i],2); all[i]=value; }
    return all;
}
- (kept::Fit)fit:(const std::vector<float> &)large to:(const std::vector<float> &)film {
    return kept::measure(kept::look([&](int x,int y) { return film[y*W+x]; },[&](int x,int y) { return large[y*2*W+x]; },W,H));
}
- (void)testShadeBesideALineComesBack {
    const auto right=picture(false), wrong=picture(true), shown=film(right,.8f,0);
    const kept::Fit fit=[self fit:wrong to:shown];
    XCTAssertEqualWithAccuracy(fit.blur,.8f,.3f);
    const auto mended=[self keep:wrong to:shown as:fit];
    // Made as small and soft as the film again, how far it is from the film at the worst place.
    const auto far=[&](const std::vector<float> &large) {
        const auto again=film(large,.8f,0);
        float most=0;
        for (int y=8;y<H-8;y++) for (int x=8;x<W-8;x++) most=MAX(most,fabsf(again[y*W+x]-shown[y*W+x]));
        return most;
    };
    XCTAssertGreaterThan(far(wrong),.3f);
    XCTAssertLessThan(far(mended),far(wrong)*.35f);
    // What was right stays as it is, but for the finest corners.
    const auto same=[self keep:right to:shown as:[self fit:right to:shown]];
    float most=0;
    for (int y=16;y<2*H-16;y++) for (int x=16;x<2*W-16;x++) most=MAX(most,fabsf(same[y*2*W+x]-right[y*2*W+x]));
    XCTAssertLessThan(most,.1f);
}
- (void)testLinesGetNarrowEdgesAndSoftOnesStay {
    // On the left an edge that the network left 2.2 dots wide, on the right one that is soft on purpose. What is between the two gets a part of it.
    std::vector<float> large(4*W*H);
    for (int y=0;y<2*H;y++) for (int x=0;x<2*W;x++) {
        const float far=x<W ? (x-W/2+y/5.f-H/5.f)/2.2f : (x-3*W/2)/40.f;
        large[y*2*W+x]=.25f+.5f*(x<W ? MIN(1,MAX(0,.5f+far)) : 1-MIN(1,MAX(0,.5f+far)));
    }
    const auto made=[self keep:large to:film(large,.8f,0) as:{.8f,.0005f}];
    double before=0, after=0, moved=0; float soft=0;
    for (int y=20;y<2*H-20;y++) {
        for (int x=20;x<W-20;x++) {
            const float a=large[y*2*W+x], b=made[y*2*W+x];
            before+=a>.3f && a<.7f; after+=b>.3f && b<.7f; moved+=b-a;
        }
        for (int x=W+20;x<2*W-20;x++) soft=MAX(soft,fabsf(made[y*2*W+x]-large[y*2*W+x]));
    }
    XCTAssertLessThan(after,before*.65);
    XCTAssertEqualWithAccuracy(moved/(2*H-40),0,.05);       // its middle is where it was
    XCTAssertLessThan(soft,.004f);
}
- (void)testTheSliderMakesLinesDeeperAndNothingElse {
    // Grey lines on white above, and below a step from white to grey, which has no line.
    std::vector<float> large(4*W*H);
    for (int y=0;y<2*H;y++) for (int x=0;x<2*W;x++) large[y*2*W+x]=y<H ? (y%48<6 ? .4f : .9f) : (y<3*H/2 ? .9f : .4f);
    const auto shown=film(large,.8f,0);
    std::vector<float> line, step;
    for (int bold=-2;bold<=2;bold++) {
        const auto made=[self keep:large to:shown as:{.8f,.0005f} lines:kept::lines(bold)];
        line.push_back(made[(48*4+2)*2*W+W]);
        step.push_back(made[(3*H/2+20)*2*W+W]);
        XCTAssertEqualWithAccuracy(made[(48*4+28)*2*W+W],.9f,.003f);        // between the lines
    }
    for (int i=1;i<5;i++) { XCTAssertLessThan(line[i],line[i-1]-.02f); XCTAssertEqualWithAccuracy(step[i],.4f,.003f); }
    XCTAssertEqualWithAccuracy(line[2],.4f,.02f);
}
- (void)testHazeOfASoftFilmStaysOutButItsShadesDont {
    // An old film is softer in places than it is as a whole. Then a veil lies beside each line, and giving that back would bring the haze back.
    const auto right=picture(false), wrong=picture(true), softer=film(right,1.75f,0), same=film(right,1.25f,0);
    const kept::Fit fit={1.25f,.0005f};
    XCTAssertEqualWithAccuracy(kept::widest(fit),2,.001f);
    XCTAssertEqual(kept::widest({.7f,.0005f}),.7f);         // a crisp film has none
    const auto made=[self keep:right to:softer as:fit];
    double veil=0; int white=0;
    for (int y=24;y<2*H-24;y++) for (int x=24;x<2*W-24;x++) if (right[y*2*W+x]>.91f) { veil+=right[y*2*W+x]-made[y*2*W+x]; white++; }
    XCTAssertLessThan(veil/white,.003);         // .014 with all of it given back
    // A shade that the network took for a line comes back there too.
    const auto mended=[self keep:wrong to:same as:fit];
    double before=0, after=0;
    for (int k=0;k<4*W*H;k++) { before+=MAX(0,right[k]-wrong[k]); after+=MAX(0,right[k]-mended[k]); }
    XCTAssertLessThan(after,before*.5);
}
- (void)testRimsOfASharpenedFilmStayOut {
    const auto right=picture(false), shown=film(right,.6f,.8f);
    const auto mended=[self keep:right to:shown as:{.6f,.0005f}];
    const float white=*std::max_element(mended.begin(),mended.end()), rim=*std::max_element(shown.begin(),shown.end());
    XCTAssertGreaterThan(rim,.95f);
    XCTAssertLessThan(white,.925f);
}
- (void)testAnotherSceneIsNoticed {
    const auto first=picture(false);
    const auto spots=[&](int moved,float darker) {
        std::vector<float> all(kept::Spots);
        kept::spots([&](int x,int y) { return first[MIN(2*H-1,y+moved)*2*W+x]-darker; },2*W,2*H,all.data());
        return all;
    };
    const auto before=spots(0,0);
    XCTAssertFalse(kept::cut(before.data(),spots(1,0).data()));
    XCTAssertFalse(kept::cut(before.data(),spots(0,.02f).data()));      // it fades
    XCTAssertTrue(kept::cut(before.data(),spots(0,.3f).data()));
}
- (void)testAPictureWithoutEdgesDoesNotTell {
    const std::vector<float> small(W*H,.3f), large(4*W*H,.3f);
    XCTAssertFalse([self fit:large to:small].any());
    const kept::Fit known={.7f,.001f};
    XCTAssertEqual(kept::settled(known,{}).blur,.7f);
    XCTAssertEqual(kept::settled(known,{1.4f,.001f}).blur,1.4f);
    XCTAssertEqualWithAccuracy(kept::settled(known,{.8f,.001f}).blur,.725f,.001f);
}
@end
