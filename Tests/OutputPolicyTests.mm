#import <XCTest/XCTest.h>
#include "../Engine/OutputPolicy.h"
#include "../Engine/Apple/Mp4Probe.h"
#include <string>
#include <vector>

/// Swift can't read the engine's own headers, so this rule is tested here.
@interface OutputPolicyTests : XCTestCase
@end

@implementation OutputPolicyTests

- (void)testMostFilmsGoStraightFromTheDecoder {
    XCTAssertFalse(output::drawn({}, false, false, false));
    XCTAssertFalse(output::drawn({.dolbyProfile = 8}, false, false, false));
    XCTAssertFalse(output::drawn({.fullRange = true}, false, false, false));
    XCTAssertFalse(output::drawn({.hardware = false}, false, false, false));
}

- (void)testSomeFilmsMustBeDrawn {
    for (const output::Film &film : {output::Film{.dolbyProfile = 5}, output::Film{.rotation = 90}, output::Film{.halfChroma = false},
                                     output::Film{.fullRange = true, .hardware = false}, output::Film{.cropped = true}}) {
        XCTAssertTrue(output::drawn(film, false, false, false));
        XCTAssertTrue(output::drawn(film, false, true, false));     // the small window doesn't change that
    }
}

- (void)testTheViewersWishesWaitForTheSmallWindow {
    XCTAssertTrue(output::drawn({}, true, false, false));
    XCTAssertFalse(output::drawn({}, true, true, false));
    XCTAssertTrue(output::drawn({}, false, true, true));
}

- (void)testOnlyStyledSubtitlesNeedDrawing {
    for (const char *codec : {"subrip", "webvtt", "webvtt-webm", "mov_text", "text", "eia_608"}) XCTAssertTrue(output::subtitles(codec) == output::Subtitles::text);
    for (const char *codec : {"ass", "ssa"}) XCTAssertTrue(output::subtitles(codec) == output::Subtitles::styled);
    for (const char *codec : {"hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle"}) XCTAssertTrue(output::subtitles(codec) == output::Subtitles::pictures);
    XCTAssertTrue(output::subtitles("") == output::Subtitles::none);
}

- (void)testChroma {
    for (const char *format : {"yuv420p", "yuv420p10", "yuvj420p", "nv12", "p010"}) XCTAssertTrue(output::halfChroma(format));
    for (const char *format : {"yuv422p", "yuv444p10", "nv16", "p210", "gbrp"}) XCTAssertFalse(output::halfChroma(format));
}

- (void)testColourNumbers {
    XCTAssertEqual(output::primaries("bt.2020"), 9);
    XCTAssertEqual(output::transfer("pq"), 16);
    XCTAssertEqual(output::transfer("hlg"), 18);
    XCTAssertEqual(output::matrix("bt.601"), 6);
    XCTAssertEqual(output::matrix("auto"), 0);
}

/// The first bytes of films that x264 made: as whole pictures and in halves.
- (void)testFindsFilmsThatMayBeInterlaced {
    auto halved = [](const std::string &hex) {
        std::vector<uint8_t> setup;
        for (size_t i = 0; i + 1 < hex.size(); i += 2) setup.push_back((uint8_t)std::stoi(hex.substr(i, 2), nullptr, 16));
        playback::Film film;
        film.codec = playback::Film::Codec::H264;
        mp4::readSetup(film, setup.data(), setup.size());
        return film.halves;
    };
    const std::string whole = "01640028ffe1001b67640028acd940780227e5c044000003000400000300c83c60c658", half = "01640028ffe1001a67640028acd94078044fde0220000003002000000643e2c5b2c0";
    XCTAssertFalse(halved(whole));
    XCTAssertTrue(halved(half));
    // What is cut short says nothing.
    for (size_t length = 0; length < 40; length += 2) XCTAssertFalse(halved(half.substr(0, length)));
}

@end
