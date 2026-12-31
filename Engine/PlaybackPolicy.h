#pragma once
#include <algorithm>
#include <cmath>
#include <vector>

#include <string_view>
namespace playback {
// Seconds a subtitle file's server may say nothing before others are shown instead.
constexpr int subtitlePatience=20;
inline bool hdrTransfer(std::string_view gamma) {
    return gamma=="pq" || gamma=="hlg" || gamma=="st2084" || gamma=="smpte2084";
}
// How much of a film mpv keeps in memory, in MiB: what is still to come and what has just been shown. The largest films take 11 MiB
// a second, so 96 is gone after one short hiccup of the network. spare is what the system still lets the app have, or 0.
struct Buffer { int ahead, back; };
inline Buffer buffer(double spare) {
    const int ahead=(int)std::clamp(spare/8,96.,384.);
    return {ahead,ahead/3};
}
// How fast frames are really coming. Files with a varying rate state only one number.
inline double pace(double stated,double measured) {
    return measured>=1 && measured<=300 ? measured : stated;
}
// Smooth motion trusts the screen to pace every frame. If it doesn't, the picture runs through
// the film, away from its sound. One jump in a file's own times is let by, and old gains fade.
struct Runaway {
    double since=0, position=0, lead=0, ahead=0;
    void reset() { since=lead=ahead=0; }
    bool racing(double now,double at,double speed) {
        const double passed=now-since;
        if (since<=0 || passed>2) { since=now; position=at; lead=ahead=0; return false; }
        if (passed<.25) return false;
        const double gained=at-position-passed*std::max(.1,speed);
        since=now; position=at;
        lead=lead*.95+std::min(gained,.5);
        ahead=lead<.1 ? lead : ahead+gained;
        return lead>.75;
    }
    double place() const { return std::max(0.,position-ahead); }      // where it should be by now
};
// 4K, whatever its shape. Wide films have far fewer lines than 2160.
inline bool ultraHD(double width,double height) { return width>=3200 || height>=2000; }
// What a file says about its video before any of it is decoded.
struct Film {
    enum class Codec { Other, H264, HEVC, AV1 };
    enum class Light { SDR, PQ, HLG };
    Codec codec=Codec::Other;
    int width=0, height=0, bits=8, dolby=0;     // Dolby Vision as Apple would get it, so 7 is 8
    bool subsampled=true, interlaced=false;     // 4:2:0
    bool halves=false;                          // its pictures may be stored as two halves, each of its own moment, though nothing says so
    Light light=Light::SDR;
    bool raised=false;                          // Atmos or DTS:X with sound overhead, which only Apple's player keeps
    bool matroska=false;                        // repacked for Apple's player, so its sound can be changed on the way
    bool redrawn=false;                         // Apple has no decoder for it, so its pictures are decoded and stored again
    bool turned=false;                          // an MP4 that has to be turned or mirrored before it is shown, as phones store what they film
    bool playlist=false;                        // a list of pieces that Apple's player reads by itself. The rest isn't known then
    bool large() const { return ultraHD(width,height); }
    bool known() const { return codec!=Codec::Other && width>0 && height>0; }
};
// What only some devices have a decoder for.
struct Decoders { bool av1=false, deepH264=false; };
inline bool appleDecodes(const Film &f,Decoders also) {
    if (!f.known() || !f.subsampled || f.interlaced) return false;
    return (f.codec==Film::Codec::H264 && (f.bits==8 || (f.bits==10 && also.deepH264))) || (f.codec==Film::Codec::HEVC && f.bits<=10) ||
        (f.codec==Film::Codec::AV1 && also.av1 && f.bits<=10);
}
// What to tell the display about an HDR video. Some discs, such as those made from HLG
// masters, leave these at zero, and mpv then reports the 10,000 nit limit of the format.
// Apple fits the mastering peak to the display and ignores the content's own peak, so a film
// that never uses its mastering display's full range would be dimmed for nothing.
struct Light { double nits; bool declared; };
inline Light light(double mastering,double content) {
    const bool known=mastering>=100 && mastering<9999, measured=content>=50 && content<9999;
    if (!known) return {measured ? std::max(1000.,content) : 1000., measured};
    return {measured && mastering>1000 ? std::min(mastering,std::max(1000.,content)) : mastering, true};
}
enum class SourceHDR { None, DV, Plus, HDR10, PQ, HLG };
inline SourceHDR sourceHDR(std::string_view gamma,int profile,bool sceneMetadata,bool staticMetadata) {
    if (profile>0) return SourceHDR::DV;
    if (gamma=="hlg") return SourceHDR::HLG;
    if (!hdrTransfer(gamma)) return SourceHDR::None;
    if (sceneMetadata) return SourceHDR::Plus;
    return staticMetadata ? SourceHDR::HDR10 : SourceHDR::PQ;
}
// What a screen that can vary its rate should run at, so that every frame stays up equally long.
inline double screenRate(double fps,double fastest,bool keepFastest) {
    if (keepFastest || !(fps>=10)) return fastest;
    double rate=fps;
    while (rate<47) rate+=fps;
    return std::min(rate,fastest);
}

// How often the clock behind the drawing should come: at least, at most, and best.
struct Range { double least, most, best; };
// An iPad's screen has only whole parts of its 120 refreshes a second: 60, 40, 30 and 24 (Apple, "Optimizing ProMotion refresh rates"). Asked for 48 it
// takes 60, where the pictures of a film stay up for 33 and 50 ms in turn. 24 and 120 show each of them equally long. `often` is for when the clock has to
// come more often than there are pictures: 60 times where that shows them equally long too, or else 120.
inline Range screenRange(double fps,double fastest,bool parts,bool often=false) {
    const double rate=screenRate(fps,fastest,false);
    if (!parts || fastest<119 || fps<10) return {std::min(rate,48.),std::max(rate,60.),rate};
    if (often && fps<59) return std::fabs(60/fps-std::round(60/fps))<.02 ? Range{60,fastest,60} : Range{60,fastest,fastest};
    for (double part : {5.,4.,3.,2.}) {
        const double each=fastest/part, times=std::round(each/fps);
        if (times>=1 && std::fabs(each/fps-times)<.02) return {each,fastest,each};
    }
    // 25 fits none of them, and among 120 the difference is smallest. At twice the speed nobody sees that. What has more than 60 needs them all.
    return fps<31 || fps>61 ? Range{60,fastest,fastest} : Range{60,fastest,60};
}

// Whether that is no more often than there are pictures. Then one call has to make up for what the one before it missed. A Mac's clock comes twice for
// each picture of a slow film (`screenRate`), and once for those of 50 or 60 a second.
inline bool oncePerPicture(double fps,bool parts) { return parts || fps>=47; }

// Whether a film went somewhere else since the clock came last, `passed` seconds ago. Its place then was the one at the clock's next call, further on by
// `step`. A film that stops right after that is back by up to as much, and a clock of 24 has long steps: that is no jump.
inline bool jumped(double now,double before,double passed,double rate,double step) {
    return now<before-.02-step || now>before+passed*std::max(1.,rate)+.3;
}

// Something that was too much for the device. It rests, and is tried again after a while, each time a longer one, or as soon as the film
// plays slower than it did then: whoever holds a finger on it for double speed has all of it back afterwards.
struct Breather {
    double at=1, until=0, pause=30; bool on=false;
    void stop(double time,double speed) {
        on=true; at=speed;
        if (speed>1.01) { until=INFINITY; return; }
        until=time+pause; pause=std::min(pause*2,960.);
    }
    // Whether it is over now. Paused says nothing about the speed, and slower than usual is no easier than usual.
    bool ends(double time,double speed) {
        if (!on || (time<until && !(speed>0 && std::max(1.,speed)<at-.01))) return false;
        on=false;
        return true;
    }
};

// A film that stands still needs no picture after picture, so the clock behind its drawing may slow down. Not at once: what was asked for
// last may still be on its way.
struct Rest {
    double since=NAN; bool on=false;
    // Whether that is different now from what it was.
    bool changes(double time,bool still) {
        if (!still) since=NAN; else if (std::isnan(since)) since=time;
        const bool before=on;
        on=still && time-since>1;
        return on!=before;
    }
};

// Which picture of a film to ask for next, where they are made before they are due. One after the other, so none is left out however late this is
// called, and as many ahead as there is room for. What was taken counts, not what is done: that may still be on its way.
struct Ahead {
    double taken=NAN;
    // A third of a second for a film, which outlasts a moment in which the app is busy. The last of them is still to come at any time, so it's a little less.
    static int most(double fps) { return std::clamp((int)std::ceil(fps*.33),5,8); }
    // The time to ask for, or NAN while there is nothing new. `has` says whether the film has a new picture for a time.
    template <class Has> double next(double now,double fps,double rate,Has has) const {
        const double length=1/fps;
        // At the beginning, after a jump, and when the film got away from this: where it is.
        if (rate<=0 || !std::isfinite(taken) || taken+length*1.5<now || taken>now+length*(most(fps)*rate+2)) return has(now) ? now : NAN;
        for (double at=taken+length*1.5;at<=now+length*most(fps)*rate;at+=length) if (has(at)) return at;
        return NAN;
    }
};

// Which picture to ask for where the clock comes only once for each: the time to ask for, or NAN while the next one isn't due. By its time alone some
// would be passed over: when the clock comes right between two pictures, one call would be a hair too early for the next and the one after it a hair
// too late. So they are taken in their order, from a little before their time until the one after them has been due for as long. `has` says whether the
// film has a new picture for a time.
template <class Has> double inTurn(double now,double taken,double fps,Has has) {
    constexpr double Spare=.008, Step=1/120.;
    const double length=1/fps, since=now-taken-length;
    // At the beginning, after a jump, and when the film got away from this: where it is.
    if (!std::isfinite(since) || since<-length-.05 || since>=length+Spare) return has(now) ? now : NAN;
    // Parts of a film may have more pictures than it says.
    for (double at=Step/2;at<length-.002 && at<=now-taken+Spare;at+=Step) if (has(taken+at)) return taken+at;
    return since>=-Spare && has(taken+length*1.5) ? taken+length*1.5 : NAN;
}

// Whether the clock that comes once for each picture has fallen behind, so that it has to come more often for a while. Each time that is over and soon
// needed again it lasts twice as long: a clock that keeps changing is worse than one that comes too often.
struct Behind {
    double last=0, over=-INFINITY, held=1; bool on=false;
    // Whether that is different now from what it was.
    bool changes(double time,bool waits) {
        const bool before=on;
        if (waits) {
            if (!on) held=time-over<20 ? std::min(held*2,60.) : 1;
            on=true; last=time;
        } else if (on && time-last>held) { on=false; over=time; }
        return on!=before;
    }
};

// When a picture that is made should come to the screen, or 0 for at once. Its place in the film is picture, and the film is at now by the time due.
// It may be a hair further on than that: times in whole milliseconds don't fit a film's pace, and one is taken up to a millisecond before its time.
// Shown at once, such a picture would cover the one before it, and stay for the time of two.
inline double momentOf(double picture,double now,double due,double rate) {
    const double early=now-picture;
    return rate>0 && early>-.01 && early<.2 ? due-early/rate : 0;
}

// The even beat of a film whose times are kept in whole milliseconds, as in Matroska. Each of them is up to half a millisecond off, and where
// the beat falls right between two refreshes of the screen that is enough for one picture to stay too long and the next too short.
struct Beat {
    double last=NAN;
    // For each picture in turn: where it should be in the film. Its own time where that has nothing to do with the beat.
    double of(double time,double length) {
        const double steps=length>0 ? std::round((time-last)/length) : NAN, meant=last+steps*length;
        // The film's rate may be a little off, so the beat follows the times slowly.
        if (steps>=0 && steps<=24 && std::fabs(time-meant)<.0015) return last=meant+(time-meant)*.05;
        return last=time;
    }
};

struct Adaptive {
    int pressure=0, stable=0, cooldown=0;
    // Evaluate once a second outside buffering and seeks.
    int choose(int level,int ceiling,double usage,int drops,bool hot) {
        if (cooldown>0 && !hot) { --cooldown; return level; }
        pressure=(usage>.93 || drops>=2 || hot) ? pressure+1 : 0;
        stable=(!hot && usage>0 && usage<.46 && !drops) ? stable+1 : 0;
        if (pressure>=3 || (hot && pressure>=2)) {
            pressure=stable=0; cooldown=8;
            return std::max(-1,level-1);
        }
        if (stable>=30) {
            pressure=stable=0; cooldown=12;
            return std::min(ceiling,level+1);
        }
        return level;
    }
};
}
