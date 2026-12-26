#pragma once
// The subtitles that only MP4s and streams have: WebVTT in boxes (S_MP4/wvtt), TTML (S_MP4/stpp) and the captions of American
// television, CEA-608 (S_MP4/c608). They become plain lines with the few tags that SRT files have, which everything here can show.
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>
#include "Matroska.h"

namespace lines {
using mkv::Bytes;
struct Line { int64_t start=0, length=0; Bytes text; };         // milliseconds

inline void put(Bytes &out,uint32_t c) {                        // UTF-8
    if (c<0x80) out+=(char)c;
    else if (c<0x800) { out+=(char)(0xC0|c>>6); out+=(char)(0x80|(c&63)); }
    else if (c<0x10000) { out+=(char)(0xE0|c>>12); out+=(char)(0x80|(c>>6&63)); out+=(char)(0x80|(c&63)); }
    else if (c<0x110000) { out+=(char)(0xF0|c>>18); out+=(char)(0x80|(c>>12&63)); out+=(char)(0x80|(c>>6&63)); out+=(char)(0x80|(c&63)); }
}
// &amp; and the like, at s[i]. Moves i past it.
inline void entity(const Bytes &s,size_t &i,Bytes &out) {
    const size_t end=s.find(';',i);
    if (end!=Bytes::npos && end-i<12) {
        const Bytes name=s.substr(i+1,end-i-1);
        static const std::map<Bytes,uint32_t> known={{"amp",'&'},{"lt",'<'},{"gt",'>'},{"quot",'"'},{"apos",'\''},{"nbsp",0xA0},{"lrm",0x200E},{"rlm",0x200F}};
        const auto found=known.find(name);
        uint32_t c=found!=known.end() ? found->second : 0;
        if (name.size()>1 && name[0]=='#') c=(uint32_t)(name[1]=='x' ? strtoul(name.c_str()+2,nullptr,16) : strtoul(name.c_str()+1,nullptr,10));
        if (c) { put(out,c); i=end+1; return; }
    }
    out+='&'; i++;
}
inline Bytes trimmed(const Bytes &s) {
    // Without spaces at the ends of its lines, and without empty lines.
    Bytes out;
    for (size_t at=0;at<=s.size();) {
        size_t end=s.find('\n',at);
        if (end==Bytes::npos) end=s.size();
        size_t a=at, b=end;
        while (a<b && (s[a]==' ' || s[a]=='\t' || s[a]=='\r')) a++;
        while (b>a && (s[b-1]==' ' || s[b-1]=='\t' || s[b-1]=='\r')) b--;
        if (b>a) { if (!out.empty()) out+='\n'; out.append(s,a,b-a); }
        at=end+1;
    }
    return out;
}
inline bool visible(const Bytes &s) {
    bool tag=false;
    for (char c : s) { if (c=='<') tag=true; else if (c=='>' && tag) tag=false; else if (!tag && (uint8_t)c>' ') return true; }
    return false;
}
// Where it stands, as on the keys of a phone turned over: 2 is below in the middle, 8 above.
inline Bytes placed(int key,const Bytes &text) { return key==2 ? text : "{\\an"+std::to_string(key)+"}"+text; }

// ---- WebVTT ----
inline Bytes plainVTT(const Bytes &s) {
    static const std::map<Bytes,const char *> colours={{"white","#ffffff"},{"lime","#00ff00"},{"cyan","#00ffff"},{"red","#ff0000"},{"yellow","#ffff00"},{"magenta","#ff00ff"},{"blue","#0000ff"},{"black","#000000"}};
    Bytes out; std::vector<bool> coloured;
    for (size_t i=0;i<s.size();) {
        if (s[i]=='&') { entity(s,i,out); continue; }
        const size_t end=s[i]=='<' ? s.find('>',i) : Bytes::npos;
        if (end==Bytes::npos) { out+=s[i++]; continue; }
        const Bytes tag=s.substr(i+1,end-i-1);
        i=end+1;
        const bool closes=!tag.empty() && tag[0]=='/';
        const Bytes name=tag.substr(closes,tag.find_first_of(". \t\n",closes)-(closes ? 1 : 0));
        if (name=="i" || name=="b" || name=="u") out+=(closes ? "</" : "<")+name+">";
        if (name!="c") continue;
        if (closes) { if (!coloured.empty()) { if (coloured.back()) out+="</font>"; coloured.pop_back(); } continue; }
        const char *colour=nullptr;
        for (size_t at=tag.find('.');at!=Bytes::npos;) {
            const size_t next=tag.find('.',at+1);
            const auto found=colours.find(tag.substr(at+1,next==Bytes::npos ? next : next-at-1));
            if (found!=colours.end() && !colour) colour=found->second;
            at=next;
        }
        coloured.push_back(colour!=nullptr);
        if (colour) out+=Bytes("<font color=\"")+colour+"\">";
    }
    while (!coloured.empty()) { if (coloured.back()) out+="</font>"; coloured.pop_back(); }
    return out;
}
inline int keyVTT(const Bytes &settings) {
    int row=0;                                                  // 0 below, 3 in the middle, 6 above
    const size_t at=settings.find("line:");
    if (at!=Bytes::npos) {
        char *end=nullptr;
        const double line=strtod(settings.c_str()+at+5,&end);
        if (*end=='%') row=line<33 ? 6 : line<60 ? 3 : 0; else row=line>=0 && line<6 ? 6 : 0;
    }
    int column=2;
    if (settings.find("position:")!=Bytes::npos) {
        const double place=strtod(settings.c_str()+settings.find("position:")+9,nullptr);
        if ((settings.find("align:start")!=Bytes::npos || settings.find("align:left")!=Bytes::npos) && place<30) column=1;
        if ((settings.find("align:end")!=Bytes::npos || settings.find("align:right")!=Bytes::npos) && place>70) column=3;
    }
    return row+column;
}
template <typename F> void boxes(const uint8_t *p,size_t n,F each) {
    for (size_t at=0;at+8<=n;) {
        const size_t size=(size_t)mkv::number(p+at,4);
        if (size<8 || size>n-at) return;
        each(mkv::bytes(p+at+4,4),p+at+8,size-8);
        at+=size;
    }
}
inline void readVTT(const uint8_t *p,size_t n,int64_t start,int64_t length,std::vector<Line> &out) {
    boxes(p,n,[&](const Bytes &type,const uint8_t *q,size_t m) {
        if (type!="vttc") return;
        Bytes text, settings;
        boxes(q,m,[&](const Bytes &type,const uint8_t *r,size_t k) {
            if (type=="payl") text=mkv::bytes(r,k);
            if (type=="sttg") settings=mkv::bytes(r,k);
        });
        text=trimmed(plainVTT(text));
        if (visible(text)) out.push_back({start,length,placed(keyVTT(settings),text)});
    });
}

// ---- TTML ----
// Just enough XML. Names lose what comes before their colon.
class Markup {
    const Bytes &_s; size_t _at=0;
public:
    enum Kind { Open, Close, Text, End } kind=End;
    Bytes name, text; std::map<Bytes,Bytes> has; bool empty=false;
    explicit Markup(const Bytes &s) : _s(s) {}
    Kind next() {
        has.clear(); text.clear(); empty=false;
        while (_at<_s.size()) {
            if (_s[_at]!='<') {
                while (_at<_s.size() && _s[_at]!='<') { if (_s[_at]=='&') entity(_s,_at,text); else text+=_s[_at++]; }
                return kind=Text;
            }
            if (!_s.compare(_at,4,"<!--")) { skip("-->"); continue; }
            if (!_s.compare(_at,9,"<![CDATA[")) { const size_t from=_at+9; skip("]]>"); text=_s.substr(from,_at>from+3 ? _at-3-from : 0); return kind=Text; }
            if (!_s.compare(_at,2,"<?")) { skip("?>"); continue; }
            if (!_s.compare(_at,2,"<!")) { skip(">"); continue; }
            _at++;
            const bool closes=_at<_s.size() && _s[_at]=='/';
            _at+=closes;
            name=word();
            while (_at<_s.size() && _s[_at]!='>') {
                if (_s[_at]=='/') { empty=true; _at++; continue; }
                if ((uint8_t)_s[_at]<=' ') { _at++; continue; }
                const size_t before=_at;
                const Bytes key=word();
                while (_at<_s.size() && (uint8_t)_s[_at]<=' ') _at++;
                if (_at<_s.size() && _s[_at]=='=') {
                    _at++;
                    while (_at<_s.size() && (uint8_t)_s[_at]<=' ') _at++;
                    const char quote=_at<_s.size() ? _s[_at] : 0;
                    if (quote=='"' || quote=='\'') {
                        Bytes value;
                        for (_at++;_at<_s.size() && _s[_at]!=quote;) { if (_s[_at]=='&') entity(_s,_at,value); else value+=_s[_at++]; }
                        _at++;
                        has[key]=value;
                    }
                }
                if (_at==before) _at++;
            }
            if (_at<_s.size()) _at++;
            return kind=closes ? Close : Open;
        }
        return kind=End;
    }
    Bytes operator[](const char *key) const { const auto i=has.find(key); return i==has.end() ? Bytes() : i->second; }
private:
    void skip(const char *end) { const size_t at=_s.find(end,_at); _at=at==Bytes::npos ? _s.size() : at+strlen(end); }
    Bytes word() {
        const size_t from=_at;
        while (_at<_s.size() && (uint8_t)_s[_at]>' ' && !strchr("=/>\"'",_s[_at])) _at++;
        const Bytes whole=_s.substr(from,_at-from);
        const size_t colon=whole.rfind(':');
        return colon==Bytes::npos ? whole : whole.substr(colon+1);
    }
};
class TTML {
    struct Look { Bytes style, weight, line, colour, align, display, origin, extent, region; };
    double _rate=30, _ticks=1, _cellsX=32, _cellsY=15, _wide=0, _high=0;
    std::map<Bytes,Look> _styles, _regions;
    static void over(Look &a,const Look &b) {
        for (auto part : {&Look::style,&Look::weight,&Look::line,&Look::colour,&Look::align,&Look::display,&Look::origin,&Look::extent,&Look::region}) if (!(b.*part).empty()) a.*part=b.*part;
    }
    Look own(const Markup &m) const {
        Look l;
        const Bytes names=m["style"];
        for (size_t at=0;at<names.size();) {
            size_t end=names.find(' ',at); if (end==Bytes::npos) end=names.size();
            const auto known=_styles.find(names.substr(at,end-at));
            if (known!=_styles.end()) over(l,known->second);
            at=end+1;
        }
        over(l,{m["fontStyle"],m["fontWeight"],m["textDecoration"],m["color"],m["textAlign"],m["displayAlign"],m["origin"],m["extent"],m["region"]});
        return l;
    }
    // Seconds, or less than 0 when there is none.
    double time(const Bytes &s) const {
        if (s.empty()) return -1;
        double part[4]={}; int n=0;
        const char *p=s.c_str(); char *end=nullptr;
        while (n<4) { part[n++]=strtod(p,&end); if (end==p) return -1; if (*end!=':') break; p=end+1; }
        if (n>=3) return part[0]*3600+part[1]*60+part[2]+(n==4 ? part[3]/_rate : 0);
        if (n==2) return part[0]*60+part[1];
        const Bytes unit=end;
        return part[0]*(unit=="h" ? 3600 : unit=="m" ? 60 : unit=="ms" ? .001 : unit=="f" ? 1/_rate : unit=="t" ? 1/_ticks : 1);
    }
    // Two lengths as parts of the picture.
    bool pair(const Bytes &s,double &x,double &y) const {
        const char *p=s.c_str(); char *end=nullptr;
        double v[2];
        for (int i=0;i<2;i++) {
            v[i]=strtod(p,&end);
            if (end==p) return false;
            const double whole=i ? _high : _wide;
            if (*end=='%') { v[i]/=100; end++; }
            else if (!strncmp(end,"px",2)) { if (whole<=0) return false; v[i]/=whole; end+=2; }
            else if (*end=='c') { v[i]/=i ? _cellsY : _cellsX; end++; }
            else if (!strncmp(end,"rw",2) || !strncmp(end,"rh",2)) { v[i]/=100; end+=2; }
            else return false;
            p=end;
        }
        x=v[0]; y=v[1];
        return true;
    }
    int key(const Look &l) const {
        double x=0,y=0,w=1,h=1;
        const bool place=pair(l.origin,x,y);
        if (!pair(l.extent,w,h) && place) { w=1-x; h=1-y; }
        if (!place && l.display.empty()) return 2;
        const double height=l.display=="after" ? y+h : l.display=="center" ? y+h/2 : y;
        const int row=height<.4 ? 6 : height<.62 ? 3 : 0;
        // Beside the middle only if the whole field is.
        const int column=w<.6 && x+w<.6 && (l.align=="left" || l.align=="start") ? 1 : w<.6 && x>.4 && (l.align=="right" || l.align=="end") ? 3 : 2;
        return row+column;
    }
    static Bytes colour(const Bytes &s) {
        if (s.size()>=7 && s[0]=='#') return s.substr(0,7);
        if (s.empty() || s=="transparent") return "";
        if (!s.compare(0,3,"rgb")) {
            int c[3]={}; const size_t at=s.find('(');
            if (at==Bytes::npos || sscanf(s.c_str()+at+1,"%d ,%d ,%d",c,c+1,c+2)!=3) return "";
            char out[8]; snprintf(out,sizeof out,"#%02x%02x%02x",c[0]&255,c[1]&255,c[2]&255); return out;
        }
        return s;
    }
public:
    void read(const Bytes &s,int64_t start,int64_t length,std::vector<Line> &out) {
        struct Level { Bytes name; Look look; double from, to; bool keeps; Bytes closes; };
        struct Said { double from,to; Bytes text; };
        std::vector<Level> levels;
        std::vector<Said> said;
        Bytes text; int inside=0, regionInside=0; Bytes region; double pfrom=0, pto=-1; Look plook;
        const double least=-1;
        Markup m(s);
        auto close=[&] {
            const Level l=levels.back();
            levels.pop_back();
            text+=l.closes;
            if (l.name=="region" && regionInside) regionInside--;
            if (l.name!="p" || !inside || --inside) return;
            Look all;
            const auto known=_regions.find(plook.region);
            if (known!=_regions.end()) over(all,known->second); else if (plook.region.empty() && _regions.size()==1) over(all,_regions.begin()->second);
            over(all,plook);
            const Bytes line=trimmed(text);
            if (visible(line)) said.push_back({pfrom,pto,placed(key(all),line)});
        };
        while (m.next()!=Markup::End) {
            if (m.kind==Markup::Text) {
                if (!inside) continue;
                const bool keeps=!levels.empty() && levels.back().keeps;
                for (char c : m.text) {
                    if (!keeps && (c=='\n' || c=='\r' || c=='\t')) c=' ';
                    if (!keeps && c==' ' && (text.empty() || text.back()==' ' || text.back()=='\n')) continue;
                    if (c!='\r') text+=c;
                }
                continue;
            }
            if (m.kind==Markup::Close) {
                // Whatever was left open ends here too. A name that nobody opened is nothing.
                size_t at=levels.size();
                while (at && levels[at-1].name!=m.name) at--;
                if (at) while (levels.size()>=at) close();
                continue;
            }
            if (levels.size()>60) return;
            Level l;
            l.name=m.name; l.look=own(m);
            l.keeps=m["space"].empty() ? !levels.empty() && levels.back().keeps : m["space"]=="preserve";
            if (m.name=="tt") {
                double a=0,b=0;
                if (sscanf(m["cellResolution"].c_str(),"%lf %lf",&a,&b)==2 && a>0 && b>0) { _cellsX=a; _cellsY=b; }
                if ((a=atof(m["frameRate"].c_str()))>0) _rate=a;
                double up=0,under=0;
                if (sscanf(m["frameRateMultiplier"].c_str(),"%lf %lf",&up,&under)==2 && up>0 && under>0) _rate*=up/under;
                if ((a=atof(m["tickRate"].c_str()))>0) _ticks=a; else if (!m["frameRate"].empty()) _ticks=_rate;
                if (sscanf(m["extent"].c_str(),"%lfpx %lfpx",&a,&b)==2 && a>0 && b>0) { _wide=a; _high=b; }
            }
            if (m.name=="style") { if (regionInside) over(_regions[region],l.look); else if (!m["id"].empty()) _styles[m["id"]]=l.look; }
            if (m.name=="region") { region=m["id"]; _regions[region]=l.look; regionInside++; }
            // Times count from where the element around them begins.
            const double base=levels.empty() ? 0 : levels.back().from, last=levels.empty() ? least : levels.back().to;
            const double from=time(m["begin"]), to=time(m["end"]), lasts=time(m["dur"]);
            l.from=base+std::fmax(from,0);
            l.to=to>=0 ? base+to : lasts>=0 ? l.from+lasts : last;
            if (last>=0 && l.to>last) l.to=last;
            if (m.name=="p" && !inside++) {
                text.clear(); pfrom=l.from; pto=l.to;
                plook={};
                for (auto &one : levels) over(plook,one.look);
                over(plook,l.look);
            }
            if (inside && m.name=="br") text+='\n';
            if (inside && (m.name=="p" || m.name=="span")) {
                const Look &look=m.name=="p" ? plook : l.look;
                auto wrap=[&](const Bytes &open,const char *end) { text+=open; l.closes=end+l.closes; };
                const Bytes c=colour(look.colour);
                if (!c.empty() && c!="white" && c!="#ffffff" && c!="#FFFFFF") wrap("<font color=\""+c+"\">","</font>");
                if (look.style=="italic" || look.style=="oblique") wrap("<i>","</i>");
                if (look.weight=="bold") wrap("<b>","</b>");
                if (look.line=="underline") wrap("<u>","</u>");
            }
            levels.push_back(l);
            if (m.empty) close();
        }
        while (!levels.empty()) close();
        // Some count from the start of the film and some from the start of the sample. The times themselves tell.
        const double at=start/1000., most=length>0 ? length/1000. : 0;
        double first=1e12, end=0;
        for (auto &one : said) { first=std::fmin(first,one.from); end=std::fmax(end,one.to); }
        const bool own=at>0 && first<at-1 && (most<=0 || end<=most+1);
        for (auto &one : said) {
            double from=one.from+(own ? at : 0), to=one.to<0 ? at+(most>0 ? most : 5) : one.to+(own ? at : 0);
            // The next sample says the rest of a line that goes on.
            if (most>0) { from=std::fmax(from,at); to=std::fmin(to,at+most); }
            if (to-from>.01) out.push_back({(int64_t)llround(from*1000),(int64_t)llround((to-from)*1000),one.text});
        }
    }
};

// ---- CEA-608 ----
class Captions {
    struct Dot { uint16_t c=0; bool italic=false; };
    struct Page { Dot at[15][32]; };
    Page _shown, _hidden;
    enum { None, Pop, Roll, Paint } _mode=None;
    int _row=14, _column=0, _rows=2, _last=-1, _service=-1, _now=-1;
    bool _italic=false;
    int64_t _since=0, _first=0; Bytes _text;               // when these words began, here and at all

    Page &page() { return _mode==Pop ? _hidden : _shown; }
    void type(uint32_t c) {
        if (_mode==None) return;
        page().at[_row][_column]={(uint16_t)c,_italic};
        if (_column<31) _column++;
    }
    static Bytes words(const Page &p) {
        Bytes out; int lowest=-1, highest=15;
        for (int y=0;y<15;y++) {
            Bytes row; bool italic=false, seen=false;
            for (int x=0;x<32;x++) {
                const Dot &d=p.at[y][x];
                const bool blank=!d.c || d.c==' ';
                if (!blank && d.italic!=italic) { row+=italic ? "</i>" : "<i>"; italic=!italic; }
                put(row,blank ? ' ' : d.c);
                seen|=!blank;
            }
            if (!seen) continue;
            if (italic) row+="</i>";
            size_t end;
            while ((end=row.find(" </i>"))!=Bytes::npos) row.replace(end,5,"</i>");
            // The code that changes the look of a word takes a place of its own.
            for (size_t x=0;(x=row.find("  ",x))!=Bytes::npos;) row.erase(x,1);
            out+=row+'\n';
            lowest=y; if (highest==15) highest=y;
        }
        return lowest<0 ? "" : placed(lowest<6 ? 8 : highest>4 && lowest<10 ? 5 : 2,trimmed(out));
    }
    void look(int64_t now,std::vector<Line> &out) {
        const Bytes next=words(_shown);
        if (next==_text) return;
        // Words that come one letter at a time would be a line for each.
        if (_mode!=Pop && !_text.empty() && now-_since<250 && next.size()>_text.size()) { _text=next; return; }
        say(now,out);
        _text=next; _since=_first=now;
    }
    // Words that nothing takes away go by themselves, as on a television.
    void say(int64_t until,std::vector<Line> &out) {
        until=std::min(until,_first+16000);
        if (!_text.empty() && until>_since) out.push_back({_since,until-_since,_text});
    }
    void control(int a,int b) {
        if (a==0x17 && b>=0x21 && b<=0x23) { _column=std::min(31,_column+b-0x20); return; }
        if ((a==0x14 || a==0x15) && b>=0x20 && b<=0x2F) switch (b) {
            case 0x20: _mode=Pop; return;
            case 0x21: if (_column) page().at[_row][--_column]={}; return;
            case 0x24: for (int x=_column;x<32;x++) page().at[_row][x]={}; return;
            case 0x25: case 0x26: case 0x27:
                if (_mode!=Roll) { _shown=_hidden={}; _row=14; }
                _mode=Roll; _rows=b-0x23; _column=0; return;
            case 0x29: _mode=Paint; return;
            case 0x2C: _shown={}; return;
            case 0x2D:
                if (_mode!=Roll) return;
                for (int y=0;y<_row;y++) for (int x=0;x<32;x++) _shown.at[y][x]=y>_row-_rows ? _shown.at[y+1][x] : Dot{};
                for (auto &d : _shown.at[_row]) d={};
                _column=0; return;
            case 0x2E: _hidden={}; return;
            case 0x2F: std::swap(_shown,_hidden); _mode=Pop; return;
            default: return;
        }
        if (b>=0x40) {                                          // a place, and how the words there look
            static const int8_t rows[]={10,-1,0,1,2,3,11,12,13,14,4,5,6,7,8,9};
            const int row=rows[(a&7)*2+(b>>5&1)];
            if (row<0) return;
            if (_mode==Roll && row!=_row) {                     // the lines there move along
                Page moved;
                for (int i=0;i<_rows;i++) if (row-i>=0 && _row-i>=0) for (int x=0;x<32;x++) moved.at[row-i][x]=_shown.at[_row-i][x];
                _shown=moved;
            }
            _row=row;
            const int how=b>>1&15;
            _italic=how==7;
            _column=how>=8 ? (how-8)*4 : 0;
            return;
        }
        if (a==0x11 && b<0x30) { _italic=(b>>1&7)==7; type(' '); return; }
        static const uint16_t special[]={0xAE,0xB0,0xBD,0xBF,0x2122,0xA2,0xA3,0x266A,0xE0,' ',0xE8,0xE2,0xEA,0xEE,0xF4,0xFB};
        if (a==0x11) { type(special[b&15]); return; }
        static const uint16_t more[2][32]={
            {0xC1,0xC9,0xD3,0xDA,0xDC,0xFC,0x2018,0xA1,'*','\'',0x2014,0xA9,0x2120,0x2022,0x201C,0x201D,0xC0,0xC2,0xC7,0xC8,0xCA,0xCB,0xEB,0xCE,0xCF,0xEF,0xD4,0xD9,0xF9,0xDB,0xAB,0xBB},
            {0xC3,0xE3,0xCD,0xCC,0xEC,0xD2,0xF2,0xD5,0xF5,'{','}','\\','^','_','|','~',0xC4,0xE4,0xD6,0xF6,0xDF,0xA5,0xA4,0xA6,0xC5,0xE5,0xD8,0xF8,0x250C,0x2510,0x2514,0x2518}};
        if (a==0x12 || a==0x13) {                               // stands in for the letter before it
            if (_column) _column--;
            type(more[a-0x12][b&31]);
        }
    }
    void pair(int field,int a,int b,int64_t now,std::vector<Line> &out) {
        a&=127; b&=127;
        if (!a && !b) return;
        if (a>=0x10 && a<0x20) {
            const int service=field*2+(a>>3&1);
            // The film's first service is the one to show, and every command comes twice.
            if (_service<0) _service=service;
            _now=service;
            if (service!=_service) return;
            const int whole=a<<8|b;
            if (whole==_last) { _last=-1; return; }
            _last=whole;
            control(a&~8,b);
        } else if (a>=0x20) {
            if (_now!=_service || _now/2!=field) return;
            _last=-1;
            for (int c : {a,b}) {
                static const std::map<int,int> other={{0x2A,0xE1},{0x5C,0xE9},{0x5E,0xED},{0x5F,0xF3},{0x60,0xFA},{0x7B,0xE7},{0x7C,0xF7},{0x7D,0xD1},{0x7E,0xF1},{0x7F,0x2588}};
                const auto found=other.find(c);
                if (c>=0x20) type((uint32_t)(found==other.end() ? c : found->second));
            }
        } else return;
        look(now,out);
    }
public:
    // Boxes as an MP4 has them, or threes of a kind and two letters, which is what FFmpeg makes of those.
    void read(const uint8_t *p,size_t n,int64_t start,std::vector<Line> &out) {
        if (n>=3 && (p[0]&0xF8)==0xF8) {
            for (size_t i=0;i+3<=n;i+=3) if ((p[i]&4) && (p[i]&3)<2) pair(p[i]&1,p[i+1],p[i+2],start,out);
            return;
        }
        boxes(p,n,[&](const Bytes &type,const uint8_t *q,size_t m) {
            if (type!="cdat" && type!="cdt2") return;
            for (size_t i=0;i+2<=m;i+=2) pair(type=="cdt2",q[i],q[i+1],start,out);
        });
    }
    // A film is read in stretches. What one leaves on the screen goes on in the next.
    void begin(int64_t now) {
        if (now-_first>=16000) { _shown={}; _text.clear(); }
        _since=now;
    }
    void end(int64_t now,std::vector<Line> &out) { say(now,out); }
};

// One track, in the order of the film. Lines only come out once it is known how long they stay, so reading on never
// changes what was said. A copy goes on from the same place.
class Reader {
    Bytes _codec; Captions _captions;
public:
    explicit Reader(Bytes codec) : _codec(std::move(codec)) {}
    // Whether a stretch needs the reader that the one before it left behind.
    bool goesOn() const { return _codec=="S_MP4/c608"; }
    void begin(int64_t at) { _captions.begin(at); }
    void read(const uint8_t *p,size_t n,int64_t start,int64_t length,std::vector<Line> &out) {
        if (_codec=="S_MP4/wvtt") readVTT(p,n,start,length,out);
        else if (_codec=="S_MP4/stpp") TTML().read(mkv::bytes(p,n),start,length,out);
        else _captions.read(p,n,start,out);
    }
    void end(int64_t at,std::vector<Line> &out) { _captions.end(at,out); }
};
}
