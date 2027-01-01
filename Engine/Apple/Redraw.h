#pragma once
// Pictures that no Apple device has a decoder for, decoded with FFmpeg and stored again as HEVC, which all of them do. It
// takes more power than copying, and what comes out is close to the original but not the same. No platform code: the
// encoder is the one that FFmpeg has for the system, which is the video chip's own.
#include "Matroska.h"
#include <memory>

namespace film {
class Redraw {
public:
    // Whether there is a decoder.
    static bool possible(const mkv::Track &t);
    // Its times say when pictures are decoded, not when they are shown.
    static bool undated(const mkv::Track &t);
    // Here: for this device, with as many bits as it takes to lose nothing. Far: the same with fewer, because it goes through the air to a
    // television. Simple: as H.264 with eight bits, in ordinary light and up to 1920 x 1080, which every television knows.
    enum class Goal { Here, Far, Simple };
    // Gets ready to redraw a track. scale is nanoseconds a tick. nullptr if this device can't.
    static std::shared_ptr<const Redraw> plan(const mkv::Track &t,double scale,Goal goal=Goal::Here);
    // Whether its colours can be told without what only Dolby's own decoder knows.
    static bool simplifies(const mkv::Track &t);
    virtual ~Redraw()=default;

    mkv::Track track;                                // what comes out
    double megabits=0;                               // of it, a second
    // Redraws one piece of the film, which starts at a keyframe and can be played without the others. One thread at a time.
    class Run {
    public:
        virtual ~Run()=default;
        // A packet of the piece before this one, from its last keyframe on. It isn't drawn, but the first pictures here can
        // be stored as changes to it.
        virtual void recall(const uint8_t *data,size_t size,int64_t tick)=0;
        // Appends what is finished to out, and says where. false when it can't go on.
        // One that isn't drawn is only there for others to lean on.
        virtual bool feed(const uint8_t *data,size_t size,int64_t tick,mkv::Bytes &out,std::vector<mkv::Frame> &frames,bool drawn=true)=0;
        virtual bool finish(mkv::Bytes &out,std::vector<mkv::Frame> &frames)=0;
    };
    virtual std::unique_ptr<Run> run() const=0;

    // For the encoder, as FFmpeg writes them. Those that it doesn't know don't count.
    static std::string &options();
};
}
