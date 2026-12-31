#include "Places.h"
#include <cassert>
#include <cstdio>
int main() {
    const std::vector<places::Spot> film{{0,1000,60000},{10,51000,95000},{19.5,90000,410000},{140,400000,710000},{150,700000,900000}};
    const std::string kept=places::write(film);
    uint64_t from=0,size=0;
    // The piece that a place is in. It reaches into the next one, up to the picture that one starts with.
    assert(places::find(kept,12,from,size) && from==51000 && size==44000);
    assert(places::find(kept,19.5,from,size) && from==90000 && size==320000);
    assert(places::find(kept,5000,from,size) && from==700000 && size==200000);
    // Whatever is on the disk, it is only ever a hint.
    assert(!places::find("",12,from,size));
    assert(!places::find(kept.substr(0,kept.size()-1),12,from,size));
    assert(!places::find("something else that is long enough to be read",12,from,size));
    assert(!places::find(places::write(std::vector<places::Spot>{}),12,from,size));
    assert(!places::find(places::write({{0,500,400}}),5,from,size));
    // A link of an add-on changes, and the name of the file in it doesn't.
    assert(places::name("https://one.example/resolve/key1/The.Film.2020.2160p.mkv?a=1")==places::name("https://two.example/dl/x/The.Film.2020.2160p.mkv"));
    assert(places::name("https://one.example/play/1")!=places::name("https://two.example/play/1"));
    assert(places::name("https://one.example/a/film.mkv")!=places::name("https://two.example/b/film.mkv"));       // could be any
    assert(places::name("http://127.0.0.1:4000/token1/0123456789012345678901234567890123456789/3")==places::name("http://127.0.0.1:5000/token2/0123456789012345678901234567890123456789/3"));
    // The start of a film and its index, for opening it again.
    places::Start start;
    start.length=5'000'000'000; start.listened=true;
    start.head=std::string("head\0with zeros",15);
    start.parts={{0x1C53BB6B,4'999'000'000,std::string(70000,'c')},{0x1654AE6B,300000,"tracks"}};
    const std::string whole=places::write(start);
    places::Start again;
    assert(places::read(whole,again) && again.length==start.length && again.listened && !again.raised && again.head==start.head);
    assert(again.parts.size()==2 && again.parts[0].id==0x1C53BB6B && again.parts[0].at==4'999'000'000 && again.parts[0].data==start.parts[0].data && again.parts[1].data=="tracks");
    // Cut off anywhere, or with a length that isn't true, it is nothing.
    for (size_t n=0;n<whole.size();n+=n<200 ? 1 : 997) assert(!places::read(whole.substr(0,n),again) && !again.length && again.parts.empty());
    std::string wrong=whole;
    for (size_t i=24;i<32;i++) wrong[i]='\xff';
    assert(!places::read(wrong,again) && !places::read(whole+"x",again) && !places::read(kept,again));
    start.head.assign(places::kLargestStart+1,'h');
    assert(places::write(start).empty() && places::write(places::Start()).empty());
    puts("Places passed");
}
