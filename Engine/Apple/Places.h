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
struct Spot { double start; uint64_t from; };

inline const char *mark() { return "PPlaces1"; }

inline std::string write(const std::vector<Spot> &spots,uint64_t end) {
    std::string all(mark(),8);
    auto put=[&](const auto &value) { all.append((const char *)&value,sizeof value); };
    for (auto &spot : spots) { put(spot.start); put(spot.from); }
    put(end);
    return all;
}

/// The piece that a time is in.
inline bool find(const std::string &kept,double time,uint64_t &from,uint64_t &size) {
    const size_t each=16;
    if (kept.size()<8+each+8 || (kept.size()-16)%each || kept.compare(0,8,mark(),8)) return false;
    const size_t count=(kept.size()-16)/each;
    auto start=[&](size_t i) { double value; memcpy(&value,&kept[8+i*each],8); return value; };
    auto place=[&](size_t i) { uint64_t value; memcpy(&value,&kept[8+i*each+(i<count ? 8 : 0)],8); return value; };     // the last is the end
    size_t i=0;
    while (i+1<count && start(i+1)<=time) i++;
    from=place(i);
    const uint64_t to=place(i+1);
    if (to<=from) return false;
    size=to-from;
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
