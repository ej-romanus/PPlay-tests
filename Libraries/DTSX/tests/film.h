// Writes DTS-HD Master Audio with the height of DTS:X, for the tests. It is stored without squeezing anything, and without
// the older DTS that films also carry for old players.
#pragma once
#include <stdint.h>
#include <string.h>

enum { FILM_COUNT=512, FILM_SEGMENT=256, FILM_LARGEST=64000 };
enum { FILM_71=0x7E7, FILM_51=0x2F };        // C L R Ls Rs LFE . Lsr Rsr Lss Rss, from the lowest bit

typedef struct { uint8_t *to; long bits; } film_bits;

static void film_put(film_bits *b,int count,uint32_t v) {
    while (count--) {
        uint8_t *at=b->to+b->bits/8;
        const int bit=7-(int)(b->bits++%8);
        *at=(uint8_t)((*at&~(1<<bit))|(((v>>count)&1)<<bit));
    }
}
static void film_even(film_bits *b,int to) { while (b->bits%to) film_put(b,1,0); }

// A set of channels: how it is stored, or its samples. at[c] is where its channel c is among the given ones.
static void film_head(film_bits *b,int channels,int mask,int only) {
    const long start=b->bits;
    film_put(b,10,0);
    film_put(b,4,(uint32_t)channels-1);
    film_put(b,channels,(1u<<channels)-1);   // nothing is built on older DTS
    film_put(b,5,23); film_put(b,5,23);      // 24 bits, stored as 24
    film_put(b,4,12);                        // 48 kHz
    film_put(b,4,0);
    if (mask) {
        film_put(b,2,2);                     // the main channels, with no smaller mix
        film_put(b,1,(uint32_t)only);
        film_put(b,1,1); film_put(b,11,(uint32_t)mask);
    } else film_put(b,1,0);
    film_put(b,1,0);
    film_put(b,4*channels,0);
    film_put(b,2*channels,0);
    film_even(b,8);
    film_put(b,16,0);
    film_bits size={b->to,start};
    film_put(&size,10,(uint32_t)((b->bits-start)/8-1));
}
static void film_sizes(film_bits *b,int channels) {
    for (int s=0;s<FILM_COUNT/FILM_SEGMENT;s++) film_put(b,16,(s ? 1 : 2)+(uint32_t)channels*FILM_SEGMENT*3-1);
    film_even(b,8);
    film_put(b,16,0);
}
static void film_samples(film_bits *b,int channels,const int *at,const int32_t *samples,int stride) {
    for (int s=0;s<FILM_COUNT/FILM_SEGMENT;s++) {
        if (s) film_put(b,1,0);
        film_put(b,2,2);                     // the same for every channel, as plain numbers
        if (!s) film_put(b,5,23);
        film_put(b,5,23);
        for (int c=0;c<channels;c++) for (int i=0;i<FILM_SEGMENT;i++) {
            const int32_t v=samples[(s*FILM_SEGMENT+i)*stride+at[c]];
            film_put(b,24,((uint32_t)v<<1)^(uint32_t)(v>>31));
        }
        film_even(b,8);
    }
}

// One packet with 512 samples of each channel in 24 bits. The first ones are those of mask, in the order of its bits. If
// tall, the four overhead follow: front left and right, then back left and right. Gives its size.
static int film_packet(uint8_t *out,int mask,int tall,const int32_t *samples) {
    static uint8_t body[FILM_LARGEST*2];
    static const int bed[]={0,1,2,3,4,5,6,7};
    const int channels=__builtin_popcount((unsigned)mask), stride=channels+(tall ? 4 : 0);
    const int above[]={channels,channels+1,channels+2,channels+3};
    memset(body,0,sizeof body);
    film_bits b={body,0};
    film_put(&b,32,0x41A29547);
    film_put(&b,4,0); film_put(&b,8,15);
    film_put(&b,5,23);
    const long size=b.bits;
    film_put(&b,24,0);
    film_put(&b,4,0); film_put(&b,4,1); film_put(&b,4,8);
    film_put(&b,5,15); film_put(&b,2,0); film_put(&b,1,0); film_put(&b,5,10);
    while (b.bits<128) film_put(&b,1,0);
    film_head(&b,channels,mask,0);
    film_sizes(&b,channels);
    film_samples(&b,channels,bed,samples,stride);
    film_even(&b,32);
    if (tall) {
        film_put(&b,32,0x02000850);
        b.bits+=18*8;
        film_head(&b,4,0,0);
        film_sizes(&b,4);
        film_samples(&b,4,above,samples,stride);
        film_put(&b,16,0);
        film_even(&b,32);
    }
    const int bytes=(int)(b.bits/8);
    film_bits back={body,size};
    film_put(&back,24,(uint32_t)bytes-1);

    enum { HEAD=40 };
    memset(out,0,HEAD);
    film_bits h={out,0};
    film_put(&h,32,0x64582025);
    film_put(&h,8,0); film_put(&h,2,0); film_put(&h,1,1); film_put(&h,12,HEAD-1);
    film_put(&h,20,(uint32_t)(HEAD+bytes)-1);
    film_put(&h,1,1);
    film_put(&h,2,2); film_put(&h,3,0); film_put(&h,1,0); film_put(&h,3,0); film_put(&h,3,0);
    film_put(&h,1,1); film_put(&h,8,1); film_put(&h,1,0);
    film_put(&h,20,(uint32_t)bytes-1);
    film_put(&h,9,19); film_put(&h,3,0);
    film_put(&h,3,0);
    film_put(&h,5,23); film_put(&h,4,12); film_put(&h,8,(uint32_t)channels-1);
    film_put(&h,1,1); film_put(&h,1,0); if (channels>6) film_put(&h,1,0);
    film_put(&h,1,1); film_put(&h,2,2); film_put(&h,12,(uint32_t)mask);
    film_put(&h,3,0);
    film_put(&h,2,0);
    film_put(&h,2,1);                        // lossless, with nothing beside it
    film_put(&h,20,(uint32_t)bytes-1);
    film_put(&h,1,1); film_put(&h,4,0); film_put(&h,5,0); film_put(&h,1,0); film_put(&h,20,0);
    film_put(&h,3,0);
    memcpy(out+HEAD,body,(size_t)bytes);
    return HEAD+bytes;
}
