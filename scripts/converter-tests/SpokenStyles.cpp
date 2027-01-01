#undef NDEBUG
#include "StyledSides.h"
#include <cassert>
#include <cstdio>
#include <set>

using Names=std::set<std::string>;

/// Which of these styles are for speech.
static Names speech(const std::vector<styled::Style> &styles) {
    std::vector<spoken_style> all;
    for (const auto &one : styles) all.push_back({one.name.c_str(),one.font.c_str(),one.size,one.alignment>=1 && one.alignment<=3});
    bool is[32]={};
    spoken_find(all.data(),(int)all.size(),is);
    Names names;
    for (size_t i=0;i<all.size();i++) if (is[i]) names.insert(styles[i].name);
    return names;
}
static styled::Style style(const char *name,const char *font="Trebuchet MS",double size=70,int alignment=2) { return {name,font,size,20,20,alignment}; }

int main() {
    // As groups name them.
    assert((speech({style("Default"),style("Default - Top","Trebuchet MS",70,8),style("Italics"),style("Flashback"),style("Main_Overlap"),style("DefaultAlt")})
        ==Names{"Default","Default - Top","Italics","Flashback","Main_Overlap","DefaultAlt"}));
    assert(speech({style("OP"),style("ED2"),style("OPRomaji"),style("OP-English"),style("Opening Default"),style("ed_kanji"),style("Karaoke"),style("Insert Song"),
        style("Signs"),style("Sign - Default"),style("Title"),style("EpisodeTitle"),style("Next Time"),style("Caption"),style("Main Title"),style("TS")}).empty());
    // "Edward" isn't an ending and "Opal" no opening. With the font of the others, they speak.
    assert((speech({style("Main"),style("Edward"),style("Opal"),style("Tomb","Papyrus"),style("Large","Trebuchet MS",120),style("Corner","Trebuchet MS",70,7)})
        ==Names{"Main","Edward","Opal"}));
    // No name says so, and one of them may still be the only one left.
    assert((speech({style("Kaleido"),style("OP1"),style("Signs")})==Names{"Kaleido"}));
    assert((speech({style("Alphonse"),style("Winry"),style("ED")})==Names{"Alphonse","Winry"}));
    assert(speech({style("Kaleido"),style("Papers","Papyrus")}).empty());
    // What the program for making them leaves behind.
    assert((speech({style("Default","Arial",20),style("Kaleido"),style("Songs")})==Names{"Default","Kaleido"}));
    assert(speech({}).empty() && speech({style("")})==Names{""});

    // Lines with a style for speech that are something else.
    assert(!spoken_not("Hello","") && !spoken_not("{\\i1}No{\\i0}, {\\an8\\fad(100,100)}wait",nullptr) && !spoken_not("a\\Npos {\\blur1}b",""));
    assert(spoken_not("{\\pos(10,20)}Sign","") && spoken_not("{\\an5\\move(1,2,3,4)}Sign","") && spoken_not("{\\k20}ka{\\k15}ra","") && spoken_not("{\\kf20}ka",""));
    assert(spoken_not("{\\p1}m 0 0 l 1 1","") && !spoken_not("{\\p0}a","") && spoken_not("{\\frz12}Sign","") && spoken_not("a","Banner;20"));
    assert(spoken_not("{\\fnPapyrus}Sign","") && !spoken_not("Hello {\\fnSymbols}x{\\r}","") && spoken_not("Hello {\\pos",""));

    // mpv gets a look for the styles that speak, and nothing for the others.
    const std::string film="[Script Info]\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, Italic, Alignment, MarginL, MarginR, MarginV\n"
        "Style: Default,Arial,60,0,2,20,20,40\nStyle: Main.Top,Arial,60,-1,8,20,20,40\nStyle: OP,Arial,60,0,2,20,20,40\n";
    styled::Letters letters;
    letters.font="Some Sans"; letters.size=48; letters.edge=2; letters.margin=40; letters.colour=0xFFE45CFF; letters.edgeColour=0x000000CC; letters.bold=true;
    const auto all=styled::spoken(styled::read(film),letters);
    const auto has=[&](const char *one) { return std::find(all.begin(),all.end(),one)!=all.end(); };
    assert(has("Default.FontName=Some Sans") && has("Default.FontSize=72.000") && has("Default.PrimaryColour=&H005CE4FF") && has("Default.OutlineColour=&H33000000"));
    assert(has("Default.Outline=3.000") && has("Default.Bold=1") && has("Default.MarginV=60") && has("Main.Top.FontName=Some Sans"));
    for (const auto &one : all) assert(one.rfind("OP",0)!=0 && one.find("Italic")==one.npos && one.rfind("Main.Top.MarginV",0)!=0);
    assert(styled::spoken(styled::read(""),letters).empty());
    puts("Speech is told from songs and signs");
}
