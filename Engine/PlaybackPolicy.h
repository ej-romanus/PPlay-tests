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

// What one picture took of the neural engine, for the mean of the last few. One that was held up says nothing about the next ones, and with only two or three
// before it that mean would be half a second: pictures would be asked for that much too early, and most of them left out. An engine that really got slower
// is there after a few.
inline double counted(double took,double usual) { return std::min(took,usual>0 ? 3*usual : 100.); }

// The neural engine belongs to the whole device. Where the system has something of its own for it, nothing comes back for half a second or longer (.74 s and
// twice, while macOS made words for Genmoji, 1 January), and what is made ahead lasts for .2 s. The film then goes on without the network, a little softer,
// instead of standing still.
struct Held {
    double back=NAN, over=-INFINITY, rest=0; bool on=false;
    // Whether the film goes on without it now. The picture that comes back next has been out for `waited`, one is usually back after `usual`, both in
    // seconds, and so many are `ready` before their time. An engine that is always slow isn't held: that is for a lighter set to mend (Adaptive).
    bool goesOn(double time,double waited,double usual,int ready) {
        if (!on) {
            if (waited<=std::max(.1,2.5*usual) || ready>1) return false;
            // Soon again: then the engine gets its time for more than that, because a picture that turns soft and sharp all the time is worse than a soft one.
            rest=time-over<3 ? std::min(std::max(.5,rest*2),4.) : 0;
            on=true; back=NAN;
        } else if (waited>0) back=NAN;
        else {
            if (std::isnan(back)) back=time;
            if (time-back>=rest) { on=false; over=time; }
        }
        return on;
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
    // More than this for three looks in a row is too much.
    static constexpr double Most=.93;
    // How much of a picture's time is used, by the graphics chip and by the neural engine, which works on later pictures meanwhile. As long as some are there
    // before their time and none came too late, a few slow seconds of the engine are no reason for a lighter set. They aren't time to spare either.
    static double used(double chip,double engine,int waiting,int late) {
        return std::max(chip,waiting>=2 && late<=0 ? std::min(engine,Most) : engine);
    }
    // Evaluate once a second outside buffering and seeks.
    int choose(int level,int ceiling,double usage,int drops,bool hot) {
        if (cooldown>0 && !hot) { --cooldown; return level; }
        pressure=(usage>Most || drops>=2 || hot) ? pressure+1 : 0;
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

// How long a picture may take, in milliseconds. With one in between, each has half of the time. Played slower there is more, but shaders that only fit then
// would be too much again a moment later. It counts only where PPlay's network for anime makes pictures in between larger as well (`both`), which is
// allowed for as long as there is time for it.
inline double timeFor(double fps,double rate,bool between,bool both) {
    return (between ? 500 : 1000)/((fps>0 ? fps : 24)*(both && rate>0 ? std::max(rate,.1) : std::max(rate,1.)));
}

// Pictures in between by themselves. One is made once the film's next picture is there, and both are shown after that, the one in between first.
struct Smoother {
    // How long before its moment the film's next picture is taken, in seconds. The one in between takes `made`, half of `length` lies between the two, and the
    // clock comes every `call`. The film's picture is up to one call late for its turn, and the other one waits for up to one more after it is made.
    static double lead(double made,double length,double call) { return made+2*call+length/2; }
    // So many may wait for their moment while the next is made. With less than three, one that took a little longer than a call kept the film's next
    // picture away for a whole call more: 50 ms for each at 24 a second, and four of them left out every second (M1 Pro, 1 January).
    static constexpr int Room=3;
    // Whether there is time for them, by what one usually takes: no longer than the calls of the clock between two of the film's pictures, and a quarter less
    // for those that take longer. And the clock has to come for each of the two, or there are more pictures than it can show.
    static bool fits(double made,double length,double call) { return length/2>call*.98 && made<.75*std::floor(length/call+.05)*call; }
    // Which of the film's pictures to ask for: the one after the last, also where the one after that is due as well. Each is taken earlier than before once
    // these begin and when the film goes on after a pause, and by the time alone one or two would be passed over for that. `screen` is where the film is on
    // the screen. From one picture behind that on it is where the film is, or it would stay late. `has` says whether the film has a new picture for a time.
    static bool away(double taken,double length,double screen) { return !(taken+2*length>screen); }
    template <class Has> static double turn(double now,double taken,double length,double screen,Has has) {
        if (!away(taken,length,screen)) for (double at=taken+length*1.5;at<now;at+=length) if (has(at)) return at;
        return now;
    }
    // Whether that one, which was due at `place`, comes alone, because one in between would be late. It is how the film catches up: with one for each it
    // can't where the clock only just comes often enough for both.
    static bool alone(double now,double place,double call) { return now-place>call*1.25; }
    int slow=0;
    double missed=0, lost=0, rate=0;
    // Another speed, and going on after a pause, says nothing about what was before.
    void plays(double now) { if (now!=rate) { *this={}; rate=now; } }
    // Whether they go, asked after each of them. Eight in a row, because the first one always takes longer, and after a pause the clock still is slow once.
    bool goes(double made,double length,double call) { slow=fits(made,length,call) ? 0 : slow+1; return slow>=8; }
    // The same, asked once a second while the film plays, by what was `missed` since: pictures of the film that it was away from, and half for each that came
    // alone. No sooner than after three seconds, because a jump or something else that is busy for a moment costs a few as well. Gaps that the film has
    // itself don't count.
    bool goes() { lost=std::max(0.,lost+std::min(missed,3.)-.5); missed=0; return lost>=7; }
};

// Pictures in between the film's own, beside PPlay's network for anime. The neural engine makes one after another: for each picture of the film the one in
// between, and then both of them larger. The film's next picture is only taken once all of that is there, and is left out where that is too late. So those
// in between are the first to go, and they stay away: seeing them come and go is worse than not having them.
struct Between {
    int much=0, well=0;     // for how many looks in a row, and in all
    // How much of that time they may take. Timed on an M1 Pro (1 January), at 24 pictures a second: none of the film's own was left out below .8, one of ten
    // from .85 on, and one of four above 1. What has to stay free are the milliseconds by which the engine is late now and then, and those don't grow with
    // the time that a picture has.
    static double most(double length) { return length>0 ? std::clamp(1-8/length,.5,.85) : .5; }
    // What one takes next to the network, while nobody knows. By itself the network takes up to half as long again as with more to do, because the engine
    // saves power then. So only what is far too much isn't even tried.
    static constexpr double Guess=.5, Never=1.4;
    // How much of the time from one picture of the film to the next that is, in milliseconds all three. What counts is when a picture is back, with all of
    // the waiting, and 0 is for one in between that was never made.
    static double used(double network,double between,double length) { return length>0 ? (2*network+(between>0 ? between : Guess*network))/length : 0; }
    static bool hopeless(double network,double length) { return used(network,0,length)>Never; }
    // Whether they go. Asked once a second while the film plays at its own speed or slower, with how many of its pictures were left out since. Slower play
    // leaves more time, so going well then says nothing about normal speed.
    bool goes(double usage,double most,int left,bool hot,bool slower=false) {
        if (usage<=most && !hot) { much=0; well+=!slower; return false; }
        // One look is enough where it is plain. A film that has just begun takes a little longer at first, which costs nothing while hardly anything is left
        // out. And what went well for a while may only be held up by something else that needs the engine.
        return ++much>=(hot ? 2 : well>=5 ? 4 : usage>1 || left>1 ? 1 : usage>.9 ? 2 : 4);
    }
};
}
