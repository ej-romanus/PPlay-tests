// With a file as argument, a DTS track by itself as ffmpeg -c copy writes it, says what is in it instead.
#include "../dtsx.h"
#include "film.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

enum { OUT=12 };
static int failed;
#define check(what) do { if (!(what)) { failed++; printf("Libraries/DTSX/tests/test.c:%d: %s\n",__LINE__,#what); } } while (0)

static uint8_t packet[FILM_LARGEST];
static const int32_t *out;

// Something else in every channel and packet, quiet enough that nothing overflows.
static int32_t noise(int packet,int channel,int i) {
    uint32_t v=(uint32_t)(packet*FILM_COUNT+i)*2654435761u+(uint32_t)channel*40503u;
    v^=v>>15; v*=2246822519u; v^=v>>13;
    return (int32_t)(v%4000001)-2000000;
}
static int folded(int32_t v) { return (int)(((int64_t)v*23170+16384)>>15); }

// The channels of mask in its order, with the four overhead after them and also in the speakers below.
static int make(int n,int mask,int tall) {
    const int channels=__builtin_popcount((unsigned)mask);
    static int32_t s[FILM_COUNT*OUT];
    for (int i=0;i<FILM_COUNT;i++) {
        int32_t *v=s+i*(channels+(tall ? 4 : 0));
        for (int c=0;c<channels+(tall ? 4 : 0);c++) v[c]=noise(n,c,i);
        if (tall) { v[1]+=folded(v[8]); v[2]+=folded(v[9]); v[6]+=folded(v[10]); v[7]+=folded(v[11]); }
    }
    return film_packet(packet,mask,tall,s);
}
// Whether each place has the noise of the channel that belongs there, or nothing for -1.
static int same(int n,const int *channel) {
    int most=0;
    for (int i=0;i<FILM_COUNT;i++) for (int c=0;c<OUT;c++) {
        const int off=abs(out[i*OUT+c]/256-(channel[c]<0 ? 0 : noise(n,channel[c],i)));
        if (off>most) most=off;
    }
    return most<=1;
}
static int silent(void) { for (int i=0;i<FILM_COUNT*OUT;i++) if (out[i]) return 0; return 1; }

// Ls Rs are at the sides, and Lsr Rsr behind.
enum { SIDES=0x1BF };                        // C L R Ls Rs LFE Lsr Rsr
static const int tall_from[OUT]={1,2,0,5,3,4,6,7,8,9,10,11}, flat_from[OUT]={1,2,0,5,3,4,6,7,-1,-1,-1,-1}, five_from[OUT]={1,2,0,5,3,4,-1,-1,-1,-1,-1,-1};

static void with_height(void) {
    smpv_dtsx *d=smpv_dtsx_open(0);
    for (int n=0;n<20;n++) {
        const int size=make(n,SIDES,1);
        check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT);
        check(n<2 ? silent() : same(n,tall_from));
    }
    check(smpv_dtsx_rate(d)==48000);
    // A scene without it, and a packet that doesn't arrive whole.
    int size=make(20,SIDES,0);
    check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT && same(20,flat_from));
    size=make(21,SIDES,1);
    check(smpv_dtsx_feed(d,packet,size/2,&out)<=0);
    size=make(22,SIDES,1);
    check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT && same(22,tall_from));
    smpv_dtsx_close(d);
}

static void without(void) {
    smpv_dtsx *d=smpv_dtsx_open(0);
    int got=0,n=0;
    for (;n<100 && !got;n++) got=smpv_dtsx_feed(d,packet,make(n,SIDES,0),&out);
    check(got==-2 && n==8);
    smpv_dtsx_close(d);
    // Known to have height elsewhere, so the rest plays as it is.
    d=smpv_dtsx_open(1);
    for (n=0;n<20;n++) {
        const int five=n>=10, size=make(n,five ? 0x3F : SIDES,0);
        check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT);
        check(n<2 ? silent() : same(n,five ? five_from : flat_from));
    }
    smpv_dtsx_close(d);
}

static void loud(void) {
    static int32_t s[FILM_COUNT*OUT];
    for (int i=0;i<FILM_COUNT;i++) { s[i*OUT+1]=-8388608; s[i*OUT+8]=8388607; s[i*OUT+2]=8388607; s[i*OUT+9]=-8388608; }
    const int size=film_packet(packet,SIDES,1,s);
    smpv_dtsx *d=smpv_dtsx_open(1);
    for (int n=0;n<4;n++) check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT);
    check(out[0]==INT32_MIN && out[1]==8388607*256 && out[8]==8388607*256 && out[9]==INT32_MIN);
    smpv_dtsx_close(d);
}

static void damaged(void) {
    smpv_dtsx *d=smpv_dtsx_open(1);
    static uint8_t zero[FILM_LARGEST];
    check(smpv_dtsx_feed(d,zero,0,&out)==-1);
    check(smpv_dtsx_feed(d,zero,4,&out)==-1);
    check(smpv_dtsx_feed(d,zero,1000,&out)==-1);
    check(smpv_dtsx_feed(d,zero,1<<30,&out)==-1);
    srand(1);
    for (int n=0;n<3000;n++) {
        const int size=make(n%7,SIDES,1);
        for (int k=rand()%20;k>=0;k--) packet[rand()%(k%2 ? size : 400)]=(uint8_t)rand();
        const int got=smpv_dtsx_feed(d,packet,rand()%4 ? size : 1+rand()%size,&out);
        check(got>=-2 && got<=65536);
    }
    for (int n=0;n<3;n++) { const int size=make(n,SIDES,1); check(smpv_dtsx_feed(d,packet,size,&out)==FILM_COUNT); check(!n || same(n,tall_from)); }
    smpv_dtsx_close(d);
    smpv_dtsx_close(NULL);
}

static int look(const char *path) {
    FILE *f=fopen(path,"rb");
    if (!f) { perror(path); return 1; }
    fseek(f,0,SEEK_END);
    const long size=ftell(f);
    rewind(f);
    uint8_t *data=malloc((size_t)size+4);
    const int whole=fread(data,1,(size_t)size,f)==(size_t)size;
    fclose(f);
    if (!whole) return 1;
    // A packet starts with the older DTS where there is any.
    const uint32_t old=0x7FFE8001, hd=0x64582025;
#define word(at) ((uint32_t)data[at]<<24|(uint32_t)data[(at)+1]<<16|(uint32_t)data[(at)+2]<<8|data[(at)+3])
    const uint32_t first=word(0)==old ? old : hd;
    smpv_dtsx *d=smpv_dtsx_open(0);
    double power[OUT]={0};
    long frames=0,packets=0,bad=0;
    int got=0;
    for (long at=0,next;at<size && got!=-2;at=next) {
        for (next=at+4;next+4<=size && !(word(next)==first && next%4==0);next++);
        if (next+4>size) next=size;
        got=smpv_dtsx_feed(d,data+at,(int)(next-at),&out);
        packets++; bad+=got<0;
        for (int i=0;i<got;i++) for (int c=0;c<OUT;c++) { const double v=out[i*OUT+c]/2147483648.; power[c]+=v*v; }
        if (got>0) frames+=got;
    }
    if (got==-2) printf("no height\n");
    else {
        static const char *names[OUT]={"L","R","C","LFE","Ls","Rs","Lb","Rb","Ltf","Rtf","Ltr","Rtr"};
        printf("%ld packets, %ld damaged, %.1f s\n",packets,bad,frames/48000.);
        for (int c=0;c<OUT;c++) printf("%4s %6.1f dB\n",names[c],10*log10(power[c]/(frames ? frames : 1)+1e-15));
    }
    smpv_dtsx_close(d);
    free(data);
    return 0;
}

int main(int count,char **args) {
    if (count>1) return look(args[1]);
    with_height(); without(); loud(); damaged();
    if (!failed) printf("DTSX: all passed\n");
    return failed!=0;
}
