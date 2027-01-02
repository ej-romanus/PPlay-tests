#pragma once
// The player library's own decoders and subtitle renderer, by short names.
#include "MediaBridge.h"

struct MediaBridge {
#define SMPV_CALLS(X) X(sound_open) X(sound_decode) X(sound_want) X(sound_rate) X(sound_channels) X(sound_bits) X(sound_close) \
    X(flac_open) X(flac_info) X(flac_encode) X(flac_close) \
    X(aac_open) X(aac_setup) X(aac_encode) X(aac_close) X(only_said) \
    X(subs_open) X(subs_file) X(subs_kind) X(subs_each) X(subs_font) X(subs_look) X(subs_frame) X(subs_add) X(subs_say) X(subs_clear) X(subs_draw) X(subs_close)
#define X(name) decltype(&smpv_##name) name=&smpv_##name;
    SMPV_CALLS(X)
#undef X
#undef SMPV_CALLS
    static const MediaBridge &get() {
        static const MediaBridge shared{};
        return shared;
    }
};
