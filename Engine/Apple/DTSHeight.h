#pragma once
// Finds the height of DTS:X in a packet of DTS, without decoding it.
#include <cstddef>
#include <cstdint>

namespace dts {
// It stands at the end of a packet, behind one of these words. A film for IMAX has the second kind, with a number for how
// it is made. D4 is left out, because nobody knows how loud its height is in the speakers below.
inline bool raised(const uint8_t *p,size_t n) {
    for (size_t i=0;i+4<=n;i++) {
        if (p[i]==0x02 && !p[i+1] && p[i+2]==0x08 && p[i+3]==0x50) return true;
        if (p[i]==0xF1 && p[i+1]==0x40 && !p[i+2] && (p[i+3]==0xD0 || p[i+3]==0xD1 || p[i+3]==0xD3)) return true;
    }
    return false;
}
}
