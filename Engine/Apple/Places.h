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
