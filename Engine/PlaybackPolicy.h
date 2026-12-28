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
// What the lock screen was last told. It counts on from there by itself.
struct ReportedClock {
    double at=0, position=0, duration=-1, rate=0;
    bool changed(double now,double p,double d,double r) {
        double shown=position+(now-at)*rate;
        if (std::abs(d-duration)<.5 && r==rate && std::abs(p-shown)<1.5) return false;
        at=now; position=p; duration=d; rate=r;
        return true;
    }
};
// Calls and alarms stop playback. Start again only if they were what stopped it.
struct Interruption {
    bool resume=false; double waiting=-1;
    void began(bool playing) { resume|=playing; waiting=-1; }
    void cancel() { resume=false; waiting=-1; }     // the viewer has since chosen for themselves
    // True to play now. With the app out of sight, it waits for the viewer to come back.
    bool ended(double now,bool allowed,bool background) {
        bool play=resume && allowed;
        resume=false;
        waiting=play && background ? now : -1;
        return play && !background;
    }
    bool returned(double now) {
        bool play=waiting>=0 && now-waiting<30;
        waiting=-1;
        return play;
    }
};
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
struct AppleProgress {
    double previous=-1, lastAdvance=0;
    // While more of the film keeps arriving, it is slow and not stuck.
    bool stalled(double now,double position,bool inactive,bool arriving=false) {
        if (inactive || previous<0 || std::abs(position-previous)>.03) {
            previous=position;
            lastAdvance=now;
        }
        return now-lastAdvance>=(arriving ? 60 : 15);
    }
};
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
// Line AVPlayer up with a video that is still playing in mpv. An exact seek makes
// AVPlayer fetch everything since the last keyframe in small sequential reads,
// which can take 20 seconds on a slow stream. Land on the first keyframe ahead
// of mpv instead, then switch when mpv reaches it.
struct AppleHandoff {
    enum class Step { Wait, Seek, Switch };
    double target=-1, lead=.5, began=0, origin=0, gap=-1;
    bool seeking=false, frozen=false;
    // A long piece on a slow link can take half a minute. Aiming too close would never catch up.
    void measured(double seconds) { lead=std::clamp(std::max(lead,seconds),.5,45.); }
    // It opened where the film should start, which nothing else is playing yet.
    void opened(double at) { target=origin=at; frozen=true; }
    void landed(double now,double position) {
        seeking=false; target=position; gap=-1;
        measured((now-began)*1.25+.3);
    }
    Step next(double now,double position,double duration,double rate,bool paused) {
        if (seeking) return Step::Wait;
        rate=std::max(1.,rate);
        double ahead=target-position;
        if (target>=0) {
            // While paused, the frame may move back to its keyframe.
            if (paused && frozen && std::abs(position-origin)<=.05) return Step::Switch;
            if (ahead<=.05 && ahead>=-.6*rate) return Step::Switch;
            if (gap<0) gap=ahead;
            // Beyond a normal keyframe gap, the viewer jumped back during the seek.
            if (!paused && ahead>0 && ahead<=gap+1 && ahead<=lead*rate+12) return Step::Wait;
        }
        origin=position; frozen=paused; began=now; seeking=true;
        target=std::min(paused ? position : position+lead*rate,duration);
        return Step::Seek;
    }
};
// Exact seeks are only fast inside the buffer. Elsewhere accept a nearby keyframe,
// without letting a short skip land back where it started.
inline double appleSeekTolerance(double from,double to,bool buffered) {
    return buffered ? 0 : std::min(5.,std::abs(to-from)/2);
}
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
    bool playlist=false;                        // a list of pieces that Apple's player reads by itself. The rest isn't known then
    bool large() const { return ultraHD(width,height); }
    bool known() const { return codec!=Codec::Other && width>0 && height>0; }
};
enum class AppleUse { Automatic, Always, Dolby, Never };
struct Viewer {
    double width=0, height=0;                   // the screen, in its own dots
    bool hdr=false, dolby=false, av1=false;     // what it can show and decode
    bool passHDR=true;                          // HDR is left alone, not turned into something else
    bool chosen=false;                          // this video was given something only mpv has
    bool effects=false;                         // so was every ordinary video, by settings that are kept
    bool shaders=false;                         // it was given shaders that can be drawn over Apple's player
    bool own=false;                             // those are for this very title, HDR or not
    bool saving=false;                          // low power, or too warm
    bool charging=false; double speed=1;        // for what is drawn over Apple's player
    AppleUse use=AppleUse::Automatic;
    bool delayed=false;                         // the sound has to come earlier or later
    bool shaped=false;                          // or is changed, which leaves nothing overhead
};
inline bool appleDecodes(const Film &f,bool av1) {
    if (!f.known() || !f.subsampled || f.interlaced) return false;
    return (f.codec==Film::Codec::H264 && f.bits==8) || (f.codec==Film::Codec::HEVC && f.bits<=10) ||
        (f.codec==Film::Codec::AV1 && av1 && f.bits<=10);
}
// Which films belong in Apple's player. It shows HDR and Dolby Vision as the screen's maker meant, uses far less
// power, leaves the graphics chip free for heavy shaders, and plays what Atmos has overhead. mpv enlarges ordinary
// video more sharply by itself.
inline bool wantsApple(const Film &f,const Viewer &v) {
    if (v.use==AppleUse::Never || !appleDecodes(f,v.av1)) return false;
    const bool dolby=f.dolby==5 || f.dolby==8;
    if (dolby && v.dolby) return v.passHDR;
    // Profile 5 in anything that doesn't know it comes out purple and green. mpv knows it.
    if (f.dolby==5 || v.use==AppleUse::Dolby || v.chosen || (v.delayed && !f.matroska)) return false;
    if (f.light!=Film::Light::SDR) return v.hdr && v.passHDR && !v.own;
    if (v.use==AppleUse::Always) return true;
    if (v.effects) return false;
    if (v.saving || v.shaders || (f.raised && !v.shaped && !v.delayed)) return true;
    return v.width>0 && v.height>0 && std::min(v.width/f.width,v.height/f.height)<=1.25;
}
// What to tell the display about an HDR video. Some discs, such as those made from HLG
// masters, leave these at zero, and mpv then reports the 10,000 nit limit of the format.
// Apple fits the mastering peak to the display and ignores the content's own peak, so a film
// that never uses its mastering display's full range would be dimmed for nothing.
// How a film sits on the screen in Apple's player. The size is before turning; a stretched
// picture takes the shape it is given instead of its own.
struct Picture { double width, height; bool stretched; };
inline Picture picture(double screenWidth,double screenHeight,double filmWidth,double filmHeight,double shape,bool fill,int degrees) {
    if (degrees%180) std::swap(screenWidth,screenHeight);
    const double ratio=shape>0 ? shape : filmWidth>0 && filmHeight>0 ? filmWidth/filmHeight : 0;
    if (!(ratio>0) || !(screenWidth>0) || !(screenHeight>0)) return {screenWidth,screenHeight,false};
    const double width=fill ? std::max(screenWidth,screenHeight*ratio) : std::min(screenWidth,screenHeight*ratio);
    return {width,width/ratio,shape>0};
}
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
// When to offer the next episode. Credits that run to the end are the moment for it. A scene after them
// is part of the episode, so then only its last seconds are.
struct Part { double start=0, end=0; bool credits=true; };      // the credits, or a preview of the next episode
struct Closing { double offer=0; bool scene=false, credits=false; };
inline Closing closing(double duration,std::vector<Part> parts,double usual) {
    constexpr double joined=6, longest=600;
    Closing result{duration-std::min(usual,duration*.25),false,false};
    std::sort(parts.begin(),parts.end(),[](const Part &a,const Part &b) { return a.start<b.start; });
    for (size_t i=0;i<parts.size();i++) {
        const Part &first=parts[i];
        if (!first.credits || first.end<=first.start || first.start<duration*.5 || duration-first.start>longest) continue;
        double end=first.end;
        for (size_t k=i+1;k<parts.size();k++) if (parts[k].start<=end+joined) end=std::max(end,parts[k].end);
        if (duration-end<=joined+2) return {first.start,false,true};
        result={duration-std::min({usual,8.,duration*.25}),true,false};
    }
    return result;
}
// Whether to ask if anyone is still there. alone counts the episodes that began by themselves since the last touch.
inline bool asksFirst(int alone,int limit) { return limit>0 && alone+1>=limit; }
// Caller has checked autoplay, dismissal, sleep, loop and next-episode eligibility.
enum class EndAction { ShowCard, WaitForStream, Advance };
inline EndAction atEpisodeEnd(bool cardHidden, bool findingStream) {
    if (cardHidden) return EndAction::ShowCard;
    // The timer may already have stopped when no source was available.
    return findingStream ? EndAction::WaitForStream : EndAction::Advance;
}

// Sampled about once a second. Seeking must not replenish the retry budget.
struct Recovery {
    int attempts=0, stalled=0, progress=0;
    bool warned=false;
    double previous=-1;
    void beginRetry(double position) {
        ++attempts;
        previous=position;
        stalled=progress=0;
    }
    bool sample(double position, bool inactive, bool empty) {
        double delta=position-previous;
        bool interrupted=inactive || previous<0 || !std::isfinite(position);
        previous=inactive || !std::isfinite(position) ? -1 : position;
        stalled=!interrupted && empty && std::abs(delta)<.05 ? stalled+1 : 0;
        if (attempts) {
            progress=!interrupted && delta>=.05 && delta<=6 ? progress+1 : 0;
            if (progress>=30) { attempts=progress=0; warned=false; }
        }
        return stalled==8 && !warned;
    }
};

// Keep elapsed time continuous when the finger moves between speed bands.
inline double scrubRate(double y) { return y <= -100 ? .05 : y <= -42 ? .25 : 1.; }
inline double scrubPosition(double start,double dx,double width,double duration,double y) {
    return std::clamp(start+dx*duration*scrubRate(y)/std::max(1.,width),0.,duration);
}

inline int seekStep(long seconds) {
    return seconds==5 || seconds==15 || seconds==30 ? int(seconds) : 10;
}

inline bool pixelChanged(double before, double after, double scale) {
    return std::round(before*scale) != std::round(after*scale);
}

// What a screen that can vary its rate should run at, so that every frame stays up equally long.
inline double screenRate(double fps,double fastest,bool keepFastest) {
    if (keepFastest || !(fps>=10)) return fastest;
    double rate=fps;
    while (rate<47) rate+=fps;
    return std::min(rate,fastest);
}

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

inline double scale(double requested,double widthRatio,double heightRatio,double threshold) {
    double ratio=std::min(widthRatio,heightRatio);
    if (threshold<=0 || ratio<=threshold) return requested;
    return std::min(1.,std::max(requested,(threshold+.01)/ratio));
}

// Two independent subtitle tracks. Require multiple distinct, unambiguous matches.
struct Alignment {
    std::vector<double> primary,reference;
    void observe(double a,double b) {
        if (std::isfinite(a)&&a>=0&&(primary.empty()||a>primary.back()+.05)) primary.push_back(a);
        if (std::isfinite(b)&&b>=0&&(reference.empty()||b>reference.back()+.05)) reference.push_back(b);
    }
    double delay() const {
        if (std::min(primary.size(),reference.size())<6) return NAN;
        double best=0; int score=0,runner=0;
        std::vector<std::pair<double,int>> votes;
        for (double a:primary) for (double b:reference) {
            double offset=b-a;
            if (std::abs(offset)>8.) continue;
            std::vector<double> matches;
            size_t r=0;
            for (double t:primary) {
                while (r<reference.size() && reference[r]<t+offset-.16) ++r;
                if (r<reference.size() && std::abs(reference[r]-t-offset)<=.16)
                    matches.push_back(reference[r++]-t);
            }
            if (matches.empty()) continue;
            std::sort(matches.begin(),matches.end());
            double median=matches[matches.size()/2];
            votes.push_back({median,(int)matches.size()});
            if ((int)matches.size()>score) { score=(int)matches.size(); best=median; }
        }
        for (auto vote:votes) if (std::abs(vote.first-best)>.35) runner=std::max(runner,vote.second);
        return score>=5 && score>=runner+2 && score>=.65*std::min(primary.size(),reference.size()) ? best : NAN;
    }
};
}
