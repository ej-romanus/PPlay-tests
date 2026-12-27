#pragma once
#include <string_view>

// mpv has two ways to show a film. The direct one hands the decoder's own frames to iOS, without a copy
// and without drawing. The other draws every frame, so it is only for films and wishes that need it.
namespace output {
struct Film {
    int dolbyProfile=0, rotation=0;
    bool halfChroma=true, fullRange=false, hardware=true, cropped=false;
};
// The direct output takes 4:2:0 as it is. Anything else would be converted on the processor.
inline bool halfChroma(std::string_view format) {
    return format.find("420")!=format.npos || format=="nv12" || format=="nv21" || format=="p010" || format=="p012" || format=="p016";
}
// Frames that aren't the hardware decoder's own always go out as limited range.
inline bool mustBeDrawn(const Film &film) {
    return film.dolbyProfile==5 || film.rotation%360!=0 || !film.halfChroma || (film.fullRange && !film.hardware) || film.cropped;
}
// Only drawing puts the signs of styled subtitles in their place, with the frame they belong to. Plain text
// goes over the direct output. mpv draws pictures there, but never below the film.
enum class Subtitles { none, text, styled, pictures };
inline Subtitles subtitles(std::string_view codec) {
    if (codec.empty()) return Subtitles::none;
    if (codec=="ass" || codec=="ssa") return Subtitles::styled;
    for (const char *name : {"hdmv_pgs_subtitle","dvd_subtitle","dvb_subtitle","dvb_teletext","xsub","arib_caption"}) if (codec==name) return Subtitles::pictures;
    return Subtitles::text;
}
// The small window can only show the direct output.
inline bool drawn(const Film &film,bool viewerWants,bool smallWindow,bool directFailed) {
    return directFailed || mustBeDrawn(film) || (viewerWants && !smallWindow);
}

// The standard's numbers (ITU-T H.273) for the names mpv uses. 0 when there is none.
inline int primaries(std::string_view name) {
    if (name=="bt.709") return 1;
    if (name=="bt.470m") return 4;
    if (name=="bt.601-625") return 5;
    if (name=="bt.601-525") return 6;
    if (name=="bt.2020") return 9;
    if (name=="dci-p3") return 11;
    if (name=="display-p3") return 12;
    return name=="ebu3213" ? 22 : 0;
}
inline int transfer(std::string_view name) {
    if (name=="bt.1886") return 1;
    if (name=="linear") return 8;
    if (name=="srgb") return 13;
    if (name=="pq") return 16;
    if (name=="st428") return 17;
    return name=="hlg" ? 18 : 0;
}
inline int matrix(std::string_view name) {
    if (name=="bt.709") return 1;
    if (name=="bt.601") return 6;
    if (name=="smpte-240m") return 7;
    if (name=="bt.2020-ncl" || name=="dolbyvision") return 9;      // what a Dolby Vision film is underneath
    return name=="bt.2020-cl" ? 10 : 0;
}
}
