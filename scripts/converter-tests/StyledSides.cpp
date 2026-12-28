#undef NDEBUG
#include "StyledSides.h"
#include <cassert>
#include <cstdio>
using Lines=std::vector<std::string>;

int main() {
    const std::string format="Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, "
        "StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\r\n";
    const auto style=[](const char *name,int alignment,const char *margins) {
        return "Style: "+std::string(name)+",Arial,60,&H00FFFFFF,&H0,&H0,&H0,0,0,0,0,100,100,0,0,1,2,0,"+std::to_string(alignment)+","+margins+",40,1\r\n";
    };
    const std::string film="\xEF\xBB\xBF[Script Info]\r\nTitle: a\r\nPlayResX: 1920\r\nPlayResY: 1080\r\n\r\n[V4+ Styles]\r\n"+format
        +style("Default",2,"20,30")+style("Sign",8,"0,0")+style("*Mr. Top, left",7,"5,5")+style("Main.Italics",2,"100,100")+"\r\n[Events]\r\nFormat: Layer, Start\r\n";
    // Twice as much room on one side moves the middle by half of it. Signs and corners stay.
    assert((styled::sides(styled::read(film),.25)==Lines{"Default.MarginL=980","Main.Italics.MarginL=1060"}));
    assert((styled::sides(styled::read(film),-.1)==Lines{"Default.MarginR=414","Main.Italics.MarginR=484"}));
    assert(styled::sides(styled::read(film),0).empty() && styled::sides(styled::read(""),.2).empty() && styled::sides(styled::read("[V4+ Styles]\nStyle: a"),.2).empty());
    // Files that don't say how large they are.
    const std::string bare="[V4+ Styles]\n"+format+style("*Default",2,"10,10");
    assert((styled::sides(styled::read(bare),.25)==Lines{"Default.MarginL=202"}));
    assert((styled::sides(styled::read("[Script Info]\nPlayResY: 720\n"+bare),.25)==Lines{"Default.MarginL=490"}));
    puts("Styled lines go to the side");
}
