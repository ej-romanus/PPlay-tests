#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <string_view>
#include <strings.h>
#include <memory>
#include <vector>
#include "Apple/SpokenStyles.h"

/// Moves what people say to the side in ASS and SSA, and gives it the viewer's look. mpv has no options for that, but takes other
/// values for each style.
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

struct Style { std::string name,font; double size; int left,right,alignment; };
struct Script { int across=0,down=0; std::vector<Style> styles; };

/// - Parameter header: what the file says before its first line.
inline Script read(std::string_view header) {
    Script script;
    std::vector<std::string_view> format;
    bool inStyles=false;
    while (!header.empty()) {
        const auto end=std::min(header.find('\n'),header.size());
        const auto line=trimmed(header.substr(0,end));
        header.remove_prefix(std::min(end+1,header.size()));
        if (line.empty()) continue;
        if (line[0]=='[') { inStyles=same(line,"[V4+ Styles]") || same(line,"[V4 Styles]") || same(line,"[V4 Styles+]"); continue; }
        const auto colon=line.find(':');
        if (colon==line.npos) continue;
        const auto key=trimmed(line.substr(0,colon)), value=trimmed(line.substr(colon+1));
        const auto number=[](std::string_view text) { return std::clamp(atoi(std::string(text).c_str()),-100000,100000); };
        if (same(key,"PlayResX")) script.across=number(value);
        else if (same(key,"PlayResY")) script.down=number(value);
        else if (inStyles && same(key,"Format")) format=parts(value);
        else if (inStyles && same(key,"Style")) {
            const auto values=parts(value,std::max<size_t>(1,format.size()));
            Style style{};
            for (size_t i=0;i<std::min(values.size(),format.size());i++) {
                if (same(format[i],"Name")) style.name=values[i].substr(!values[i].empty() && values[i][0]=='*');
                else if (same(format[i],"Fontname")) style.font=values[i];
                else if (same(format[i],"Fontsize")) style.size=atof(std::string(values[i]).c_str());
                else if (same(format[i],"MarginL")) style.left=number(values[i]);
                else if (same(format[i],"MarginR")) style.right=number(values[i]);
                else if (same(format[i],"Alignment")) style.alignment=number(values[i]);
            }
            if (!style.name.empty()) script.styles.push_back(style);
        }
    }
    // As libass does it for files that leave these out.
    const int across=script.across, down=script.down;
    if (across<=0) script.across=down<=0 ? 384 : down==1024 ? 1280 : std::max(1,down*4/3);
    if (down<=0) script.down=across<=0 ? 288 : across==1280 ? 1024 : std::max(1,across*3/4);
    return script;
}

/// What mpv's sub-ass-style-overrides gets, one for each style that stands in the middle at the bottom.
/// - Parameter side: how far to the right, as a part of the picture's width.
inline std::vector<std::string> sides(const Script &script,double side) {
    const int more=(int)lrint(2*std::fabs(side)*script.across);
    std::vector<std::string> all;
    if (more) for (const auto &style : script.styles) if (style.alignment==2)
        all.push_back(style.name+(side>0 ? ".MarginL=" : ".MarginR=")+std::to_string((side>0 ? style.left : style.right)+more));
    return all;
}

/// The viewer's letters. Sizes are for a picture of 720 lines, and colours are 0xRRGGBBAA.
struct Letters {
    std::string font;
    double size=0,spacing=0,edge=0,shadow=0,blur=0,margin=0;
    uint32_t colour=0,edgeColour=0,backColour=0;
    int borderStyle=1;
    bool bold=false,italic=false;
};

/// The same for the look of what people say. Slanted styles stay slanted, because that means something. mpv can't tell lines
/// of one style apart, so a sign with a style for speech changes too, unless it says itself how it looks.
inline std::vector<std::string> spoken(const Script &script,const Letters &letters) {
    std::vector<spoken_style> known;
    for (const auto &style : script.styles) known.push_back({style.name.c_str(),style.font.c_str(),style.size,style.alignment>=1 && style.alignment<=3});
    const std::unique_ptr<bool[]> is(new bool[known.size()]());
    spoken_find(known.data(),(int)known.size(),is.get());
    const double scale=script.down/720.;
    const auto number=[](double value) { char text[32]; snprintf(text,sizeof text,"%.3f",value); return std::string(text); };
    // Turned around, and with how much shows through instead of how much covers.
    const auto colour=[](uint32_t c) {
        char text[16];
        snprintf(text,sizeof text,"&H%02X%02X%02X%02X",0xFF-(c&0xFF),c>>8&0xFF,c>>16&0xFF,c>>24);
        return std::string(text);
    };
    std::vector<std::string> all;
    for (size_t i=0;i<known.size();i++) if (is[i]) {
        const auto set=[&](const char *what,const std::string &value) { all.push_back(script.styles[i].name+"."+what+"="+value); };
        set("FontName",letters.font);
        set("FontSize",number(letters.size*scale));
        set("ScaleX","1");
        set("ScaleY","1");
        set("PrimaryColour",colour(letters.colour));
        set("SecondaryColour",colour(letters.colour));
        set("OutlineColour",colour(letters.edgeColour));
        set("BackColour",colour(letters.backColour));
        set("BorderStyle",std::to_string(letters.borderStyle));
        set("Outline",number(letters.edge*scale));
        set("Shadow",number(letters.shadow*scale));
        set("Spacing",number(letters.spacing*scale));
        set("Blur",number(letters.blur));
        set("Bold",letters.bold ? "1" : "0");
        if (known[i].low) set("MarginV",std::to_string(lrint(letters.margin*scale)));
        if (letters.italic) set("Italic","1");
    }
    return all;
}
}
