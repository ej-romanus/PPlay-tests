#import <XCTest/XCTest.h>
#import <vector>
#import "../Engine/Apple/Shaders/PPCleaner.h"

/// The haze that a film's blurry colour leaves beside crisp lines goes, and every colour that is meant stays.
@interface CleanerTests : XCTestCase
@end

namespace {
constexpr int W=320, H=180;
struct Dot { float light, blue, red; };
// On skin: a slanted black line, a red mouth with a black outline, a blush as bright as the skin around it, and a blue coat with a golden cord, no lighter than
// the coat is.
Dot drawn(float x,float y) {
    const bool mouth=x>360 && x<440 && y>60 && y<140, inside=x>364 && x<436 && y>64 && y<136;
    if (fabsf(x-y/3-120)<2.5f || (mouth && !inside)) return {.1f,0,0};
    if (mouth) return {.45f,-.05f,.25f};
    if (x>320 && x<440 && y>190) return fabsf(x-380)<5 ? Dot{.37f,-.02f,-.01f} : fabsf(x-380)<8 ? Dot{.1f,0,0} : Dot{.35f,.07f,-.05f};
    if (x>520 && x<580 && y>200 && y<260) return {.75f,-.02f,.14f};
    return {.75f,-.06f,.08f};
}
// One colour as the film has it: soft, a little aside, for every fourth dot, and sharpened.
std::vector<float> film(int which,float right,float down) {
    const int w=2*W, h=2*H;
    std::vector<float> all(w*h), soft(w*h), small(W*H/4), out(W*H/4);
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) { const Dot dot=drawn(x+.5f,y+.5f); all[y*w+x]=which ? dot.red : dot.blue; }
    for (int way=0;way<2;way++) {
        for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
            float sum=0, whole=0;
            for (int i=-6;i<=6;i++) {
                const float share=expf(-i*i/8.f);
                sum+=share*all[way ? MIN(MAX(y+i,0),h-1)*w+x : y*w+MIN(MAX(x+i,0),w-1)]; whole+=share;
            }
            soft[y*w+x]=sum/whole;
        }
        all.swap(soft);
    }
    for (int y=0;y<H/2;y++) for (int x=0;x<W/2;x++) {
        const float fx=MIN(MAX(4*x+.5f+right,0.f),w-1.001f), fy=MIN(MAX(4*y+1.5f+down,0.f),h-1.001f), a=fx-(int)fx, b=fy-(int)fy;
        const float *p=&all[(int)fy*w+(int)fx];
        small[y*W/2+x]=(p[0]*(1-a)+p[1]*a)*(1-b)+(p[w]*(1-a)+p[w+1]*a)*b;
    }
    for (int y=0;y<H/2;y++) for (int x=0;x<W/2;x++) {
        float near=0;
        for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) near+=small[MIN(MAX(y+j,0),H/2-1)*W/2+MIN(MAX(x+i,0),W/2-1)]*(i ? .25f : .5f)*(j ? .25f : .5f);
        out[y*W/2+x]=2*small[y*W/2+x]-near;
    }
    return out;
}
}

@implementation CleanerTests
- (void)testHazeBesideLinesGoesAndColoursStay {
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    PPCleaner *cleaner=[[PPCleaner alloc] initWithDevice:device];
    XCTAssertNotNil(cleaner);
    auto texture=[&](MTLPixelFormat format,int width,int height) {
        MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
        what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite; what.storageMode=MTLStorageModeShared;
        return [device newTextureWithDescriptor:what];
    };
    // Light has room beside the picture, and whatever is in there must not count.
    constexpr int Row=2*W+16;
    std::vector<__fp16> light(Row*2*H,(__fp16)7);
    for (int y=0;y<2*H;y++) for (int x=0;x<2*W;x++) light[y*Row+x]=drawn(x+.5f,y+.5f).light;
    const auto blue=film(0,1.4f,1.2f), red=film(1,-1.2f,-1.4f);
    std::vector<uint16_t> colours(W*H/2), clean(W*H/2);
    for (int i=0;i<W*H/4;i++) { colours[2*i]=(uint16_t)lroundf(blue[i]*896+512)<<6; colours[2*i+1]=(uint16_t)lroundf(red[i]*896+512)<<6; }
    id<MTLTexture> large=texture(MTLPixelFormatR16Float,Row,2*H), from=texture(MTLPixelFormatRG16Unorm,W/2,H/2), to=texture(MTLPixelFormatRG16Unorm,W/2,H/2);
    [large replaceRegion:MTLRegionMake2D(0,0,Row,2*H) mipmapLevel:0 withBytes:light.data() bytesPerRow:Row*2];
    [from replaceRegion:MTLRegionMake2D(0,0,W/2,H/2) mipmapLevel:0 withBytes:colours.data() bytesPerRow:W*2];
    const float range[]={65535.f/64/896,-512/896.f}, place[]={0,.25f}, given[]={1,0};
    // None of these colours goes along with light. That a line's own does, and keeps it, is tested with whole pictures (ShaderDrawTests).
    id<MTLTexture> changes=texture(MTLPixelFormatRGBA16Float,W/4,H/4);
    const std::vector<__fp16> none(W/4*(H/4)*4);
    [changes replaceRegion:MTLRegionMake2D(0,0,W/4,H/4) mipmapLevel:0 withBytes:none.data() bytesPerRow:W/4*8];
    XCTAssertNotNil([cleaner placeFor:from]);
    id<MTLCommandBuffer> command=[[device newCommandQueue] commandBuffer];
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    [cleaner clean:from into:to light:large given:given changes:changes size:MTLSizeMake(W,H,1) range:range place:place noise:.002f on:encoder];
    [encoder endEncoding]; [command commit]; [command waitUntilCompleted];
    XCTAssertEqual(command.status,MTLCommandBufferStatusCompleted);
    [to getBytes:clean.data() bytesPerRow:W*2 fromRegion:MTLRegionMake2D(0,0,W/2,H/2) mipmapLevel:0];

    double before=0, after=0, mouth=0, gold=0, kept=0; int beside=0, changed=0;
    for (int y=0;y<H/2;y++) for (int x=0;x<W/2;x++) {
        const float X=4*x+1, Y=4*y+2, far=fabsf(X-Y/3-120)*.9487f;
        const uint16_t *a=&colours[(y*W/2+x)*2], *b=&clean[(y*W/2+x)*2];
        // How far from the skin's own colour, of 255.
        auto off=[&](const uint16_t *c) { return hypotf(c[0]*range[0]/65535+range[1]+.06f,c[1]*range[0]/65535+range[1]-.08f)*255; };
        if (X<300 && far>5 && far<9) { before+=off(a); after+=off(b); beside++; }
        if (X>376 && X<424 && Y>76 && Y<124) mouth=MAX(mouth,fabs(b[1]*range[0]/65535+range[1]-.25)*255);
        // How much less blue than the coat the cord is.
        if (X>376 && X<384 && Y>220 && Y<330) { gold+=.07-a[0]*range[0]/65535-range[1]; kept+=.07-b[0]*range[0]/65535-range[1]; }
        if (X>456) changed=MAX(changed,MAX(abs(a[0]-b[0]),abs(a[1]-b[1])));
    }
    NSLog(@"Haze beside the line: %.2f of 255 in the film, %.2f without. The mouth's red is off by %.2f. A thin cord keeps %.2f of its gold.",before/beside,after/beside,mouth,kept/gold);
    XCTAssertGreaterThan(before/beside,1.);
    XCTAssertLessThan(after/beside,.5);
    XCTAssertLessThan(mouth,1);
    XCTAssertGreaterThan(kept/gold,.75);
    // Without a line nothing happens, to the last bit.
    XCTAssertEqual(changed,0);
}
@end
