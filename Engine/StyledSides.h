#pragma once
#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <string>
#include <string_view>
#include <strings.h>
#include <vector>

/// Moves what people say to the side in ASS and SSA. mpv has no option for that, but takes other margins for each style.
namespace styled {
inline std::string_view trimmed(std::string_view text) {
    const auto from=text.find_first_not_of(" \t\r\xEF\xBB\xBF");
    return from==text.npos ? std::string_view() : text.substr(from,text.find_last_not_of(" \t\r")-from+1);
}
inline bool same(std::string_view a,std::string_view b) { return a.size()==b.size() && !strncasecmp(a.data(),b.data(),a.size()); }
/// The parts between commas. The last one of `most` has all the rest.
inline std::vector<std::string_view> parts(std::string_view line,size_t most=99) {
    std::vector<std::string_view> all;
    for (size_t comma;all.size()+1<most && (comma=line.find(','))!=line.npos;line.remove_prefix(comma+1)) all.push_back(trimmed(line.substr(0,comma)));
    all.push_back(trimmed(line));
    return all;
}

/// What mpv's sub-ass-style-overrides gets, one for each style that stands in the middle at the bottom.
/// - Parameters:
///   - header: what the file says before its first line.
///   - side: how far to the right, as a part of the picture's width.
inline std::vector<std::string> sides(std::string_view header,double side) {
    struct Style { std::string name; int left,right; };
    std::vector<Style> found;
    std::vector<std::string_view> format;
    bool inStyles=false;
    int across=0,down=0;
    while (!header.empty()) {
        const auto end=std::min(header.find('\n'),header.size());
        const auto line=trimmed(header.substr(0,end));
        header.remove_prefix(std::min(end+1,header.size()));
        if (line.empty()) continue;
        if (line[0]=='[') { inStyles=same(line,"[V4+ Styles]") || same(line,"[V4 Styles]") || same(line,"[V4 Styles+]"); continue; }
        const auto colon=line.find(':');
        if (colon==line.npos) continue;
        const auto key=trimmed(line.substr(0,colon)), value=trimmed(line.substr(colon+1));
        const auto number=[](std::string_view text) { return atoi(std::string(text).c_str()); };
        if (same(key,"PlayResX")) across=number(value);
        else if (same(key,"PlayResY")) down=number(value);
        else if (inStyles && same(key,"Format")) format=parts(value);
        else if (inStyles && same(key,"Style")) {
            const auto values=parts(value,std::max<size_t>(1,format.size()));
            Style style{};
            bool isMiddle=false;
            for (size_t i=0;i<std::min(values.size(),format.size());i++) {
                if (same(format[i],"Name")) style.name=values[i].substr(!values[i].empty() && values[i][0]=='*');
                else if (same(format[i],"MarginL")) style.left=number(values[i]);
                else if (same(format[i],"MarginR")) style.right=number(values[i]);
                else if (same(format[i],"Alignment")) isMiddle=number(values[i])==2;
            }
            if (isMiddle && !style.name.empty()) found.push_back(style);
        }
    }
    // As libass does it for files that leave these out.
    if (across<=0) across=down<=0 ? 384 : down==1024 ? 1280 : std::max(1,down*4/3);
    const int more=(int)lrint(2*std::fabs(side)*across);
    std::vector<std::string> all;
    if (more) for (const auto &style : found)
        all.push_back(style.name+(side>0 ? ".MarginL=" : ".MarginR=")+std::to_string((side>0 ? style.left : style.right)+more));
    return all;
}
}
