#pragma once
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>

/// Where in its file each piece of a film starts, kept from the last time. Whoever goes on with a film then gets the picture
/// one answer of the server sooner: the piece is asked for along with the start and the index, not after them. It is only a hint.
/// What is fetched is still found by the index, and a wrong hint is a request for nothing.
namespace places {
struct Spot { double start; uint64_t from,to; };

inline const char *mark() { return "PPlaces1"; }

inline std::string write(const std::vector<Spot> &spots) {
    std::string all(mark(),8);
    auto put=[&](const auto &value) { all.append((const char *)&value,sizeof value); };
    for (auto &spot : spots) { put(spot.start); put(spot.from); put(spot.to); }
    return all;
}

/// The piece that a time is in.
inline bool find(const std::string &kept,double time,uint64_t &from,uint64_t &size) {
    const size_t each=24;
    if (kept.size()<8+each || (kept.size()-8)%each || kept.compare(0,8,mark(),8)) return false;
    const size_t count=(kept.size()-8)/each;
    auto spot=[&](size_t i) { Spot s; const char *at=&kept[8+i*each]; memcpy(&s.start,at,8); memcpy(&s.from,at+8,8); memcpy(&s.to,at+16,8); return s; };
    size_t i=0;
    while (i+1<count && spot(i+1).start<=time) i++;
    const Spot found=spot(i);
    if (found.to<=found.from) return false;
    from=found.from; size=found.to-found.from;
    return true;
}

/// What the start of a film's file and its index said the last time, which is what opening it waits for. It counts only for a file that
/// is exactly as long.
struct Start {
    struct Part { uint32_t id; uint64_t at; std::string data; };
    uint64_t length=0;
    bool listened=false, raised=false;       // whether somebody looked for sound overhead, and found it
    std::string head;                        // up to the first pictures
    std::vector<Part> parts;                 // what lies elsewhere, such as the index
};
inline const char *startMark() { return "PPstart1"; }
constexpr size_t kLargestStart=4u<<20;

/// Nothing for one that is too large to keep.
inline std::string write(const Start &start) {
    size_t size=start.head.size();
    for (auto &part : start.parts) size+=part.data.size();
    if (!start.length || start.head.empty() || size>kLargestStart) return {};
    std::string all(startMark(),8);
    auto put=[&](uint64_t value) { all.append((const char *)&value,8); };
    put(start.length); put((start.listened ? 1 : 0)|(start.raised ? 2 : 0));
    put(start.head.size()); all+=start.head;
    put(start.parts.size());
    for (auto &part : start.parts) { put(part.id); put(part.at); put(part.data.size()); all+=part.data; }
    return all;
}
inline bool read(const std::string &kept,Start &start) {
    size_t at=8;
    bool good=kept.size()>8 && !kept.compare(0,8,startMark(),8);
    auto number=[&] {
        uint64_t value=0;
        if (!good || kept.size()-at<8) { good=false; return value; }
        memcpy(&value,&kept[at],8); at+=8;
        return value;
    };
    auto text=[&] {
        const uint64_t size=number();
        if (!good || size>kept.size()-at) { good=false; return std::string(); }
        at+=(size_t)size;
        return kept.substr(at-(size_t)size,(size_t)size);
    };
    start={};
    start.length=number();
    const uint64_t flags=number();
    start.listened=flags&1; start.raised=flags&2;
    start.head=text();
    const uint64_t count=number();
    for (uint64_t i=0;i<count && good;i++) {
        Start::Part part;
        part.id=(uint32_t)number(); part.at=number(); part.data=text();
        if (good) start.parts.push_back(std::move(part));
    }
    good=good && start.length && !start.head.empty() && at==kept.size();
    if (!good) start={};
    return good;
}

/// What a film is kept under. The link of an add-on changes from day to day, but often ends with the name of the file.
inline std::string name(const std::string &link) {
    std::string path=link.substr(0,link.find_first_of("?#"));
    const size_t last=path.rfind('/');
    if (last==std::string::npos) return link;
    const bool torrent=link.compare(0,17,"http://127.0.0.1:")==0;     // our own, at another address each time
    if (torrent) {
        const size_t before=path.rfind('/',last-1);
        return before==std::string::npos ? link : path.substr(before+1);
    }
    const std::string file=path.substr(last+1);
    return file.size()>=16 && file.find('.')!=std::string::npos ? file : link;
}
}
