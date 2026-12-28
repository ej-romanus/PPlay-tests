// The calls that the app makes. README.md says what each does.
#include "dtsx.h"
#include <libavcodec/avcodec.h>
#include <libavutil/channel_layout.h>
#include <libavutil/log.h>
#include <libavutil/opt.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

enum { OUT=12, FIRST=2, ENOUGH=8, LARGEST=1<<18, TOP=8388607 };

struct smpv_dtsx {
    AVCodecContext *codec;
    AVPacket *packet;
    AVFrame *frame;
    int32_t *samples;
    size_t room;                 // samples of all channels that fit
    int rate, sure;
    int frames, tall;            // so far, and those with height
};

static const enum AVChannel places[OUT]={
    AV_CHAN_FRONT_LEFT,AV_CHAN_FRONT_RIGHT,AV_CHAN_FRONT_CENTER,AV_CHAN_LOW_FREQUENCY,
    AV_CHAN_SIDE_LEFT,AV_CHAN_SIDE_RIGHT,AV_CHAN_BACK_LEFT,AV_CHAN_BACK_RIGHT,
    AV_CHAN_TOP_FRONT_LEFT,AV_CHAN_TOP_FRONT_RIGHT,AV_CHAN_TOP_BACK_LEFT,AV_CHAN_TOP_BACK_RIGHT};
static const int below[4]={0,1,6,7};         // the speaker under each of the last four

void smpv_dtsx_close(smpv_dtsx *d) {
    if (!d) return;
    av_frame_free(&d->frame);
    av_packet_free(&d->packet);
    avcodec_free_context(&d->codec);
    free(d->samples);
    free(d);
}

smpv_dtsx *smpv_dtsx_open(int sure) {
    const AVCodec *codec=avcodec_find_decoder(AV_CODEC_ID_DTS);
    smpv_dtsx *d=codec ? calloc(1,sizeof *d) : NULL;
    if (!d) return NULL;
    // This FFmpeg is only this library's, so mpv's keeps talking.
    av_log_set_level(getenv("DTSX_LOG") ? AV_LOG_VERBOSE : AV_LOG_QUIET);
    d->sure=sure;
    d->codec=avcodec_alloc_context3(codec);
    d->packet=av_packet_alloc();
    d->frame=av_frame_alloc();
    if (d->codec && d->packet && d->frame) {
        d->codec->thread_count=1;
        if (av_opt_set_int(d->codec->priv_data,"x_heights",1,0)>=0 && avcodec_open2(d->codec,codec,NULL)>=0) return d;
    }
    smpv_dtsx_close(d);
    return NULL;
}

int smpv_dtsx_rate(const smpv_dtsx *d) { return d->rate; }

// Players without height hear it from the speaker below, where the encoder put it too. How loud, in 32768ths, goes by
// the kind of DTS:X, and the film doesn't say it. 0 when nobody has measured it, or there was no height yet.
static int fold(const smpv_dtsx *d) {
    int64_t kind=0;
    if (av_opt_get_int(d->codec->priv_data,"x_presentation",0,&kind)<0) return 0;
    switch (kind) {
    case 1: case 0xD1: case 0xD3: return 23170;
    case 0xD0: return 32768;
    default: return 0;
    }
}

static int32_t within(int64_t v) { return (int32_t)(v>TOP ? TOP : v<-TOP-1 ? -TOP-1 : v); }

// In 24 bits.
static int32_t sample(const AVFrame *f,int channel,int i) {
    switch (f->format) {
    case AV_SAMPLE_FMT_S16P: return ((const int16_t *)f->extended_data[channel])[i]*256;
    case AV_SAMPLE_FMT_S32P: return ((const int32_t *)f->extended_data[channel])[i]>>8;
    default: {
        const float v=((const float *)f->extended_data[channel])[i];
        return v>=1 ? TOP : v>-1 ? within(llrintf(v*8388608.f)) : -TOP-1;
    }
    }
}

static void place(const AVFrame *f,int gain,int32_t *out) {
    int from[OUT];
    for (int c=0;c<OUT;c++) from[c]=c<8 || gain ? av_channel_layout_index_from_channel(&f->ch_layout,places[c]) : -1;
    if (f->ch_layout.nb_channels==1) from[2]=0;
    // A single pair behind the listener belongs at the sides, whatever the film calls it.
    if (from[4]<0) { from[4]=from[6]; from[5]=from[7]; from[6]=from[7]=-1; }
    for (int i=0;i<f->nb_samples;i++,out+=OUT) {
        for (int c=0;c<OUT;c++) out[c]=from[c]<0 ? 0 : sample(f,from[c],i);
        if (gain) for (int k=0;k<4;k++) out[below[k]]=within(out[below[k]]-(((int64_t)out[8+k]*gain+16384)>>15));
        for (int c=0;c<OUT;c++) out[c]*=256;
    }
}

int smpv_dtsx_feed(smpv_dtsx *d,const uint8_t *data,int size,const int32_t **samples) {
    if (size<=0 || size>LARGEST || av_new_packet(d->packet,size)<0) return -1;
    memcpy(d->packet->data,data,(size_t)size);
    const int sent=avcodec_send_packet(d->codec,d->packet);
    av_packet_unref(d->packet);
    if (sent<0) return -1;
    int total=0;
    // The next call to receive empties the frame.
    while (avcodec_receive_frame(d->codec,d->frame)>=0) {
        const AVFrame *f=d->frame;
        const int height=av_channel_layout_index_from_channel(&f->ch_layout,AV_CHAN_TOP_FRONT_LEFT)>=0, gain=height ? fold(d) : 0;
        if (f->format!=AV_SAMPLE_FMT_S16P && f->format!=AV_SAMPLE_FMT_S32P && f->format!=AV_SAMPLE_FMT_FLTP) return -1;
        if (f->sample_rate!=48000) return -2;
        d->rate=f->sample_rate;
        d->frames++;
        d->tall+=gain!=0;
        if (!d->sure && !d->tall) {
            if (d->frames>=ENOUGH) return -2;
            continue;
        }
        const size_t so_far=(size_t)total*OUT, more=(size_t)f->nb_samples*OUT;
        if (so_far+more>d->room) {
            int32_t *grown=realloc(d->samples,(so_far+more)*sizeof *grown);
            if (!grown) return -1;
            d->samples=grown;
            d->room=so_far+more;
        }
        // These are built on sound from before a jump, which a new decoder doesn't have, and would crackle.
        if (d->frames<=FIRST) memset(d->samples+so_far,0,more*sizeof *d->samples);
        else place(f,gain,d->samples+so_far);
        total+=f->nb_samples;
    }
    *samples=d->samples;
    return total;
}
