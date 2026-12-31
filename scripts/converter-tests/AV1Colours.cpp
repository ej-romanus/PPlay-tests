#include "AV1Colours.h"
#include <cassert>
#include <cstdio>
#include <string>
#include <vector>
static std::vector<uint8_t> bytes(const std::string &hex) {
    std::vector<uint8_t> b;
    for (size_t i=0;i+1<hex.size();i+=2) b.push_back((uint8_t)std::stoi(hex.substr(i,2),nullptr,16));
    return b;
}
int main() {
    auto read=[](const std::vector<uint8_t> &b) { return av1::colours(b.data(),b.size()); };
    // From films that SVT-AV1 and libaom made.
    struct { const char *setup; unsigned primaries,transfer,matrix; bool full; } films[]={
        {"81014c000a0e0000000cc4ff6700be1424402410",9,16,9,false},
        {"81014c000a0e0000000cc4ff6736be5424482410",9,18,9,false},
        {"81010c000a0e0000000cc4ff6736be4404040610",1,1,1,true},
        {"812100000a0e2000000cc4ff6736be4808080880",1,1,1,false},
    };
    for (auto &f : films) {
        const auto all=bytes(f.setup);
        const auto c=read(all);
        assert(c.primaries==f.primaries && c.transfer==f.transfer && c.matrix==f.matrix && c.full==f.full);
        for (size_t n=0;n<all.size();n++) assert(read({all.begin(),all.begin()+(long)n}).transfer==2);
        // Nothing that is damaged may lead out of it.
        for (size_t i=4;i<all.size();i++) for (int bit=0;bit<8;bit++) { auto bad=all; bad[i]^=(uint8_t)(1<<bit); read(bad); }
    }
    assert(read(bytes("81014c00")).transfer==2);
    puts("AV1 colours passed");
}
