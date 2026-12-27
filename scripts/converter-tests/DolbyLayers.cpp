#include "DolbyStore.h"
#include <cassert>
#include <cstdio>
#include <random>
using mkv::Bytes;
extern "C" {                            // nothing here changes metadata
DoviRpuOpaque *dovi_parse_unspec62_nalu(const uint8_t *,size_t) { return nullptr; }
int32_t dovi_convert_rpu_with_mode(DoviRpuOpaque *,uint8_t) { return -1; }
const DoviData *dovi_write_unspec62_nalu(DoviRpuOpaque *) { return nullptr; }
void dovi_data_free(const DoviData *) {}
void dovi_rpu_free(DoviRpuOpaque *) {}
}
struct Writer {
    std::vector<bool> bits;
    void put(int n,uint64_t v) { while (n--) bits.push_back(v>>n&1); }
    void count(uint64_t v) { int n=0; while ((v+1)>>(n+1)) n++; put(n,0); put(n+1,v+1); }
    void either(int64_t v) { count(v>0 ? 2*v-1 : -2*v); }
    void number(double v) { const int64_t all=llround(v*(1<<23)); either(all>>23); put(23,all&((1<<23)-1)); }
    // A unit with its header, checksum and escaping, as in a film.
    Bytes unit() const {
        Bytes d="\x19"; auto b=bits;
        while (b.size()%8) b.push_back(false);
        for (size_t i=0;i<b.size();i+=8) { int v=0; for (int k=0;k<8;k++) v=v*2+b[i+k]; d+=(char)v; }
        uint32_t crc=0xFFFFFFFF;
        for (size_t i=1;i<d.size();i++) { crc^=(uint32_t)(uint8_t)d[i]<<24; for (int k=0;k<8;k++) crc=crc<<1^(crc>>31 ? 0x04C11DB7 : 0); }
        for (int i=3;i>=0;i--) d+=(char)(crc>>(8*i));
        d+='\x80';
        Bytes out("\x7c\x01",2);
        int zeros=0;
        for (char c : d) { if (zeros>=2 && (uint8_t)c<4) { out+='\3'; zeros=0; } out+=c; zeros=c ? 0 : zeros+1; }
        return out;
    }
};
// Colours that depend on everything, light in three parts, and a second layer in steps of 1.5 of the 4096.
static Writer film(double slope=1.5/4096,bool alone=false,bool same=false,int whole=4) {
    Writer w;
    w.put(6,2); w.put(11,18); w.put(4,1); w.put(4,0); w.put(1,1); w.put(1,0); w.put(2,0); w.count(23); w.put(2,1); w.put(1,0);
    w.count(2); w.count(2); w.count(whole); w.put(1,0); w.put(3,0); w.put(1,1); w.put(1,alone); w.put(1,1); w.put(1,same);
    if (same) { w.count(0); return w; }
    w.count(0); w.count(0); w.count(0);
    w.count(2); for (int v : {0,0,300,723}) w.put(10,v);          // the first part is empty
    for (int i=0;i<2;i++) { w.count(0); w.put(10,0); w.put(10,1023); }
    if (!alone) { w.put(3,0); w.put(10,0); w.put(10,1023); }
    w.count(0); w.count(0);
    w.count(0); w.count(0); w.put(1,0); w.number(-3); w.number(0);
    w.count(0); w.count(1); w.number(-.0125); w.number(.9); w.number(.25);
    w.count(0); w.count(0); w.put(1,0); w.number(-.0145); w.number(.98);
    for (int c=0;c<2;c++) {
        w.count(1); w.put(2,2); w.number(c ? -.02 : .03);
        for (int k=0;k<21;k++) w.number(k==1+c ? .9 : k==5 ? .1 : k==10 ? -.05 : k==20 ? .02 : 0);
    }
    if (!alone) for (int c=0;c<3;c++) { w.put(10,512+c); w.number(.125); w.number(slope); w.number(0); }
    w.put(32,0x12345678);                                         // what follows is about scenes
    return w;
}
struct Plane {
    int wide, high; std::vector<int> d;
    Plane(int w,int h) : wide(w), high(h), d((size_t)(w*h)) {}
    int &at(int x,int y) { assert(x>=0 && y>=0 && x<wide && y<high); return d[(size_t)(y*wide+x)]; }
};
struct Colours { Plane u,v; };
static int one(Plane *p,int x,int y) { return p->at(x,y); }
static dolby::Two two(Colours *p,int x,int y) { return {p->u.at(x,y),p->v.at(x,y)}; }
int main() {
    setvbuf(stdout,nullptr,_IOLBF,0);
    dolby::Recipe r;
    const Bytes rpu=film().unit();
    auto read=[&](const Bytes &unit) { return dolby::readRecipe((const uint8_t *)unit.data(),unit.size(),r); };
    assert(read(rpu)==dolby::Read::New && r.adds && r.fraction==23);
    assert(r.curves[0].ends==(std::vector<int>{0,0,300,1023}) && r.curves[0].pieces[1].powers==2 && std::fabs(r.curves[0].pieces[1].c[0]+.0125)<1e-6);
    assert(r.curves[1].pieces[0].mixed && r.curves[2].pieces[0].powers==3 && std::fabs(r.curves[2].pieces[0].c[3]-.9)<1e-6);
    assert(r.rests[2].zero==514 && r.rests[0].slope==3072 && r.rests[0].most==1<<20);
    // Nothing that is unusual, damaged or cut short may be drawn, or change what is there.
    assert(read(film(0,false,true).unit())==dolby::Read::Same && r.adds);
    assert(read(film(1.5/4096,false,false,6).unit())==dolby::Read::Bad && r.adds);
    for (size_t i=2;i<rpu.size();i++) { Bytes bad=rpu; bad[i]^=0x10; assert(read(bad)==dolby::Read::Bad); }
    std::mt19937 any(7);
    static dolby::Tables t;
    int fine=0;
    for (int i=0;i<20000;i++) {
        Writer w=film();
        for (int k=any()%4;k>=0;k--) { const size_t at=any()%w.bits.size(); w.bits[at]=!w.bits[at]; }
        if (any()%4==0) w.bits.resize(any()%w.bits.size());
        if (read(w.unit())!=dolby::Read::New) continue;
        fine++;
        if (i%50==0) {
            dolby::fill(r,i&1,t);
            for (int k=0;k<4096;k++) { const int v=dolby::colour(&t,k&1,any()&1023,any()&1023,any()&1023,any()&1023); assert(v>=0 && v<4096); }
        }
    }
    assert(fine>200);
    // Only there for its form: nothing to add. Without a second layer it's the same.
    assert(read(film(0).unit())==dolby::Read::New && !r.adds);
    assert(read(film(0,true).unit())==dolby::Read::New && !r.adds);

    // Straight lines give the first layer as it was, whatever the pattern, and every step of the second one counts.
    assert(read(rpu)==dolby::Read::New);
    dolby::Recipe plain=r;
    for (auto &c : plain.curves) { c.ends={0,1023}; dolby::Piece p; p.powers=1; p.c[1]=1; c.pieces={p}; }
    for (int odd=0;odd<2;odd++) {
        dolby::fill(plain,odd,t);
        for (int code=64;code<=940;code++) for (int k=0;k<4;k++) assert(dolby::fewer(dolby::light(&t,code,512),k&1,k>>1,odd,940)==code);
    }
    assert(t.rest[0][513]==0 && t.rest[0][514]==2 && t.rest[0][510]==-2 && t.rest[0][522]==14 && t.rest[0][1023]==512 && t.rest[1][513]==0);
    for (int v=400;v<404;v++) { int sum=0; for (int k=0;k<4;k++) sum+=dolby::fewer(v,k&1,k>>1,0,940); assert(sum==v); }

    // A film made the way a studio does: the picture in 12 bits, a first layer bent by the opposite of the curves, and what
    // is missing in the second one. Together they have to come much closer to the picture than the first alone.
    const int w=128,h=64;
    dolby::fill(r,0,t);
    Plane light(w,h), first(w,h), second(w/2,h/2);
    Colours whole{{w/2,h/2},{w/2,h/2}}, colours{{w/2,h/2},{w/2,h/2}}, more{{w/4,h/4},{w/4,h/4}};
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
        light.at(x,y)=(int)(1900+900*std::sin(x*.05)+500*std::cos(y*.07+x*.02));
        const int poorer=light.at(x,y)-(int)(90*std::sin(x*.11+y*.09));
        for (int c=0;c<1024;c++) if (std::abs(t.bent[0][c]-poorer)<std::abs(t.bent[0][first.at(x,y)]-poorer)) first.at(x,y)=c;
    }
    for (int y=0;y<h/2;y++) for (int x=0;x<w/2;x++) {
        int missing=0;
        for (int k=0;k<4;k++) missing+=light.at(2*x+(k&1),2*y+(k>>1))-t.bent[0][first.at(2*x+(k&1),2*y+(k>>1))];
        second.at(x,y)=dolby::within((int)llround(missing/4./1.5)+512,0,1023);
        colours.u.at(x,y)=400+x; colours.v.at(x,y)=600-y;
    }
    auto bright=[&](int x,int y) { const int left=x ? 2*x-1 : 0;
        return dolby::centre(first.at(left,2*y),first.at(2*x,2*y),first.at(2*x+1,2*y),first.at(left,2*y+1),first.at(2*x,2*y+1),first.at(2*x+1,2*y+1)); };
    for (int y=0;y<h/2;y++) for (int x=0;x<w/2;x++) {
        whole.u.at(x,y)=dolby::mix(&t,0,0,bright(x,y),colours.u.at(x,y),colours.v.at(x,y))+(int)(60*std::sin(x*.06+y*.03));
        whole.v.at(x,y)=dolby::mix(&t,1,0,bright(x,y),colours.u.at(x,y),colours.v.at(x,y))+(int)(60*std::cos(x*.05-y*.04));
    }
    // The colours of the second layer lie on every other one of the first, and between two lines.
    for (int y=0;y<h/4;y++) for (int x=0;x<w/4;x++) for (int c=0;c<2;c++) {
        Plane &all=c ? whole.v : whole.u; double missing=0;
        for (int k=0;k<2;k++) missing+=all.at(2*x,2*y+k)-dolby::mix(&t,c,0,bright(2*x,2*y+k),colours.u.at(2*x,2*y+k),colours.v.at(2*x,2*y+k));
        (c ? more.v : more.u).at(x,y)=(int)llround(missing/2/1.5)+513+c;
    }
    double with[3]={}, without[3]={};
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
        with[0]+=std::fabs(dolby::lightAt(&t,&first,&second,x,y,w,h)*4+1.5-light.at(x,y));
        without[0]+=std::abs(t.bent[0][first.at(x,y)]-light.at(x,y));
        if (x>=w/2 || y>=h/2) continue;
        const dolby::Two c=dolby::colourAt(&t,&first,&colours,&more,x,y,w/2,h/2);
        with[1]+=4*std::fabs(c.u*4-whole.u.at(x,y)); with[2]+=4*std::fabs(c.v*4-whole.v.at(x,y));
        without[1]+=4*std::abs(dolby::mix(&t,0,0,bright(x,y),colours.u.at(x,y),colours.v.at(x,y))-whole.u.at(x,y));
        without[2]+=4*std::abs(dolby::mix(&t,1,0,bright(x,y),colours.u.at(x,y),colours.v.at(x,y))-whole.v.at(x,y));
    }
    for (int c=0;c<3;c++) printf("Off by %.1f of 4096 without the second layer, %.1f with it\n",without[c]/w/h,with[c]/w/h);
    assert(with[0]*8<without[0] && with[1]*8<without[1] && with[2]*8<without[2]);

    // Out of a frame come the second layer without its own header and the metadata.
    auto unit=[](int type,const Bytes &body) { const Bytes n=Bytes(1,(char)(type<<1))+"\1"+body; return Bytes("\0\0",2)+(char)(n.size()>>8)+(char)n.size()+n; };
    const Bytes frame=unit(1,"first")+unit(63,"second")+unit(62,"said")+unit(63,"third"); Bytes other,said;
    assert(dolby::splitFrame((const uint8_t *)frame.data(),frame.size(),4,other,said));
    assert(other==Bytes("\0\0\0\6second\0\0\0\5third",19) && said==Bytes("\x7c\1said",6));
    for (size_t n=1;n<unit(1,"first").size();n++) { Bytes a,b; assert(!dolby::splitFrame((const uint8_t *)frame.data(),n,4,a,b)); }
    // A second layer with a track of its own ends up in the same place.
    {
        Bytes joined=unit(1,"first");
        dolby::join(joined,4,unit(1,"second")+unit(62,"said"),4);
        assert(joined==unit(1,"first")+unit(63,unit(1,"second").substr(4))+unit(62,"said"));
        const Bytes before=joined;
        dolby::join(joined,4,unit(1,"second").substr(0,9),4); assert(joined==before);
        mkv::Track one, two; one.codec=two.codec="V_MPEGH/ISO/HEVC"; one.priv=Bytes(23,'\1'); two.dolby=Bytes("\1\0\x0E\x36\x60",5);
        assert(!dolby::belongs(one,two) && dolby::belongs(two,one) && one.dolbyProfile()==7 && dolby::describeAs8(one) && dolby::lengthSize(one)==2 && dolby::lengthSize(two)==4);
    }

    // What waits is there in its order, once, however often a piece comes, and what is farthest away goes first.
    {
        dolby::Store store("/tmp",40,40);
        Bytes d="before"; std::shared_ptr<const dolby::Recipe> last;
        const Bytes whole=unit(1,"first")+unit(62,rpu.substr(2))+unit(63,"second"), same=unit(1,"next")+unit(62,film(0,false,true).unit().substr(2)), none=unit(1,"plain");
        auto taken=dolby::Store::take(whole,4,1.5,d,last);
        assert(taken.at==6 && taken.size==10 && d.substr(6)==Bytes("\0\0\0\6second",10) && taken.seconds==1.5 && taken.recipe && taken.recipe->adds);
        assert(dolby::Store::take(same,4,2,d,last).recipe==taken.recipe && !dolby::Store::take(none,4,2,d,last).recipe && !last && d.size()==16);
        auto add=[&](size_t piece,size_t first,const char *text,bool last,size_t near) {
            std::vector<dolby::Store::Picture> all; Bytes d=text;
            for (size_t i=0;i<d.size();i+=5) { dolby::Store::Picture p; p.at=i; p.size=5; p.seconds=(double)(first+i/5); if (piece==1) p.recipe=std::make_shared<dolby::Recipe>(r); all.push_back(p); }
            store.add(piece,first,all,std::move(d),last,near);
        };
        auto text=[&](size_t piece,size_t number) { dolby::Store::Picture p; const auto here=store.get(piece,number,p);
            return here==dolby::Store::Here::Over ? Bytes("over") : here==dolby::Store::Here::No ? Bytes() : mkv::bytes(p.data(),p.size); };
        add(0,0,"firstother",false,0);
        assert(text(0,1)=="other" && text(0,2).empty() && !store.adds());
        add(0,0,"firstotherthird",false,0); add(0,0,"first",false,0); add(0,9,"never",false,0);
        assert(text(0,0)=="first" && text(0,1)=="other" && text(0,2)=="third" && text(0,3).empty());
        add(0,3,"",true,0);
        assert(text(0,3)=="over");
        dolby::Store::Picture held; assert(store.get(0,0,held)==dolby::Store::Here::Yes);
        add(1,0,"xxxxx",true,1); assert(store.adds() && text(1,0)=="xxxxx" && text(0,0)=="first");
        add(2,0,"yyyyyyyyyy",true,1); add(3,0,"zzzzz",true,1);
        assert(text(0,0).empty() && text(1,0)=="xxxxx" && text(2,1)=="yyyyy" && text(3,0)=="zzzzz");
        assert(mkv::bytes(held.data(),held.size)=="first");             // whoever still uses it keeps it
        dolby::Store nowhere("/nowhere",0,1000); std::vector<dolby::Store::Picture> one(1); one[0].size=3;
        nowhere.add(0,0,one,"abc",true,0); assert(nowhere.get(0,0,held)==dolby::Store::Here::Yes && mkv::bytes(held.data(),held.size)=="abc");
    }
    assert(strstr(dolby::sums,"struct Tables") && strstr(dolby::sums,"colourAt") && !strstr(dolby::sums,"//"));
    puts("Dolby Vision's second layer passed");
}
