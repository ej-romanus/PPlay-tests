#include "DTSHeight.h"
#include "../../Libraries/DTSX/tests/film.h"
#include <cstdio>
#include <vector>

static int failed=0;
#define check(what) do { if (!(what)) { failed++; printf("%s:%d: %s\n",__FILE__,__LINE__,#what); } } while (0)

int main() {
    static uint8_t packet[FILM_LARGEST];
    static int32_t samples[FILM_COUNT*12];
    for (int i=0;i<FILM_COUNT*12;i++) samples[i]=(int32_t)((uint32_t)i*2654435761u>>9)-4194304;
    check(dts::raised(packet,(size_t)film_packet(packet,0x1BF,1,samples)));
    check(!dts::raised(packet,(size_t)film_packet(packet,0x1BF,0,samples)));
    auto word=[](std::vector<uint8_t> v) { return dts::raised(v.data(),v.size()); };
    check(word({0,0xF1,0x40,0,0xD0}));
    check(word({0xF1,0x40,0,0xD3}));
    check(!word({0xF1,0x40,0,0xD4}));
    check(!word({0,0,2,0,8}));
    check(!word({}));
    if (!failed) puts("DTSHeight: all passed");
    return failed!=0;
}
