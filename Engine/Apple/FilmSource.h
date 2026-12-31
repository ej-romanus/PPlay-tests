#pragma once
// Reads films that aren't an ordinary MKV with the FFmpeg that comes with mpv, and hands them on as if they were one:
// tracks as an MKV describes them, and each piece of the film as Matroska clusters. No platform code.
#include "FilmBytes.h"
#include "Matroska.h"

namespace film {
struct Stretch { double start,length; };             // seconds
// A film that isn't one file: DASH, which is a list of parts, RTMP and RTSP, which FFmpeg connects to by itself, and live streams.
struct Address {
    std::string url;
    // Opens what is there from one byte to before another, or all of it when both are 0. nullptr when it can't be had.
    // Without this FFmpeg connects by itself.
    std::function<std::unique_ptr<Input>(const std::string &url,int64_t from,int64_t to)> open;
    bool list=false;                                 // DASH
    std::string authorities;                         // a file with the certificates that FFmpeg goes by
    bool trusts=false;                               // the viewer takes it from a server that can't prove who it is
};
class Source {
public:
    // Ticks that MPEG streams use, so that nothing gets rounded.
    static constexpr double kScale=1e9/90000;        // nanoseconds
    // Reads what the film is made of. nullptr when this isn't a film, and then problem says why.
    static std::unique_ptr<Source> open(std::unique_ptr<Bytes> bytes,const Wanted &wanted,std::string &problem);
    static std::unique_ptr<Source> open(const Address &address,const Wanted &wanted,std::string &problem);
    virtual ~Source()=default;

    std::string container;                           // as FFmpeg calls it
    double duration=0;                               // seconds
    std::vector<mkv::Track> tracks;                  // in the file's order, with the pictures' own first
    std::vector<mkv::Chapter> chapters;
    // Some store a whole film's subtitles as one packet, which only the first piece would have. They come here instead.
    struct Whole { size_t track; int64_t start,length; mkv::Bytes data; };       // place in tracks, ticks
    std::vector<Whole> whole;
    // The pictures can be handed on as they are stored. Otherwise they can only be decoded.
    bool copies=false;
    // Finds where the pieces start, and what else the first packets say about the tracks. Returns a problem, or nothing. Call it once, before reading any.
    // near is where it will be played from, in seconds.
    virtual std::string index(double near,const Wanted &wanted)=0;
    std::vector<Stretch> pieces;
    // They start at keyframes that the file lists.
    bool exact=false;
    // They start and end anywhere, and come with the pictures from the last keyframe before on, and with those after the end that
    // others lean on. Without either, as in a live stream, a piece starts at the first keyframe after its start.
    bool cut=false;
    // Appends a piece to out, and calls arrived whenever there is more. false when it can't be had or nobody wants it any more.
    // Any thread may call this, and takes its turn. After a peek, reading the same piece starts over without fetching that again.
    virtual bool read(size_t piece,mkv::Bytes &out,const std::function<void()> &arrived,const Wanted &wanted,bool peeks=false)=0;
    // A live stream has no end that anybody knows, so its pieces go on for a day. Only some of them are there: what came in
    // during the last minutes.
    bool live=false;
    struct There { size_t from,to; bool ended,lost; };       // which pieces. It can be over, or broken off
    virtual There there() { return {0,pieces.size(),true,false}; }
    // Takes no more of a live stream. From any thread.
    virtual void stop() {}
};
}
