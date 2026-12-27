#include "Mp4Lines.h"
#include <cassert>
#include <cstdio>
#include <random>
using mkv::Bytes;
using lines::Line;
static Bytes box(const char *type,const Bytes &body) { return mkv::Box().u32((uint32_t)body.size()+8).d+type+body; }
static std::vector<Line> read(const char *codec,const Bytes &sample,int64_t start=0,int64_t length=0) {
    std::vector<Line> out; lines::Reader r(codec);
    r.read((const uint8_t *)sample.data(),sample.size(),start,length,out);
    return out;
}
static bool is(const Line &l,int64_t start,int64_t length,const char *text) {
    if (l.start==start && l.length==length && l.text==text) return true;
    printf("Got %lld for %lld: %s\n",(long long)l.start,(long long)l.length,l.text.c_str());
    return false;
}
int main() {
    setvbuf(stdout,nullptr,_IOLBF,0);
    // WebVTT in boxes.
    const Bytes two=box("vttc",box("iden","1")+box("payl","Hello <v Ann>there</v> &amp; <i>you</i>\n<c.yellow.bg_black>Bye</c> <00:01.000>&lt;3"))
        +box("vttc",box("sttg","line:10% position:50%")+box("payl","Above"))+box("vtte","");
    auto all=read("S_MP4/wvtt",two,1000,2000);
    assert(all.size()==2 && is(all[0],1000,2000,"Hello there & <i>you</i>\n<font color=\"#ffff00\">Bye</font> <3") && is(all[1],1000,2000,"{\\an8}Above"));
    assert(lines::keyVTT("line:-1")==2 && lines::keyVTT("line:0")==8 && lines::keyVTT("line:50%")==5 && lines::keyVTT("position:10% align:start")==1 && lines::keyVTT("position:90% align:end line:5%")==9);
    assert(read("S_MP4/wvtt",box("vtte",""),0,1).empty() && read("S_MP4/wvtt",box("vttc",box("payl"," <i> </i> ")),0,1).empty());

    // TTML, with what Netflix, the BBC and iTunes write.
    const Bytes film=R"(<?xml version="1.0" encoding="utf-8"?><!-- a > b -->
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:tts="http://www.w3.org/ns/ttml#styling" ttp:frameRate="24" ttp:frameRateMultiplier="1000 1001" ttp:tickRate="10000000" tts:extent="1920px 1080px" ttp:cellResolution="40 20">
<head><styling><style xml:id="s0" tts:color="white" tts:fontFamily="x"/><style xml:id="s1" tts:fontStyle="italic" tts:color="#ffff00ff"/></styling>
<layout><region xml:id="below" tts:origin="10% 10%" tts:extent="80% 80%" tts:displayAlign="after"/><region xml:id="above"><style tts:origin="192px 54px"/><style tts:extent="1536px 200px" tts:displayAlign="before"/></region></layout></head>
<body style="s0"><div begin="1s">
<p region="below" begin="10000000t" end="00:00:03.500">One
   <span style="s1">two</span><br/>three &amp; four</p>
<p region="above" begin="00:00:04:12" dur="500ms"><span tts:fontWeight='bold'>Up</span></p><p begin="5s" end="6s"> <br/> </p>
<p xml:space="preserve" begin="120f" end="6s">a  b</p>
</div></body></tt>)";
    all=read("S_MP4/stpp",film);
    assert(all.size()==3 && is(all[0],2000,2500,"One <font color=\"#ffff00\"><i>two</i></font>\nthree & four") && is(all[1],5501,500,"{\\an8}<b>Up</b>") && is(all[2],6005,995,"a  b"));
    // Whole samples: the same document with times of its own, with the film's, and without any.
    auto say=[](const char *times) { return Bytes("<tt><body><div><p ")+times+">Hi</p></div></body></tt>"; };
    assert(is(read("S_MP4/stpp",say("begin='1s' end='2s'"),60000,4000).at(0),61000,1000,"Hi"));
    assert(is(read("S_MP4/stpp",say("begin='61s' end='62s'"),60000,4000).at(0),61000,1000,"Hi"));
    assert(is(read("S_MP4/stpp",say("begin='58s' end='70s'"),60000,4000).at(0),60000,4000,"Hi"));
    assert(is(read("S_MP4/stpp",say(""),60000,4000).at(0),60000,4000,"Hi"));
    assert(read("S_MP4/stpp",say("begin='70s' end='71s'"),60000,4000).empty());

    // Captions as American television has them.
    auto odd=[](int c) { return (char)(__builtin_popcount((unsigned)c)&1 ? c : c|128); };
    auto pairs=[&](std::vector<int> all) { Bytes b; for (int c : all) b+=odd(c); return b; };
    auto words=[&](const char *s) { Bytes b; for (const char *p=s;*p;p++) b+=odd(*p); if (b.size()&1) b+=odd(0); return b; };
    auto twice=[&](int a,int b) { return pairs({a,b,a,b}); };
    for (int form=0;form<2;form++) {
        std::vector<Line> out; lines::Reader r("S_MP4/c608");
        auto feed=[&](int64_t at,const Bytes &b,const char *field="cdat") {
            Bytes sample=box(field,b);
            if (form) { sample=""; for (size_t i=0;i+1<b.size();i+=2) { sample+=field[3]=='2' ? '\xFD' : '\xFC'; sample+=b[i]; sample+=b[i+1]; } }
            r.read((const uint8_t *)sample.data(),sample.size(),at,33,out);
        };
        // Written out of sight, then shown at once.
        feed(1000,twice(0x14,0x20)+twice(0x14,0x2E)+twice(0x14,0x52)+words("Hello ")+twice(0x11,0x2E)+words("you")+twice(0x14,0x72)+words("caf")+twice(0x11,0x3E)+words("e")+twice(0x12,0x21));
        assert(out.empty());
        feed(1500,pairs({0x15,0x20})+words("Hola"),"cdt2");             // another language
        feed(2000,twice(0x14,0x2F));
        feed(5000,twice(0x14,0x2C));
        assert(out.size()==1 && out[0].start==2000 && out[0].length==3000);
        assert(out[0].text=="Hello <i>you</i>\ncaf\u00F4\u00C9");
        // Two lines that roll up.
        feed(6000,twice(0x14,0x25)+twice(0x14,0x2D)+twice(0x14,0x70)+words("First line"));
        feed(8000,twice(0x14,0x2D)+words("Second"));
        feed(8100,words(" one"));
        feed(9000,twice(0x14,0x2D)+words("Third"));
        r.end(9500,out);
        assert(out.size()==4);
        // The next stretch goes on with what is there, but not for ever.
        lines::Reader next=r;
        std::vector<Line> more;
        next.begin(9500);
        r=next; next.end(12000,more);
        assert(more.size()==1 && is(more[0],9500,2500,"Second one\nThird"));
        more.clear(); r.end(60000,more);
        assert(more.size()==1 && is(more[0],9500,15500,"Second one\nThird"));
        more.clear(); next=r; next.begin(60000); next.end(70000,more);
        assert(more.empty());
        assert(is(out[1],6000,2000,"First line") && is(out[2],8000,1000,"First line\nSecond one") && is(out[3],9000,500,"Second one\nThird"));
    }

    // Nothing damaged may do harm.
    std::mt19937 any(5);
    const Bytes caption=box("cdat",twice(0x14,0x20)+twice(0x14,0x2E)+twice(0x10,0x40)+words("Hello there")+twice(0x14,0x2F)+twice(0x14,0x27)+twice(0x11,0x40)+twice(0x14,0x2D)+words("x"));
    for (int i=0;i<30000;i++) for (auto &one : {std::pair<const char *,Bytes>{"S_MP4/wvtt",two},{"S_MP4/stpp",i%10 ? say("begin='1s' end='2s'") : film},{"S_MP4/c608",caption}}) {
        Bytes bad=one.second;
        for (int k=any()%6;k>=0;k--) bad[any()%bad.size()]=(char)any();
        if (any()%3==0) bad.resize(any()%bad.size());
        for (auto &l : read(one.first,bad,60000,4000)) assert(l.length>0 && !l.text.empty());
    }
    puts("Subtitles of MP4s passed");
}
