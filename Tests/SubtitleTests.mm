#import <XCTest/XCTest.h>
#include "../Engine/Apple/MediaBridge.h"
#include <string>
#include <vector>

/// What Apple's player shows of subtitles is drawn by our own code, with FFmpeg and libass.
@interface SubtitleTests : XCTestCase
@end

namespace {
using Bytes = std::vector<uint8_t>;

void put(Bytes &to, int64_t value, int bytes) {
    while (bytes--) to.push_back((uint8_t)(value >> 8 * bytes));
}

/// One segment of a Blu-ray subtitle, as a .sup file has it. The time is in milliseconds.
void segment(Bytes &file, int64_t time, int type, const Bytes &body) {
    file.insert(file.end(), {'P', 'G'});
    put(file, time * 90, 4);
    put(file, 0, 4);
    put(file, type, 1);
    put(file, (int64_t)body.size(), 2);
    file.insert(file.end(), body.begin(), body.end());
}

/// Shows a white box of 64 by 16 on a disc of 1920 by 1080, or nothing. Some programs give all but the first part an earlier time.
void box(Bytes &file, int64_t time, int64_t parts, int y, bool shown = true) {
    Bytes composition, window, palette{0, 0, 1, 235, 128, 128, 255}, object, line{0, 0xC0, 64, 1, 0, 0};
    for (int v : {1920, 1080}) put(composition, v, 2);
    composition.insert(composition.end(), {0x10, 0, 1, 0x80, 0, 0, (uint8_t)shown});
    if (shown) { for (int v : {0, 0, 928, y}) put(composition, v, 2); }
    put(window, 1, 1);
    put(window, 0, 1);
    for (int v : {928, y, 64, 16}) put(window, v, 2);
    put(object, 0, 2);
    object.insert(object.end(), {0, 0xC0});
    put(object, (int64_t)line.size() * 16 + 4, 3);
    for (int v : {64, 16}) put(object, v, 2);
    for (int i = 0; i < 16; i++) object.insert(object.end(), line.begin(), line.end());
    segment(file, time, 0x16, composition);
    segment(file, parts, 0x17, window);
    if (shown) {
        segment(file, parts, 0x14, palette);
        segment(file, parts, 0x15, object);
    }
    segment(file, parts, 0x80, {});
}

smpv_subs *read(const Bytes &file, const char *name) { return smpv_subs_file(file.data(), (int64_t)file.size(), name, 0, NULL, NULL); }

std::vector<std::string> lines(smpv_subs *subs) {
    std::vector<std::string> all;
    smpv_subs_each(subs, &all, [](void *to, const char *text, int64_t, int64_t) { ((std::vector<std::string> *)to)->push_back(text); });
    return all;
}
}

@implementation SubtitleTests

- (smpv_subs *)discWith:(const Bytes &)file pos:(int)pos scale:(double)scale override:(int)override {
    smpv_subs *subs = read(file, "a.sup");
    XCTAssert(subs);
    if (!subs) return NULL;
    smpv_look look{};
    look.font_size = 38, look.scale = scale, look.pos = pos, look.override = override, look.gain = 1;
    smpv_subs_look(subs, &look);
    smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
    return subs;
}

- (void)testPartsOfABluRaySubtitleCanHaveEarlierTimes {
    for (int64_t early : {0, 20}) {
        Bytes file;
        for (int i = 1; i <= 3; i++) {
            box(file, i * 10000, i * 10000 - early, 1000);
            box(file, i * 10000 + 3000, i * 10000 + 3000 - early, 1000, false);
        }
        smpv_subs *subs = [self discWith:file pos:96 scale:1 override:0];
        smpv_rect rect[4];
        for (int i = 1; subs && i <= 3; i++) {
            XCTAssertEqual(smpv_subs_draw(subs, i * 10000 + 1000, rect, 4), 1, @"%d, %lld ms early", i, early);
            XCTAssertEqual(smpv_subs_draw(subs, i * 10000 + 4000, rect, 4), 0);
        }
        smpv_subs_close(subs);
    }
}

- (void)testPicturesStayWhereTheDiscPutsThem {
    Bytes file;
    box(file, 10000, 10000, 1000);
    box(file, 20000, 20000, 40);
    smpv_rect rect[4];
    smpv_subs *subs = [self discWith:file pos:96 scale:1 override:0];
    XCTAssertEqual(smpv_subs_draw(subs, 11000, rect, 4), 1);
    XCTAssertEqualWithAccuracy(rect[0].y, 1000, .01);
    smpv_subs_close(subs);
    subs = [self discWith:file pos:96 scale:2 override:2];         // larger, around the same place
    XCTAssertEqual(smpv_subs_draw(subs, 11000, rect, 4), 1);
    XCTAssertEqualWithAccuracy(rect[0].x, 896, .01);
    XCTAssertEqualWithAccuracy(rect[0].y, 992, .01);
    XCTAssertEqualWithAccuracy(rect[0].w, 128, .01);
    smpv_subs_close(subs);
    subs = [self discWith:file pos:90 scale:1 override:1];         // the viewer moves speech, not what is at the top
    XCTAssertEqual(smpv_subs_draw(subs, 11000, rect, 4), 1);
    XCTAssertEqualWithAccuracy(rect[0].y, 892, .01);
    XCTAssertEqual(smpv_subs_draw(subs, 21000, rect, 4), 1);
    XCTAssertEqualWithAccuracy(rect[0].y, 40, .01);
    smpv_subs_close(subs);
}

- (void)testAPictureIsGoneAfterALongSkip {
    Bytes file;
    box(file, 10000, 10000, 1000);
    smpv_rect rect[4];
    smpv_subs *subs = [self discWith:file pos:96 scale:1 override:0];
    XCTAssertEqual(smpv_subs_draw(subs, 40000, rect, 4), 1);
    XCTAssertEqual(smpv_subs_draw(subs, 3000000, rect, 4), 0);
    smpv_subs_close(subs);
}

- (void)testWebSubtitlesInMatroskaLeaveTheirSettingsOut {
    smpv_subs *subs = smpv_subs_open("D_WEBVTT/SUBTITLES", NULL, 0, 0, NULL, NULL);
    XCTAssert(subs);
    if (!subs) return;
    for (std::string block : {"intro\nalign:start position:0%\nHello there", "\n\nSecond", "broken"})
        smpv_subs_add(subs, (const uint8_t *)block.data(), (int)block.size(), 1000, 2000);
    const auto all = lines(subs);
    XCTAssertEqual(all.size(), 2u);
    if (all.size() == 2) {
        XCTAssert(all[0].find("Hello there") != std::string::npos && all[0].find("align") == std::string::npos, @"%s", all[0].c_str());
        XCTAssert(all[1].find("Second") != std::string::npos);
    }
    smpv_subs_close(subs);
}

- (void)testOneDamagedLetterLosesNothingElse {
    Bytes file{0xFF, 0xFE};
    std::string text = "1\n00:00:01,000 --> 00:00:02,000\nWo#rld\n\n2\n00:00:03,000 --> 00:00:04,000\nFine\n\n3\n00:00:05,000 --> 00:00:06,000\nLast\n";
    for (char letter : text) {
        if (letter == '#') file.insert(file.end(), {0x3D, 0xD8});      // half of a letter that takes two places
        else file.insert(file.end(), {(uint8_t)letter, 0});
    }
    smpv_subs *subs = read(file, "a.srt");
    XCTAssert(subs);
    if (!subs) return;
    const auto all = lines(subs);
    XCTAssertEqual(all.size(), 3u);
    if (all.size() == 3) XCTAssert(all[2].find("Last") != std::string::npos, @"%s", all[2].c_str());
    smpv_subs_close(subs);
}

/// Old films sometimes keep their lines in the letters of one country, although Matroska asks for UTF-8.
- (void)testLinesInOldLettersOfAFilmAreRead {
    smpv_subs *subs = smpv_subs_open("S_TEXT/UTF8", NULL, 0, 0, NULL, NULL);
    XCTAssert(subs);
    if (!subs) return;
    int64_t at = 0;
    for (std::string line : {"Fine", "Caf\xE9 noir", "Caf\xC3\xA9 noir"}) smpv_subs_add(subs, (const uint8_t *)line.data(), (int)line.size(), at += 1000, 900);
    const auto all = lines(subs);
    XCTAssertEqual(all.size(), 3u);
    if (all.size() == 3) XCTAssert(all[1] == "Café noir" && all[2] == all[1], @"%s", all[1].c_str());
    smpv_subs_close(subs);
}

/// Many series only have subtitles that also tell what can be heard.
- (void)testSoundsAndNamesCanBeLeftOut {
    const std::pair<std::string, std::string> cases[] = {
        {"[door creaks]", ""}, {"ANNA: Wait. (sighs)", "Wait."}, {"- [gasps]\n- Who is it?", "Who is it?"}, {"[tense\nmusic]", ""}, {"\u266A\u266A", ""},
        {"\u266A Happy birthday \u266A", "\u266A Happy birthday \u266A"}, {"AT 10:30", "AT 10:30"}, {"- ANNA: Wait.\n- TOM: No.", "- Wait.\\N- No."},
        {"No (and I believe him completely now) no", "No (and I believe him completely now) no"}, {"Mr. Smith: hello", "Mr. Smith: hello"},
        // Japanese has wide brackets. Those of names on the picture stay, and so does what somebody thinks.
        {"\uFF08\u30C9\u30A2\u306E\u97F3\uFF09", ""}, {"\uFF08\u592A\u90CE\uFF09\u306F\u3044", "\u306F\u3044"}, {"\uFF3B\u97F3\u697D\uFF3D\n\u306F\u3044", "\u306F\u3044"},
        {"\u3010\u5341\u5E74\u524D\u3011", "\u3010\u5341\u5E74\u524D\u3011"}, {"\uFF08never", "\uFF08never"},
    };
    for (const auto &[line, want] : cases) {
        smpv_subs *subs = smpv_subs_open("S_TEXT/UTF8", NULL, 0, 2, NULL, NULL);
        XCTAssert(subs);
        if (!subs) return;
        smpv_subs_add(subs, (const uint8_t *)line.data(), (int)line.size(), 1000, 1000);
        const auto all = lines(subs);
        XCTAssertEqual(all.size(), want.empty() ? 0u : 1u, @"%s", line.c_str());
        if (all.size() == 1) XCTAssert(all[0] == want, @"%s", all[0].c_str());
        smpv_subs_close(subs);
    }
}

/// What people say goes where the viewer wants it, and a sign stays at what it belongs to.
- (void)testStyledLinesMoveAndSignsStay {
    const std::string head = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\n"
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, "
        "ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
        "Style: Default,Helvetica,60,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,40,1\n\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    const std::string text = head + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello\n"
        "Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\pos(960,800)}Hello\n";
    // Where they stand usually, lifted by half the screen, and with the controls over the lower 29 hundredths.
    double top[4][2] = {};
    const int looks[4][2] = {{96, 0}, {46, 0}, {71, 29}, {46, 29}};
    for (int i = 0; i < 4; i++) {
        smpv_subs *subs = read(Bytes(text.begin(), text.end()), "a.ass");
        XCTAssert(subs);
        if (!subs) return;
        smpv_look look{};
        look.font = "Helvetica";
        look.font_size = 52, look.scale = look.gain = 1, look.margins = 1, look.pos = looks[i][0], look.covered = looks[i][1];
        smpv_subs_look(subs, &look);
        smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
        smpv_rect rect[4];
        for (int j = 0; j < 2; j++) {
            XCTAssertEqual(smpv_subs_draw(subs, 1500 + j * 2000, rect, 4), 1);
            top[i][j] = rect[0].y;
        }
        smpv_subs_close(subs);
    }
    XCTAssertGreaterThan(top[0][0], 900);
    // libass counts the hundredths over the height without the line's own margin.
    XCTAssertEqualWithAccuracy(top[0][0] - top[1][0], 520, 25);
    XCTAssertEqualWithAccuracy(top[0][0] - top[2][0], 302, 15);
    XCTAssertEqualWithAccuracy(top[3][0], top[1][0], 1);           // it is above the controls already
    for (int i = 1; i < 4; i++) XCTAssertEqualWithAccuracy(top[i][1], top[0][1], 1);
}

- (void)testLinesGoToTheSideAndSignsStay {
    const std::string head = "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\n"
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, "
        "ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
        "Style: Default,Helvetica,20,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,14,1\n\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    const std::string styled = head + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello\n"
        "Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\pos(320,100)}Hello\n";
    const std::string plain = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
    for (int kind = 0; kind < 2; kind++) {
        const std::string &text = kind ? styled : plain;
        smpv_subs *subs = smpv_subs_file((const uint8_t *)text.data(), (int64_t)text.size(), kind ? "a.ass" : "a.srt", !kind, NULL, NULL);
        XCTAssert(subs);
        if (!subs) return;
        for (double side : {0., .25, -.25, .1, 0.}) {
            smpv_look look{};
            look.font = "Helvetica";
            look.font_size = 52, look.scale = look.gain = look.margins = look.border_style = look.align_y = 1, look.border = 2;
            look.color = 0xFFFFFFFF, look.border_color = 0xFF, look.margin_x = 25, look.margin_y = 28, look.pos = 96;
            look.side = side;
            smpv_subs_look(subs, &look);
            smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
            smpv_rect rect[4];
            XCTAssertEqual(smpv_subs_draw(subs, 1500, rect, 4), 1);
            XCTAssertEqualWithAccuracy(rect[0].x + rect[0].w / 2, 960 + side * 1920, 12, @"%d at %g", kind, side);
            if (!kind) continue;
            XCTAssertEqual(smpv_subs_draw(subs, 3500, rect, 4), 1);
            XCTAssertEqualWithAccuracy(rect[0].x + rect[0].w / 2, 960, 12, @"at %g", side);
        }
        smpv_subs_close(subs);
    }
}

/// Anywhere on the screen, never cut off, and near a side in more and shorter lines. Signs stay.
- (void)testAWidthPutsThemOnOneLine {
    const std::string text = "1\n00:00:01,000 --> 00:00:02,000\nAnother\n5.0 Proline.\n\n2\n00:00:03,000 --> 00:00:04,000\n- Is it far?\n- Not very.\n\n"
        "3\n00:00:05,000 --> 00:00:06,000\nANNA: Is it far?\nBEN: Not very.\n";
    smpv_subs *subs = read(Bytes(text.begin(), text.end()), "a.srt");
    XCTAssert(subs);
    if (!subs) return;
    double high[3][2], broad[3][2];
    for (int wide = 0; wide < 2; wide++) {
        smpv_look look{};
        look.font = "Helvetica";
        look.font_size = 52, look.scale = look.gain = look.margins = look.border_style = look.align_y = 1, look.border = 2;
        look.color = 0xFFFFFFFF, look.border_color = 0xFF, look.margin_x = 25, look.margin_y = 28, look.pos = 96;
        look.free = 1, look.x = wide ? .31 : .1, look.y = 1, look.wide = wide ? .6 : 0;
        smpv_subs_look(subs, &look);
        smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
        for (int which = 0; which < 3; which++) {
            smpv_rect rect[4];
            XCTAssertEqual(smpv_subs_draw(subs, 1500 + 2000 * which, rect, 4), 1);
            high[which][wide] = rect[0].h, broad[which][wide] = rect[0].w;
            XCTAssert(rect[0].x >= 0 && rect[0].x + rect[0].w <= 1920 && rect[0].y + rect[0].h <= 1080);
        }
    }
    XCTAssertLessThan(high[0][1], high[0][0] * .7);
    XCTAssertGreaterThan(broad[0][1], broad[0][0] * 1.3);
    // Two people keep a line each.
    XCTAssertGreaterThan(high[1][1], high[0][1] * 1.5);
    XCTAssertGreaterThan(high[2][1], high[0][1] * 1.5);
    smpv_subs_close(subs);
}

- (void)testLinesGoAnywhereAndFitIn {
    const std::string text = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nWrapStyle: 2\n\n[V4+ Styles]\n"
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, "
        "ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
        "Style: Default,Helvetica,60,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,40,1\n\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
        "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\pos(300,300)}Shop\n"
        "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,We should have left before\\Nthe storm reached the harbour.\n";
    const std::string plain = "1\n00:00:01,000 --> 00:00:02,000\nWe should have left before\nthe storm reached the harbour.\n";
    for (int kind = 0; kind < 2; kind++) for (double scale : {1., 6.}) {
        const std::string &from = kind ? text : plain;
        smpv_subs *subs = read(Bytes(from.begin(), from.end()), kind ? "a.ass" : "a.srt");
        XCTAssert(subs);
        if (!subs) return;
        double usual = 0, sign = -1;
        for (auto [x, y] : std::vector<std::pair<double, double>>{{.5, 1}, {.5, .5}, {.5, 0}, {.4, .33}, {1, .5}, {0, 1}}) {
            smpv_look look{};
            look.font = "Helvetica";
            look.font_size = 52, look.scale = scale, look.gain = look.margins = look.border_style = look.align_y = 1, look.border = 2;
            look.color = 0xFFFFFFFF, look.border_color = 0xFF, look.margin_x = 25, look.margin_y = 28, look.pos = 96;
            look.override = scale == 1 ? 0 : 2, look.free = 1, look.x = x, look.y = y;
            smpv_subs_look(subs, &look);
            smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
            smpv_rect rect[4];
            XCTAssertEqual(smpv_subs_draw(subs, 1500, rect, 4), kind + 1);
            const smpv_rect &line = rect[kind];
            XCTAssert(line.x >= 0 && line.y >= 0 && line.x + line.w <= 1920 && line.y + line.h <= 1080, @"%d at %g %g, size %g", kind, x, y, scale);
            if (kind) {
                if (sign < 0) sign = rect[0].x;
                XCTAssertEqual(rect[0].x, sign);
            }
            XCTAssertEqual(smpv_subs_draw(subs, 1500, rect, 4), -1);        // nothing changed
            if (scale > 1) continue;
            if (!usual) usual = line.w;
            if (x > 0 && x < 1) {
                XCTAssertEqualWithAccuracy(line.x + line.w / 2, x * 1920, 12);
                XCTAssertEqualWithAccuracy(line.y / (1080 - line.h), y, .05);
            } else {
                XCTAssertLessThan(line.w, usual * .5);
                XCTAssertGreaterThan(line.h, 200);
                XCTAssertLessThan(x ? 1920 - line.x - line.w : line.x, 30);
            }
        }
        smpv_subs_close(subs);
    }
}

/// A seek within a line, and the panel that moves subtitles, take the line away for a moment.
- (void)testALineThatComesBackIsDrawnAgain {
    smpv_subs *subs = smpv_subs_open("S_TEXT/UTF8", NULL, 0, 1, NULL, "Helvetica");
    XCTAssert(subs);
    if (!subs) return;
    smpv_look look{};
    look.font = "Helvetica";
    look.font_size = 55;
    look.scale = look.gain = 1;
    look.border = 2;
    look.color = 0xFFFFFFFF;
    look.border_color = 0xFF;
    look.border_style = look.align_y = 1;
    look.pos = 96;
    smpv_subs_look(subs, &look);
    smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
    smpv_rect rect[4];
    smpv_subs_say(subs, "Hello");
    XCTAssertEqual(smpv_subs_draw(subs, 0, rect, 4), 1);
    XCTAssertEqual(smpv_subs_draw(subs, 0, rect, 4), -1);
    smpv_subs_say(subs, "");
    XCTAssertEqual(smpv_subs_draw(subs, 0, rect, 4), 0);
    smpv_subs_say(subs, "Hello");
    XCTAssertEqual(smpv_subs_draw(subs, 0, rect, 4), 1);
    smpv_subs_close(subs);
}

/// A sign is drawn in layers, and without its look they are the same words.
- (void)testASignInLayersIsOneLineOfPlainText {
    const std::string head = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, Alignment\nStyle: Default,Helvetica,20,2\n\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    const std::string one = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\bord3}SHOP OPEN\n";
    double height[2] = {};
    for (int i = 0; i < 2; i++) {
        const std::string text = head + one + (i ? "Dialogue: 1,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\blur2}SHOP OPEN\n" + one : "");
        smpv_subs *subs = smpv_subs_file((const uint8_t *)text.data(), (int64_t)text.size(), "a.ass", 1, NULL, NULL);
        XCTAssert(subs);
        if (!subs) return;
        smpv_look look{};
        look.font = "Helvetica";
        look.font_size = 52, look.scale = look.gain = look.margins = look.border_style = look.align_y = 1, look.border = 2, look.color = 0xFFFFFFFF, look.border_color = 0xFF, look.pos = 96;
        smpv_subs_look(subs, &look);
        smpv_subs_frame(subs, 1920, 1080, 0, 0, 0, 0, 1920, 1080);
        smpv_rect rect[4];
        XCTAssertEqual(smpv_subs_draw(subs, 1500, rect, 4), 1);
        height[i] = rect[0].h;
        smpv_subs_close(subs);
    }
    XCTAssertGreaterThan(height[0], 0);
    XCTAssertEqual(height[0], height[1]);
}

- (void)testWebSubtitlesStandWhereTheyBelong {
    const std::string text = "WEBVTT\n\n00:01.000 --> 00:02.000 line:5% align:start\nabove\n\n00:03.000 --> 00:04.000 line:0\nfirst row\n\n"
        "00:05.000 --> 00:06.000 line:50%\nmiddle\n\n00:07.000 --> 00:08.000 line:-1\nlast row\n\n00:09.000 --> 00:10.000 line:84%\nlow\n\n00:11.000 --> 00:12.000\nusual\n";
    smpv_subs *subs = read(Bytes(text.begin(), text.end()), "a.vtt");
    XCTAssert(subs);
    if (!subs) return;
    XCTAssert((lines(subs) == std::vector<std::string>{"{\\an8}above", "{\\an8}first row", "{\\an5}middle", "last row", "low", "usual"}));
    smpv_subs_close(subs);
    subs = smpv_subs_open("D_WEBVTT/SUBTITLES", NULL, 0, 0, NULL, NULL);
    const std::string block = "name\nline:10%\nabove";
    smpv_subs_add(subs, (const uint8_t *)block.data(), (int)block.size(), 1000, 2000);
    XCTAssert(lines(subs) == std::vector<std::string>{"{\\an8}above"});
    smpv_subs_close(subs);
}

- (void)testLettersWrittenAsNamesAreRead {
    const std::pair<std::string, std::string> cases[] = {
        {"Tom &amp; Jerry", "Tom & Jerry"}, {"it&#39;s &#x201C;it&#x201D;", "it's \u201Cit\u201D"}, {"Plain & simple; &unknown; &#0;", "Plain & simple; &unknown; &#0;"},
        {"&#123;x&#125;", "&#123;x&#125;"}, {"&#9834;&#9834;", ""}, {"&#91;door&#93; Hi", "Hi"},
    };
    for (const auto &[line, want] : cases) {
        smpv_subs *subs = smpv_subs_open("S_TEXT/UTF8", NULL, 0, 2, NULL, NULL);       // without what can be heard
        XCTAssert(subs);
        if (!subs) return;
        smpv_subs_add(subs, (const uint8_t *)line.data(), (int)line.size(), 1000, 1000);
        const auto all = lines(subs);
        XCTAssert(all == (want.empty() ? std::vector<std::string>{} : std::vector<std::string>{want}), @"%s", all.empty() ? "" : all[0].c_str());
        smpv_subs_close(subs);
    }
}

- (void)testTheViewersFontCountsInPlainSubtitles {
    smpv_subs *subs = smpv_subs_open("S_TEXT/UTF8", NULL, 0, 0, NULL, NULL);
    XCTAssert(subs);
    if (!subs) return;
    for (std::string line : {"<font face=\"Arial\" size=\"24\">Big</font>", "<font size=\"24\" color=\"#ff0000\">Red</font>", "{\\fscx90\\fs20}Wide {note}"})
        smpv_subs_add(subs, (const uint8_t *)line.data(), (int)line.size(), 1000, 1000);
    for (const auto &line : lines(subs)) {
        XCTAssert(line.find("\\fn") == std::string::npos && line.find("\\fs2") == std::string::npos && line.find("{}") == std::string::npos, @"%s", line.c_str());
        if (line.find("Red") != std::string::npos) XCTAssert(line.find("\\c&H") != std::string::npos, @"%s", line.c_str());
        if (line.find("Wide") != std::string::npos) XCTAssert(line.find("{note}") != std::string::npos, @"%s", line.c_str());
    }
    smpv_subs_close(subs);
}

- (void)testWideLettersNeedNoMark {
    const std::string text = "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,000\nLast\n";
    for (int first = 0; first < 2; first++) {
        Bytes file;
        for (char letter : text) { if (first) file.push_back(0); file.push_back((uint8_t)letter); if (!first) file.push_back(0); }
        smpv_subs *subs = read(file, "a.srt");
        XCTAssert(subs);
        if (!subs) continue;
        XCTAssert((lines(subs) == std::vector<std::string>{"Hello", "Last"}));
        smpv_subs_close(subs);
    }
}

/// Without numbers, with odd times, and in the two old kinds that count pictures or tenths of a second.
- (void)testFilesThatNoReaderTakesAreReadToo {
    const std::pair<std::string, std::vector<std::string>> cases[] = {
        {"00:00:01,000 --> 00:00:02,000\n1984\n\n00:00:03,000 --> 00:00:04,000\nTwo\n", {"1984", "Two"}},
        {"00:00:01,000 --> 00:00:02,000\n[door]\n{x}\n\n00:00:03,000 --> 00:00:04,000\nTwo\n", {"[door]\\N{x}", "Two"}},
        {"1\n00:01,000 --> 00:02,000\nOne\n\n2\n00:03,000 --> 00:04,000\nTwo\n", {"One", "Two"}},
        {"1\n00:00:01:000-->00:00:02:000\nOne\n\n2\n00:00:03:000-->00:00:04:000\nTwo\n", {"One", "Two"}},
        {"{1}{1}25.000\n{25}{50}One|more\n{75}{100}Two\n", {"One\\Nmore", "Two"}},
        {"[10][20]One|more\n[30][40]Two\n", {"One\\Nmore", "Two"}},
    };
    for (const auto &[text, want] : cases) {
        smpv_subs *subs = read(Bytes(text.begin(), text.end()), "a.srt");
        XCTAssert(subs, @"%s", text.c_str());
        if (!subs) continue;
        XCTAssert(lines(subs) == want, @"%s", text.c_str());
        std::vector<int64_t> starts;
        smpv_subs_each(subs, &starts, [](void *to, const char *, int64_t start, int64_t) { ((std::vector<int64_t> *)to)->push_back(start); });
        XCTAssert((starts == std::vector<int64_t>{1000, 3000}), @"%s", text.c_str());
        smpv_subs_close(subs);
    }
    const std::string page = "<html>404 --> not found</html>\n";
    XCTAssert(!read(Bytes(page.begin(), page.end()), "a.srt"));
}

@end
