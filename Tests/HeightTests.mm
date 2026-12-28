#import <XCTest/XCTest.h>
#define PPLAY_DTSX 1
#include "../Engine/Apple/SoundConvert.h"
#include "../Libraries/DTSX/tests/film.h"

/// The way of a DTS track from the file to what Apple's player gets, with made-up noise.
@interface HeightTests : XCTestCase
@end

@implementation HeightTests

static const int kBed=0x1BF, kPlaces=12;     // C L R Ls Rs LFE and a pair behind

static int32_t Noise(int64_t i,int channel) {
    uint32_t v=(uint32_t)i*2654435761u+(uint32_t)channel*40503u;
    v^=v>>15; v*=2246822519u; v^=v>>13;
    return (int32_t)(v%4000001)-2000000;
}

static mkv::Bytes Packet(int n,bool tall) {
    const int channels=tall ? 12 : 8;
    std::vector<int32_t> samples((size_t)(FILM_COUNT*channels));
    for (int i=0;i<FILM_COUNT;i++) {
        int32_t *v=&samples[(size_t)(i*channels)];
        for (int c=0;c<channels;c++) v[c]=Noise((int64_t)n*FILM_COUNT+i,c);
        // Films also put the height in the speakers below, a little quieter.
        static const int below[]={1,2,6,7};
        if (tall) for (int k=0;k<4;k++) v[below[k]]+=(int32_t)(((int64_t)v[8+k]*23170+16384)>>15);
    }
    std::vector<uint8_t> packet(FILM_LARGEST);
    const int size=film_packet(packet.data(),kBed,tall,samples.data());
    return mkv::bytes(packet.data(),(size_t)size);
}

static mkv::Track Track(void) {
    mkv::Track t;
    t.type=2; t.number=1; t.codec="A_DTS"; t.rate=48000; t.channels=8;
    return t;
}

- (void)testDTSXKeepsItsHeight {
    mkv::Track t=Track();
    sound::HeightProbe height;
    for (int n=0;n<12 && !height.found;n++) height.feed(t,Packet(n,true));
    XCTSkipUnless(sound::Height::accepted(),@"This system doesn't play it");
    XCTAssertEqual(height.found,1);
    sound::Probe plain;
    int known=0;
    for (int n=0;n<12 && !known;n++) known=plain.feed(t,Packet(n,true));
    XCTAssertEqual(known,1);
    XCTAssertEqual(t.outChannels,8u);
    mkv::describeHeight(t,48000);

    // Two pieces that have to join without a gap or a click.
    const int packets=200, half=93;
    std::vector<int32_t> out;
    sound::Tail tail;
    for (int piece=0;piece<2;piece++) {
        const int from=piece ? half : 0, to=piece ? packets : half;
        const double start=from*FILM_COUNT/48000., stop=to*FILM_COUNT/48000.;
        const sound::Tail before=tail;
        sound::Converter converter(t,1000,start,piece ? &before : nullptr);       // a tick is a microsecond
        XCTAssert(converter.ok());
        mkv::Bytes data;
        std::vector<sound::Packet> list;
        for (int n=from;n<to;n++) {
            const mkv::Bytes one=Packet(n,true);
            list.push_back({data.size(),one.size(),(int64_t)llround(n*FILM_COUNT/0.048)});
            data+=one;
        }
        sound::Converted made;
        XCTAssert(converter.feed((const uint8_t *)data.data(),list.data(),list.size(),made));
        XCTAssert(converter.finish(stop,piece==1,made,tail));
        XCTAssertEqual(made.damaged,0);
        XCTAssertFalse(tail.flat);
        for (auto &f : made.frames) for (size_t at=f.at;at+3<=f.at+f.size;at+=3) {
            const auto *p=(const uint8_t *)made.data.data()+at;
            out.push_back((int32_t)((uint32_t)p[0]<<8|(uint32_t)p[1]<<16|(uint32_t)p[2]<<24)>>8);
        }
    }
    XCTAssertGreaterThanOrEqual(out.size(),(size_t)(packets*FILM_COUNT*kPlaces));
    static const int from[kPlaces]={1,2,0,5,3,4,6,7,8,9,10,11};
    int wrong=0;
    for (int i=2*FILM_COUNT;i<packets*FILM_COUNT;i++) for (int c=0;c<kPlaces;c++) wrong+=abs(out[(size_t)(i*kPlaces+c)]-Noise(i,from[c]))>1;
    XCTAssertEqual(wrong,0);
}

- (void)testOrdinaryDTSHasNoHeight {
    const mkv::Track t=Track();
    sound::HeightProbe height;
    int fed=0;
    while (!height.found && fed<100) height.feed(t,Packet(fed++,false));
    XCTAssertEqual(height.found,-1);
    XCTAssertLessThanOrEqual(fed,sound::Height::of(t)->start);
}
@end
