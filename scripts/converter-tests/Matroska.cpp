#include "Matroska.h"
#include <chrono>
#include <cstdlib>
#include <random>
using namespace mkv;
#define CHECK(x) do { if (!(x)) { fprintf(stderr,"%s:%d %s\n",__FILE__,__LINE__,#x); exit(1); } } while (0)

static Bytes id(uint32_t v) { Bytes s; for (int i=3;i>=0;i--) if (v>>(8*i)) s+=(char)(v>>(8*i)); return s; }
static Bytes el(uint32_t i,const Bytes &body) { return id(i)+(char)0x08+Box().u32((uint32_t)(body.size()>>8)).d.substr(1)+(char)body.size()+body; }
static Bytes open(uint32_t i,const Bytes &body) { return id(i)+(char)0xFF+body; }   // unknown size
static Bytes num(uint32_t v) { return Box().u32(v).d; }
static Bytes block(int track,int tick,int flags,const Bytes &body) { return Box().u8(0x80|track).u16((unsigned)tick).u8((unsigned)flags).d+body; }

int main() {
    for (double rate : {24000./1001,25.,30000./1001,50.,60000./1001}) for (int count : {3,5,8,12,48}) {
        std::vector<int64_t> ticks;                       // rounded to milliseconds, B-frames reordered
        for (int i=0;i<count;i++) ticks.push_back(llround((i^1)*1000/rate));
        double found=1e9/mkv::frameDuration(ticks,1e6);
        CHECK(std::abs(found-rate)<rate*(count<12 ? .05 : count<48 ? .005 : .0005));
    }
    CHECK(std::abs(1e9/mkv::frameDuration({},1e6)-23.976)<.001 && std::abs(1e9/mkv::frameDuration({7,7},1e6)-23.976)<.001);
    CHECK(std::abs(1e9/mkv::frameDuration({0,100,200,300},1e6)-10)<.01);

    // A language can be there twice, and the newer of the two says more.
    { const Bytes b=el(0x22B59C,"por")+el(0x22B59D,"pt-BR"); const Track t=parseTrack((const uint8_t *)b.data(),b.size()); CHECK(t.language=="por" && t.tag=="pt-BR"); }

    // Sizes use four of eight length bytes above, so check the plain forms too.
    { Bytes s("\x81\x40\x02\xFF",4); Cursor c(s); bool unknown=false; CHECK(c.vint(false)==1); CHECK(c.vint(false)==2); c.vint(false,&unknown); CHECK(unknown); }

    Bytes big(300,'b');
    Bytes xiph=block(2,10,0x02,Bytes("\x02\xFF\x2D\x01",4)+big+"c"+"tail");
    Bytes ebml=block(2,20,0x06,Bytes("\x02\x83\xBE",3)+"aaa"+"bb"+"tail");       // 3, then 3-1
    Bytes fixed=block(2,30,0x04,Bytes("\x01",1)+"xxyy");
    Bytes group=el(0xA0,el(0xA1,block(1,42,0,"inter"))+el(0xFB,num(1))+el(0x9B,num(7)));
    Bytes cluster=el(0xE7,num(1000))+el(0xA3,block(1,0,0x80,"key"))+el(0xA3,xiph)+el(0xA3,ebml)+el(0xA3,fixed)+group;
    auto read=[&](const Bytes &file,Parse expected) {
        std::vector<Block> out; std::vector<Bytes> data; uint64_t need;
        Parse r=walk((const uint8_t *)file.data(),file.size(),need,[&](const Block &b) {
            out.push_back(b); for (auto &f : b.frames) data.push_back(file.substr(f.first,f.second)); return true;
        });
        CHECK(r==expected);
        return std::make_pair(out,data);
    };
    for (bool sizeless : {false,true}) {
        Bytes one=sizeless ? open(0x1F43B675,cluster) : el(0x1F43B675,cluster);
        auto [blocks,data]=read(one+one,sizeless ? Parse::NeedMore : Parse::Done);     // no size, no known end
        CHECK(blocks.size()==10); CHECK(data.size()==20);
        CHECK(blocks[0].key && blocks[0].tick==1000 && data[0]=="key");
        CHECK(data[1]==big && data[2]=="c" && data[3]=="tail");
        CHECK(data[4]=="aaa" && data[5]=="bb" && data[6]=="tail");
        CHECK(data[7]=="xx" && data[8]=="yy");
        CHECK(!blocks[4].key && blocks[4].tick==1042 && blocks[4].duration==7 && data[9]=="inter");
    }
    { // A short read asks for exactly the missing part of the cluster.
        Bytes one=el(0x1F43B675,cluster); uint64_t need=0;
        CHECK(walk((const uint8_t *)one.data(),one.size()-3,need,[](const Block &){ return true; })==Parse::NeedMore);
        CHECK(need==one.size());
    }

    { // Chapters: the edition that players start with, without hidden ones, in order, with the English name.
        auto name=[](const char *text,const char *language) { return el(0x80,el(0x85,text)+el(0x437C,language)); };
        auto atom=[](uint32_t start,const Bytes &rest) { return el(0xB6,el(0x91,num(start))+rest); };
        Bytes other=el(0x45B9,atom(1,name("Other","eng")));
        Bytes usual=el(0x45B9,el(0x45DB,num(1))+atom(900,name("Ende","ger")+name("End","eng"))+atom(0,name("Vorspann","ger"))+atom(500,"")
            +atom(600,el(0x98,num(1))+name("Hidden","eng"))+atom(700,el(0x4598,num(0)))+atom(100,name("Part","eng")+atom(110,name("Inner","eng"))));
        auto found=[](const Bytes &all) { return parseChapters((const uint8_t *)all.data(),all.size()); };
        auto all=found(other+usual);
        CHECK(all.size()==4 && all[0].start==0 && all[0].name=="Vorspann" && all[1].name=="Part" && all[2].name.empty() && all[3].start==900 && all[3].name=="End");
        CHECK(found(other).size()==1 && found(el(0x45B9,el(0x45BD,num(1))+atom(1,""))).empty() && found(other+el(0x45B9,"")).size()==1);
        CHECK(found(Bytes("\xB6\xFF\x00",3)).empty() && found("").empty());
    }

    // Keyframes the index leaves out
    Track only; only.number=1;
    auto look=[&](const Bytes &s,bool deep=false) { return glance((const uint8_t *)s.data(),s.size(),only,deep); };
    Bytes sound=el(0xA3,block(2,0,0x80,"sound")), late=el(0xE7,num(1000))+sound+el(0xA3,block(1,5,0,"inter"))+el(0xA3,block(1,9,0x80,"key"));
    for (bool sizeless : {false,true}) {
        auto wrap=[&](const Bytes &b) { return sizeless ? open(0x1F43B675,b)+el(0x1C53BB6B,"cues") : el(0x1F43B675,b); };
        Bytes one=wrap(el(0xE7,num(1000))+sound+el(0xA3,block(1,5,0x80,"key")));
        Glance g=look(one);
        CHECK(g.kind==Glance::Key && g.tick==1005 && (sizeless || g.next==one.size()));
        CHECK((uint8_t)one[one.find((char)0xE7)+g.relative]==0xA3 && one.substr(one.find((char)0xE7)+g.relative).find("key")<20);
        CHECK(look(wrap(late)).kind==Glance::Other && look(wrap(late),true).kind==Glance::Key && look(wrap(late),true).tick==1009);
        CHECK(look(wrap(el(0xE7,num(1000))+group)).kind==Glance::Other);                   // refers to another picture
        CHECK(look(wrap(el(0xE7,num(1000))+el(0xA0,el(0xA1,block(1,3,0,"key"))))).tick==1003);
        CHECK(look(wrap(el(0xE7,num(1000))+sound)).kind==Glance::Other);                   // no picture at all
        for (const Bytes &whole : {one,wrap(late)}) for (size_t n=0;n<whole.size();n++) {   // every short read asks for more, or already knows
            Glance part=look(whole.substr(0,n),true), all=look(whole,true);
            CHECK(part.kind==Glance::More ? part.need>n : part.kind==all.kind && part.tick==all.tick);
        }
    }
    { // Some writers don't mark every kind of keyframe, so look at the picture: here one after an access unit marker.
        Track film; film.number=1; film.codec="V_MPEGH/ISO/HEVC"; film.priv=Bytes(21,'\0')+"\xFF"+Bytes(4,'\0');
        auto nal=[](int kind,const Bytes &body) { return Box().u32((uint32_t)body.size()+2).u8((unsigned)kind<<1).u8(1).d+body; };
        auto starts=[&](const Bytes &s) { return startable(film,(const uint8_t *)s.data(),s.size(),true); };
        const Bytes marker=nal(35,"m"), open=marker+nal(21,"picture"), inter=marker+nal(1,"picture");
        for (int kind=0;kind<32;kind++) CHECK(starts(nal(kind,"x"))==(kind>=16 && kind<=21));
        CHECK(starts(open)==1 && starts(inter)==0 && starts(marker)==0 && starts("")==0);
        CHECK(startable(film,(const uint8_t *)open.data(),9,false)==-1);
        CHECK(startable(only,(const uint8_t *)open.data(),open.size(),true)==0);
        for (bool grouped : {false,true}) {
            auto wrap=[&](const Bytes &picture) {
                const Bytes b=block(1,5,0,picture);
                return el(0x1F43B675,el(0xE7,num(1000))+sound+(grouped ? el(0xA0,el(0xA1,b)+el(0xFB,num(1))) : el(0xA3,b)));
            };
            auto see=[&](const Bytes &s) { return glance((const uint8_t *)s.data(),s.size(),film,true); };
            CHECK(see(wrap(open)).kind==Glance::Key && see(wrap(open)).tick==1005 && see(wrap(inter)).kind==Glance::Other);
            for (size_t n=0;n<wrap(open).size();n++) { Glance g=see(wrap(open).substr(0,n)); CHECK(g.kind==Glance::More ? g.need>n : g.kind==Glance::Key); }
        }
        film.strip=open.substr(0,6);        // the start of every picture, kept once for the whole file
        CHECK(starts(open.substr(6))==1 && starts(inter.substr(6))==0);
        only.codec=film.codec; only.priv=film.priv;     // for the damaged data below
    }
    CHECK(look(el(0x1254C367,"tags")).kind==Glance::Other && look(Bytes(64,'x')).kind==Glance::Broken);
    {
        Bytes fake("\x1F\x43\xB6\x75",4), junk="abc"+fake+"nonsense"+fake+Bytes("\x84\xE7\x82\xFF\xFF",5);
        Bytes data=junk+el(0x1F43B675,el(0xBF,num(1))+cluster);
        auto find=[&](int64_t a,int64_t b) { return findCluster((const uint8_t *)data.data(),data.size(),a,b); };
        CHECK(find(0,5000)==junk.size() && find(1000,1000)==junk.size() && find(1001,5000)==SIZE_MAX && find(0,999)==SIZE_MAX);
    }
    {
        // A piece from 1000 to 2000 in milliseconds, with pictures every 40 from 800 on, stored so that some lean on later ones.
        std::vector<Frame> all;
        for (int64_t tick : {800,920,840,880,1040,960,1000,1080,1960,2080,2000,1990}) all.push_back({0,0,tick,all.empty()});
        const double units=90;                           // 90000 a second
        auto some=all;
        fit(all,some,units,1000,2000);
        auto at=[&](size_t i) { return some[i].sample; };
        // Those before it come right before its start, in order. Its own stay where they are.
        CHECK(at(0)==90000-450 && at(2)==90000-449 && at(3)==90000-448 && at(1)==90000-447 && at(5)==90000-446);
        CHECK(at(4)==-1 && at(6)==-1 && at(7)==-1 && at(8)==-1 && at(11)==-1);
        // The same for those after it, unless its own last one is later than that.
        CHECK(at(10)==1990*90+1 && at(9)==1990*90+2);
        CHECK([&] { some=all; some[11].tick=1950; fit(some,some,units,1000,2000); return at(10)==180000-900 && at(9)==180000-899; }());
        // Whatever is stored first, all get the same places.
        fit(all,some=all,units,1000,2000);
        std::vector<Frame> part(all.begin()+1,all.begin()+4);
        fit(all,part,units,1000,2000);
        CHECK(part[0].sample==at(1) && part[1].sample==at(2) && part[2].sample==at(3));
        // Nothing moves in a piece that starts and ends at a keyframe.
        part=all;
        fit(all,part,units,INT64_MIN,INT64_MAX);
        for (auto &f : part) CHECK(f.sample==-1);
        // More pictures than there are places still come in order.
        all.clear();
        for (int64_t i=0;i<2000;i++) all.push_back({0,0,i,!i});
        part=all;
        fit(all,part,units,1950,INT64_MAX);
        for (size_t i=1;i<part.size();i++) CHECK((i<1950 ? part[i].sample : part[i].tick*90)>=(i<=1950 ? part[i-1].sample : part[i-1].tick*90));
    }
    {
        const Bytes first=el(0x1F43B675,cluster), both=first+el(0xEC,Bytes(9,'\0'))+first;
        auto of=[&](size_t place) { return clusterOf((const uint8_t *)both.data(),both.size(),place); };
        CHECK(of(0)==0 && of(first.size()-1)==0 && of(first.size()+5)==0 && of(both.size()-first.size())==both.size()-first.size() && of(both.size()-1)==both.size()-first.size());
    }

    {
        // Even pieces, one of which starts right before the place to play from. None is half as long again as wanted, or less than half.
        auto all=[](double from,double to,double each,double near) {
            const auto cut=cuts(from,to,each,near);
            double before=from;
            bool right=true, there=near<=from+.5 || near>=to || near-.5<from+each/2 || to-(near-.5)<each/2;
            for (size_t i=0;i<=cut.size();i++) {
                const double at=i<cut.size() ? cut[i] : to;
                right&=at-before>=each/2-1e-6 && at-before<each*1.5+1e-6;
                there|=std::abs(at-(near-.5))<1e-6;
                before=at;
            }
            return right && there;
        };
        CHECK(cuts(10,40,10,0)==(std::vector<double>{20,30}));
        CHECK(all(0,140,6,0) && all(0,140,6,57.3) && all(0,140,6,3) && all(0,140,6,139.9) && all(100,3700,11.7,2000) && all(100,3700,11.7,50) && all(100,3700,11.7,102));
        CHECK(cuts(0,5,12,0).empty());
    }

    Track srt; srt.type=17; srt.codec="S_TEXT/UTF8";
    CHECK(cue(srt,"<i>Hi</i> & <font color=\"red\">you</font>\r\n\r\n5 < 6",3661.5,2)=="01:01:01.500 --> 01:01:03.500\n<i>Hi</i> &amp; you\n5 &lt; 6\n\n");
    CHECK(cue(srt," \n",1,1).empty());
    Track ass=srt; ass.codec="S_TEXT/ASS";
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\an8\\b1}One,\\Ntwo",1,1)=="00:00:01.000 --> 00:00:02.000 line:5%\nOne,\ntwo\n\n");
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\p1}m 0 0 l 5 5",1,1).empty());
    // Most drawings say where they go first, and \pos starts with the same letter.
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\an7\\pos(100,200)\\p1}m 0 0 l 400 0{\\p0}",1,1).empty());
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\pos(1,2)}Sign",1,1)=="00:00:01.000 --> 00:00:02.000\nSign\n\n");
    // Where and how lines are is in their styles too.
    ass.priv="[Script Info]\r\nPlayResX: 1920\r\nPlayResY: 1080\r\n\r\n[V4+ Styles]\r\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\r\n"
        "Style: Default,Arial,16,&Hffffff,&Hffffff,&H0,&H0,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\r\nStyle: Thoughts Top,Arial,16,&Hffffff,&Hffffff,&H0,&H0,0,-1,0,0,100,100,0,0,1,1,0,8,10,10,10,1\r\n\r\n[Events]\r\nFormat: Layer, Start\r\n";
    learnStyles(ass);
    CHECK(ass.styles.size()==2 && ass.tall==1080);
    CHECK(cue(ass,"0,0,Default,,0,0,0,,So",1,1)=="00:00:01.000 --> 00:00:02.000\nSo\n\n");
    CHECK(cue(ass,"0,0,Thoughts Top,,0,0,0,,So {\\i0}it{\\i1} is{\\i0}\\N",1,1)=="00:00:01.000 --> 00:00:02.000 line:5%\n<i>So </i>it<i> is</i>\n\n");
    CHECK(cue(ass,"0,0,Thoughts Top,,0,0,0,,{\\an3}{\\i0}So",1,1)=="00:00:01.000 --> 00:00:02.000 position:95% align:end\nSo\n\n");
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\an5\\pos(960,100)}Sign",1,1)=="00:00:01.000 --> 00:00:02.000 line:5%\nSign\n\n");
    CHECK(cue(ass,"0,0,Default,,0,0,0,,{\\pos(960,900)\\an7}Sign",1,1)=="00:00:01.000 --> 00:00:02.000\nSign\n\n");
    {
        Track ssa=ass; ssa.codec="S_TEXT/SSA"; ssa.styles.clear();
        ssa.priv="[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: A,Arial,16,1,1,1,1,0,0,1,1,1,6,1,1,1,0,1\nStyle: B,x";
        learnStyles(ssa);
        CHECK(ssa.styles["A"].key==8 && ssa.styles["B"].key==2);
        for (size_t n=0;n<ssa.priv.size();n++) { Track cut=ssa; cut.priv.resize(n); learnStyles(cut); }
    }
    ass.styles.clear(); ass.tall=0;
    // A note between braces is hidden in styled subtitles, and is text in the others.
    CHECK(cue(ass,"0,0,Default,,0,0,0,,Hello{TLC note: pun} there{",1,1)=="00:00:01.000 --> 00:00:02.000\nHello there{\n\n");
    CHECK(cue(srt,"{sighs} Hello",1,1)=="00:00:01.000 --> 00:00:02.000\n{sighs} Hello\n\n");
    CHECK(cue(srt,"<I>One</I><br />{\\an8}<s>two</s> <FONT size=1>three</FONT> <3",1,1)=="00:00:01.000 --> 00:00:02.000 line:5%\n<i>One</i>\ntwo three &lt;3\n\n");
    // Layers of a sign come once, also when something else stands between them. A piece with very many lines doesn't keep its pictures waiting.
    {
        Cues all;
        const Bytes sign=cue(srt,"A sign",1,1), other=cue(srt,"Another",1,1);
        for (const Bytes &one : {sign,other,sign,Bytes(),other}) all.add(one);
        CHECK(all.text==sign+other);
        const auto began=std::chrono::steady_clock::now();
        for (int i=0;i<60000;i++) all.add(cue(srt,"Syllable "+std::to_string(i),1,1));
        CHECK(std::chrono::steady_clock::now()-began<std::chrono::seconds(5));
        CHECK(all.text.size()>2000000);
    }
    // Whoever reads the line puts back what every packet leaves out.
    srt.strip="- "; CHECK(cue(srt,"- Hello",1,1)=="00:00:01.000 --> 00:00:02.000\n- Hello\n\n"); srt.strip.clear();

    // Letters that are written as names, in plain subtitles.
    CHECK(cue(srt,"Tom &amp; Jerry &#39;x&#39; &lt;3 &#91; R&D; &none;",1,1)=="00:00:01.000 --> 00:00:02.000\nTom &amp; Jerry 'x' &lt;3 [ R&amp;D; &amp;none;\n\n");
    CHECK(cue(ass,"0,0,Default,,0,0,0,,A &amp; B",1,1)=="00:00:01.000 --> 00:00:02.000\nA &amp;amp; B\n\n");
    { // WebVTT goes out as it is, with the settings behind its times. mkvmerge stores those beside the line.
        Track web=srt; web.codec="D_WEBVTT/SUBTITLES";
        CHECK(textSubtitle(web) && !textSubtitle(Track()));
        CHECK(cue(web,"name\nline:5% align:start\n<i>One</i> &amp;\r\n\ntwo\n",1,1)=="00:00:01.000 --> 00:00:02.000 line:5% align:start\n<i>One</i> &amp;\ntwo\n\n");
        CHECK(cue(web,"\n\nOne",1,1)=="00:00:01.000 --> 00:00:02.000\nOne\n\n" && cue(web,"\n\n",1,1).empty() && cue(web,"One",1,1).empty());
        const Bytes line=el(0xA0,el(0xA1,block(3,5,0,"One"))+el(0x9B,num(7))+el(0x75A1,el(0xA6,el(0xA5,"line:5%\nname\n"))));
        const Bytes other=el(0xA0,el(0xA1,block(3,9,0,"Two"))+el(0x75A1,el(0xA6,el(0xEE,num(4))+el(0xA5,"other"))));
        const Bytes file=el(0x1F43B675,el(0xE7,num(1000))+line+other);
        const auto blocks=read(file,Parse::Done).first;
        CHECK(blocks.size()==2 && file.substr(blocks[0].beside.first,blocks[0].beside.second)=="line:5%\nname\n" && !blocks[1].beside.second);
    }
    { // A sign in three layers.
        Bytes all;
        const Bytes sign=cue(ass,"0,0,Default,,0,0,0,,{\\bord3}Open",1,1);
        addCue(all,sign); addCue(all,cue(ass,"1,1,Default,,0,0,0,,Open",1,1)); addCue(all,cue(ass,"2,0,Default,,0,0,0,,Open",2,1)); addCue(all,"");
        CHECK(all==sign+"00:00:02.000 --> 00:00:03.000\nOpen\n\n");
    }
    { // What a track says about itself.
        auto track=[](const Bytes &body) { const Bytes all=el(0xD7,num(1))+body; return parseTrack((const uint8_t *)all.data(),all.size()); };
        Track t=track(el(0x22B59C,"por")+el(0x22B59D,"pt-BR"));
        CHECK(t.language=="por" && t.region=="pt-BR");
        const Bytes sound=el(0xE1,el(0xB5,Bytes("\x47\x3B\x80\x00",4))+el(0x9F,num(6)));      // 48000
        t=track(el(0x86,"A_AAC/MPEG4/LC")+sound);
        CHECK(t.codec=="A_AAC" && t.priv==Bytes("\x11\xB0",2));
        t=track(el(0x86,"A_AAC/MPEG4/LC")+el(0x63A2,"xy")+sound);
        CHECK(t.priv=="xy");
    }
    { // Four channels are taken for two in front and two behind, unless a comment says others.
        Track t; t.codec="A_FLAC"; t.channels=4; t.bits=16; t.rate=48000;
        t.priv=Bytes("fLaC")+Bytes(38,'\0');
        auto comment=[](const Bytes &words) { return Box().u8(0x84).u8(0).u16((unsigned)words.size()+12).raw(Bytes(4,'\0')).raw(Bytes("\1\0\0\0",4)).u8((unsigned)words.size()).zero(3).raw(words).d; };
        CHECK(usualSpeakers(t));
        t.priv+=comment("WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x33"); CHECK(usualSpeakers(t));
        t.priv=t.priv.substr(0,42)+comment("waveformatextensible_channel_mask=0x107"); CHECK(!usualSpeakers(t));
    }

    // Dolby Digital 5.1 at 48 kHz, and Dolby Digital Plus with an independent 5.1 stream.
    const uint8_t ac3[]={0x0B,0x77,0,0,0x1C,0x40,0xE1,0,0,0};
    AC3 a=parseAC3(ac3,sizeof ac3);
    CHECK(a.ok && !a.enhanced && a.rate==48000 && a.samples==1536 && a.config.size()==3);
    Bytes eac3("\x0B\x77\x00\x1F\x3F\x80",6); eac3.resize(64,'\0');
    a=parseAC3((const uint8_t *)eac3.data(),eac3.size());
    CHECK(a.ok && a.enhanced && a.rate==48000 && a.samples==1536 && !a.atmos);

    // Dolby Vision 8 keeps its record. Profile 7 falls back to its HDR10 base layer.
    for (int profile : {5,7,8}) {
        Track t; t.type=1; t.codec="V_MPEGH/ISO/HEVC"; t.width=3840; t.height=2160; t.transfer=16; t.primaries=9;
        t.priv=Bytes("\x01\x22\x20\x00\x00\x00\x90\x00\x00\x00\x00\x00\x99",13); t.priv.resize(30,'\0');
        t.dolby=Bytes({1,0,(char)(profile<<1),0x35,0x10});
        CHECK(prepareVideo(t));
        CHECK((t.entry.find("dvvC")!=Bytes::npos)==(profile==8));
        CHECK((t.entry.find("dvcC")!=Bytes::npos)==(profile==5));
        CHECK(t.dolbyProfile()==(profile==7 ? 0 : profile));
        CHECK(t.codecString.compare(0,4,profile==5 ? "dvh1" : "hvc1")==0);
        CHECK(plainHEVC(t)=="hvc1.2.4.L153.B0");
    }
    // The shape of the picture, in pixels or as a plain ratio, which is how FFmpeg writes it.
    for (unsigned unit : {0,3,4}) {
        Track t; t.type=1; t.codec="V_MPEG4/ISO/AVC"; t.priv=Bytes("\x01\x64\x00\x28\xFF\xE0\x00",7); t.width=1440; t.height=1080;
        t.displayUnit=unit; t.displayWidth=unit ? 16 : 1920; t.displayHeight=unit ? 9 : 1080;
        CHECK(prepareVideo(t));
        CHECK((t.entry.find("pasp")!=Bytes::npos)==(unit<4));
        CHECK((initSegment({&t}).find(Box().u32(1920u<<16).u32(1080u<<16).d)!=Bytes::npos)==(unit<4));
    }
    { Track t; t.type=1; t.codec="V_VP9"; t.width=t.height=16; CHECK(!prepareVideo(t)); }
    { Track t; t.codec="A_TRUEHD"; CHECK(!prepareAudio(t,ac3,sizeof ac3)); }

    // Damaged input must never read outside the buffer. Run under AddressSanitizer.
    Bytes tracks=el(0xAE,el(0xD7,num(1))+el(0x86,"V_MPEGH/ISO/HEVC")+el(0x63A2,Bytes(40,'x'))+el(0xE0,el(0xB0,num(64))+el(0xBA,num(64))+el(0x55B0,el(0x55BA,num(16)))));
    Bytes cues=el(0xBB,el(0xB3,num(5))+el(0xB7,el(0xF7,num(1))+el(0xF1,num(9))));
    std::mt19937 random(7);
    for (int i=0;i<40000;i++) {
        for (Bytes s : {el(0x1F43B675,cluster),open(0x1F43B675,cluster),tracks,cues,eac3}) {
            for (int k=0;k<1+(int)(random()%4);k++) s[random()%s.size()]=(char)random();
            s.resize(1+random()%s.size());
            std::vector<uint8_t> exact(s.begin(),s.end());
            uint64_t need; size_t sum=0;
            walk(exact.data(),exact.size(),need,[&](const Block &b) {
                for (auto &f : b.frames) { CHECK(f.first+f.second<=exact.size()); for (size_t n=0;n<f.second;n++) sum+=exact[f.first+n]; }
                return true;
            });
            Track t=parseTrack(exact.data(),exact.size()); prepareVideo(t);
            t.codec="A_AAC"; prepareAudio(t,exact.data(),exact.size());
            parseCues(exact.data(),exact.size(),1); parseAC3(exact.data(),exact.size());
            for (bool deep : {false,true}) { Glance g=glance(exact.data(),exact.size(),only,deep); CHECK(g.kind!=Glance::More || g.need>exact.size()); }
            findCluster(exact.data(),exact.size(),0,INT64_MAX);
            srt.strip.clear(); cue(srt,s,1,1); cue(ass,s,1,1);
        }
    }
    puts("Matroska tests passed");
}
