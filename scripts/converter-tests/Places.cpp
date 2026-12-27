#include "Places.h"
#include <cassert>
#include <cstdio>
int main() {
    const std::vector<places::Spot> film{{0,1000},{10,51000},{19.5,90000},{140,400000},{150,700000}};
    const std::string kept=places::write(film,900000);
    uint64_t from=0,size=0;
    // The piece that a place is in, from its start to that of the next.
    assert(places::find(kept,12,from,size) && from==51000 && size==39000);
    assert(places::find(kept,19.5,from,size) && from==90000 && size==310000);
    assert(places::find(kept,5000,from,size) && from==700000 && size==200000);
    // Whatever is on the disk, it is only ever a hint.
    assert(!places::find("",12,from,size));
    assert(!places::find(kept.substr(0,kept.size()-1),12,from,size));
    assert(!places::find("something else that is long enough to be read",12,from,size));
    assert(!places::find(places::write({},100),12,from,size));
    assert(!places::find(places::write({{0,500},{10,400}},900),5,from,size));
    // A link of an add-on changes, and the name of the file in it doesn't.
    assert(places::name("https://one.example/resolve/key1/The.Film.2020.2160p.mkv?a=1")==places::name("https://two.example/dl/x/The.Film.2020.2160p.mkv"));
    assert(places::name("https://one.example/play/1")!=places::name("https://two.example/play/1"));
    assert(places::name("https://one.example/a/film.mkv")!=places::name("https://two.example/b/film.mkv"));       // could be any
    assert(places::name("http://127.0.0.1:4000/token1/0123456789012345678901234567890123456789/3")==places::name("http://127.0.0.1:5000/token2/0123456789012345678901234567890123456789/3"));
    puts("Places passed");
}
