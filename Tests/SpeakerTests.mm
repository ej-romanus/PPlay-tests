#import <XCTest/XCTest.h>
#include "../Engine/Apple/MediaBridge.h"
#include <cstring>
#include <string>
#include <vector>

/// Sound that Apple has no decoder for is decoded and stored again, and every speaker has to keep its own.
@interface SpeakerTests : XCTestCase
@end

namespace {
/// How many channels come out, and which of them have something in them.
std::vector<int> heard(smpv_sound *sound, const std::string &packet, int *channels) {
    const int32_t *samples = nullptr;
    const int count = smpv_sound_decode(sound, (const uint8_t *)packet.data(), (int)packet.size(), &samples);
    *channels = smpv_sound_channels(sound);
    std::vector<int> found;
    for (int c = 0; c < *channels; c++) for (int i = 0; i < count; i++) if (samples[i * *channels + c]) { found.push_back(c); break; }
    return found;
}
std::string low(uint32_t value, int bytes) {
    std::string all;
    for (int i = 0; i < bytes; i++) all += (char)(value >> 8 * i);
    return all;
}
/// A thousand samples of sixteen bits, with something in one channel only.
std::string wave(int channels, int one) {
    std::string all;
    for (int i = 0; i < 1000; i++) for (int c = 0; c < channels; c++) all += low(c == one ? (i & 32 ? 9000 : (uint16_t)-9000) : 0, 2);
    return all;
}
smpv_sound *open(const char *codec, const std::string &setup, int channels) {
    return smpv_sound_open(codec, (const uint8_t *)setup.data(), (int)setup.size(), 48000, channels, 16);
}
}

@implementation SpeakerTests

/// FFmpeg takes the last of three for the bass. In a film it is where people speak.
- (void)testTheThirdOfThreeIsTheMiddle {
    for (int one = 0; one < 3; one++) {
        smpv_sound *sound = open("A_PCM/INT/LIT", "", 3);
        XCTAssert(sound);
        if (!sound) return;
        int channels = 0;
        const auto found = heard(sound, wave(3, one), &channels);
        XCTAssertEqual(channels, 3);
        XCTAssert(found == std::vector<int>{one}, @"%d", one);
        smpv_sound_close(sound);
    }
}
/// Four are two in front and two behind, unless a comment at the start says others: a middle and one behind, which only seven speakers have.
- (void)testAFLACsFourChannelsStayWhereTheyAre {
    for (const char *mask : {"", "0x33", "0x107"}) for (int one = 0; one < 4; one++) {
        smpv_flac *flac = smpv_flac_open(48000, 4, 16, 1024);
        XCTAssert(flac);
        if (!flac) return;
        std::vector<int32_t> samples(1024 * 4);
        for (int i = 0; i < 1024; i++) samples[(size_t)(i * 4 + one)] = (i & 32 ? 9000 : -9000) * 65536;
        const uint8_t *data = nullptr;
        const int size = smpv_flac_encode(flac, samples.data(), &data);
        XCTAssertGreaterThan(size, 0);
        const std::string info((const char *)smpv_flac_info(flac), 34), packet((const char *)data, (size_t)size);
        const std::string words = std::string("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=") + mask;
        const std::string body = low(0, 4) + low(1, 4) + low((uint32_t)words.size(), 4) + words;
        const std::string comment = *mask ? std::string("\x84\0\0", 3) + (char)body.size() + body : "";
        smpv_sound *sound = open("A_FLAC", "fLaC" + std::string(*mask ? "\0" : "\x80", 1) + std::string("\0\0\x22", 3) + info + comment, 4);
        XCTAssert(sound);
        if (!sound) return;
        int channels = 0;
        const auto found = heard(sound, packet, &channels);
        const bool seven = !strcmp(mask, "0x107");
        XCTAssertEqual(channels, seven ? 7 : 4);
        XCTAssert(found == std::vector<int>{seven && one == 3 ? 4 : one}, @"%s, %d", mask, one);
        smpv_sound_close(sound);
        smpv_flac_close(flac);
    }
}

/// An MKV leaves out what comes before the setup of these two in other files.
- (void)testWhatAnMKVLeavesOutIsPutBack {
    std::string alac = std::string("\0\0\x10\0\0\x10\x28\x0a\x0e\x02\0\xff\0\0\0\0\0\0\0\0\0\0\xbb\x80", 24);     // 4096 samples, 16 bits, two channels, 48000
    const std::pair<const char *, std::string> cases[] = {{"A_ALAC", alac}, {"A_ALAC", alac + std::string(24, '\0')}, {"A_TTA1", ""}};
    for (const auto &[name, setup] : cases) {
        smpv_sound *sound = open(name, setup, 2);
        XCTAssert(sound, @"%s", name);
        if (sound) smpv_sound_close(sound);
    }
}

/// Films that were an AVI before have Windows' own description of their sound. The MKV around it needn't say how many bits there are.
- (void)testSoundThatWindowsDescribes {
    const std::string setup = low(1, 2) + low(2, 2) + low(48000, 4) + low(192000, 4) + low(4, 2) + low(16, 2) + low(0, 2);
    for (int bits : {16, 0}) {
        smpv_sound *sound = smpv_sound_open("A_MS/ACM", (const uint8_t *)setup.data(), (int)setup.size(), 48000, 2, bits);
        XCTAssert(sound, @"%d", bits);
        if (!sound) return;
        int channels = 0;
        XCTAssert((heard(sound, wave(2, 1), &channels) == std::vector<int>{1}), @"%d", bits);
        XCTAssertEqual(channels, 2);
        smpv_sound_close(sound);
    }
}

@end
