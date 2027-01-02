#include "MediaBridge.h"
#include "SpokenStyles.h"
#include <ass/ass.h>
#include <errno.h>
#include <iconv.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/bprint.h>
#include <libavutil/channel_layout.h>
#include <libavutil/mem.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>

// ---- Sound ----

struct smpv_sound {
    AVCodecContext *codec;
    AVPacket *packet;
    AVFrame *frame;
    SwrContext *convert;
    AVChannelLayout from,to;
    enum AVSampleFormat format;
    int32_t *samples;
    int room,rate,bits,source;                 // source: the rate of the decoded sound
};

// "A_FF/" and FFmpeg's own name for it is what FilmSource calls sound that MKVs have no name for.
static enum AVCodecID sound_codec(const char *name,int bits) {
    if (!strncmp(name,"A_FF/",5)) {
        const AVCodecDescriptor *about=avcodec_descriptor_get_by_name(name+5);
        return about ? about->id : AV_CODEC_ID_NONE;
    }
    static const struct { const char *name; enum AVCodecID id; } known[]={
        {"A_TRUEHD",AV_CODEC_ID_TRUEHD},{"A_MLP",AV_CODEC_ID_MLP},{"A_DTS",AV_CODEC_ID_DTS},{"A_OPUS",AV_CODEC_ID_OPUS},
        {"A_VORBIS",AV_CODEC_ID_VORBIS},{"A_FLAC",AV_CODEC_ID_FLAC},{"A_ALAC",AV_CODEC_ID_ALAC},{"A_AAC",AV_CODEC_ID_AAC},
        {"A_EAC3",AV_CODEC_ID_EAC3},{"A_AC3",AV_CODEC_ID_AC3},{"A_MPEG/L3",AV_CODEC_ID_MP3},{"A_MPEG/L2",AV_CODEC_ID_MP2},
        {"A_MPEG/L1",AV_CODEC_ID_MP1},{"A_WAVPACK4",AV_CODEC_ID_WAVPACK},{"A_TTA1",AV_CODEC_ID_TTA}};
    if (!strcmp(name,"A_PCM/INT/LIT")) return bits==8 ? AV_CODEC_ID_PCM_U8 : bits==16 ? AV_CODEC_ID_PCM_S16LE : bits==24 ? AV_CODEC_ID_PCM_S24LE : bits==32 ? AV_CODEC_ID_PCM_S32LE : AV_CODEC_ID_NONE;
    if (!strcmp(name,"A_PCM/INT/BIG")) return bits==16 ? AV_CODEC_ID_PCM_S16BE : bits==24 ? AV_CODEC_ID_PCM_S24BE : bits==32 ? AV_CODEC_ID_PCM_S32BE : AV_CODEC_ID_NONE;
    if (!strcmp(name,"A_PCM/FLOAT/IEEE")) return bits==64 ? AV_CODEC_ID_PCM_F64LE : AV_CODEC_ID_PCM_F32LE;
    for (size_t i=0;i<sizeof known/sizeof *known;i++) {
        const size_t n=strlen(known[i].name);
        if (!strncmp(name,known[i].name,n) && (!name[n] || name[n]=='/')) return known[i].id;
    }
    return AV_CODEC_ID_NONE;
}

// Which speakers a FLAC has, if it isn't the usual ones for so many. A comment at its start says so.
static uint64_t flac_speakers(const uint8_t *priv,int size) {
    static const char name[]="WAVEFORMATEXTENSIBLE_CHANNEL_MASK=";
    const int n=(int)sizeof name-1;
    for (int i=0;priv && i+n<size;i++) if (!strncasecmp((const char *)priv+i,name,(size_t)n)) {
        char number[20]={0};
        memcpy(number,priv+i+n,(size_t)FFMIN(size-i-n,(int)sizeof number-1));
        return strtoull(number,NULL,0);
    }
    return 0;
}

static unsigned low16(const uint8_t *p) { return (unsigned)p[1]<<8|p[0]; }
static void put_low32(uint8_t *to,uint32_t v) { for (int i=0;i<4;i++) to[i]=(uint8_t)(v>>8*i); }
// Windows' own number for it, which old films have instead of a name of Matroska's.
static enum AVCodecID windows_codec(const uint8_t *priv,int size,int bits) {
    unsigned tag=low16(priv);
    if (tag==0xFFFE && size>=26) tag=low16(priv+24);
    if (tag==1) return sound_codec("A_PCM/INT/LIT",bits);
    if (tag==3) return sound_codec("A_PCM/FLOAT/IEEE",bits);
    const struct AVCodecTag *const known[]={avformat_get_riff_audio_tags(),NULL};
    return av_codec_get_id(known,tag);
}
// The names of the speakers in FilmSource's order, if the file says them.
static int named_speakers(AVChannelLayout *to,const uint8_t *places,int count) {
    if (av_channel_layout_custom_init(to,count)<0) return -1;
    for (int i=0;i<count;i++) to->u.map[i].id=(enum AVChannel)places[i];
    return av_channel_layout_retype(to,0,AV_CHANNEL_LAYOUT_RETYPE_FLAG_CANONICAL);
}

smpv_sound *smpv_sound_open(const char *name,const uint8_t *priv,int size,int rate,int channels,int bits) {
    const int windows=!strcmp(name,"A_MS/ACM") && priv && size>=16;
    if (windows && low16(priv+14)) bits=(int)low16(priv+14);        // the MKV needn't say it again
    const AVCodec *codec=avcodec_find_decoder(windows ? windows_codec(priv,size,bits) : sound_codec(name,bits));
    if (!codec) return NULL;
    smpv_sound *s=calloc(1,sizeof *s);
    if (!s) return NULL;
    s->packet=av_packet_alloc();
    s->frame=av_frame_alloc();
    s->codec=avcodec_alloc_context3(codec);
    if (!s->packet || !s->frame || !s->codec) goto fail;
    s->codec->thread_count=1;
    s->codec->sample_rate=rate;
    s->codec->bits_per_coded_sample=bits;
    s->codec->flags2|=AV_CODEC_FLAG2_SKIP_MANUAL;     // the file says where sound begins
    // Of three, FFmpeg takes the last for the bass, and the voices would be there. In films it is the middle.
    uint64_t speakers=channels==3 ? AV_CH_LAYOUT_SURROUND : 0;
    if (codec->id==AV_CODEC_ID_FLAC) {
        const uint64_t said=flac_speakers(priv,size);
        if (said && av_popcount64(said)==channels) speakers=said; else if (channels==4) speakers=AV_CH_LAYOUT_QUAD;
    }
    if (speakers) av_channel_layout_from_mask(&s->codec->ch_layout,speakers);
    else if (channels>0) av_channel_layout_default(&s->codec->ch_layout,channels);
    if (!strncmp(name,"A_FF/",5) && size>=9 && priv && size>=9+priv[8]) {
        s->codec->block_align=(int)((uint32_t)priv[0]<<24|(uint32_t)priv[1]<<16|(uint32_t)priv[2]<<8|priv[3]);
        s->codec->bit_rate=(uint32_t)priv[4]<<24|(uint32_t)priv[5]<<16|(uint32_t)priv[6]<<8|priv[7];
        const int places=priv[8];
        AVChannelLayout said={0};
        if (places && places==channels && named_speakers(&said,priv+9,places)>=0) av_channel_layout_copy(&s->codec->ch_layout,&said);
        av_channel_layout_uninit(&said);
        priv+=9+places; size-=9+places;
    }
    if (windows) {
        s->codec->block_align=(int)low16(priv+12);
        s->codec->bit_rate=8*((int64_t)low16(priv+10)<<16|low16(priv+8));
        const int skip=FFMIN(size,18);
        priv+=skip; size-=skip;
    }
    // What an MKV leaves out of these two, as FFmpeg's own reader puts it back.
    uint8_t head[22]={0};
    int before=0;
    if (!strcmp(name,"A_ALAC") && priv && size>=24 && memcmp(priv+4,"alac",4)) {
        before=12;
        head[2]=(uint8_t)((size+before)>>8); head[3]=(uint8_t)(size+before);
        memcpy(head+4,"alac",4);
    } else if (!strncmp(name,"A_TTA1",6) && size<22) {
        before=22; size=0;
        memcpy(head,"TTA1\1",5); head[6]=(uint8_t)channels; head[8]=(uint8_t)bits;
        put_low32(head+10,(uint32_t)rate); put_low32(head+14,INT_MAX);      // how many samples there are, which is only told for the last ones
    }
    if (!priv) size=0;
    if (size+before>0) {
        s->codec->extradata=av_mallocz((size_t)(size+before)+AV_INPUT_BUFFER_PADDING_SIZE);
        if (!s->codec->extradata) goto fail;
        memcpy(s->codec->extradata,head,(size_t)before);
        if (size>0) memcpy(s->codec->extradata+before,priv,(size_t)size);
        s->codec->extradata_size=size+before;
    }
    if (avcodec_open2(s->codec,codec,NULL)<0) goto fail;
    s->format=AV_SAMPLE_FMT_NONE;
    return s;
fail:
    smpv_sound_close(s);
    return NULL;
}

// Side and back are the same speakers unless there are both.
static uint64_t usual_names(uint64_t mask) {
    if ((mask&(AV_CH_SIDE_LEFT|AV_CH_SIDE_RIGHT)) && !(mask&(AV_CH_BACK_LEFT|AV_CH_BACK_RIGHT|AV_CH_BACK_CENTER)))
        mask=(mask&~(uint64_t)(AV_CH_SIDE_LEFT|AV_CH_SIDE_RIGHT))|AV_CH_BACK_LEFT|AV_CH_BACK_RIGHT;
    return mask;
}
// The arrangements FLAC has a place for. Anything else goes into the next larger one, with silence in the rest.
static void usual_layout(const AVChannelLayout *from,AVChannelLayout *to) {
    static const uint64_t usual[]={AV_CH_LAYOUT_MONO,AV_CH_LAYOUT_STEREO,AV_CH_LAYOUT_SURROUND,AV_CH_LAYOUT_QUAD,AV_CH_LAYOUT_5POINT0_BACK,
        AV_CH_LAYOUT_5POINT1_BACK,AV_CH_LAYOUT_6POINT1,AV_CH_LAYOUT_7POINT1};
    uint64_t mask=from->order==AV_CHANNEL_ORDER_NATIVE || from->order==AV_CHANNEL_ORDER_CUSTOM ? av_channel_layout_subset(from,~(uint64_t)0) : 0;
    if (!mask) {
        av_channel_layout_from_mask(to,usual[FFMIN(FFMAX(from->nb_channels,1),8)-1]);
        return;
    }
    mask=usual_names(mask);
    for (int i=0;i<8;i++) if (!(mask&~usual[i])) { av_channel_layout_from_mask(to,usual[i]); return; }
    av_channel_layout_from_mask(to,AV_CH_LAYOUT_7POINT1);
}

static int sound_setup(smpv_sound *s) {
    const AVFrame *f=s->frame;
    if (s->convert && s->format==f->format && s->source==f->sample_rate && !av_channel_layout_compare(&s->from,&f->ch_layout)) return 0;
    swr_free(&s->convert);
    av_channel_layout_uninit(&s->from);
    av_channel_layout_copy(&s->from,&f->ch_layout);
    // What the first packet has is what the file was announced with.
    if (!s->to.nb_channels) {
        usual_layout(&f->ch_layout,&s->to);
        s->rate=f->sample_rate;
    }
    if (!s->bits) {
        const int raw=s->codec->bits_per_raw_sample, width=av_get_bytes_per_sample(f->format)*8;
        s->bits=(raw ?: width)<=16 && av_get_packed_sample_fmt(f->format)!=AV_SAMPLE_FMT_FLT ? 16 : 24;
    }
    s->format=f->format; s->source=f->sample_rate;
    AVChannelLayout from={0};
    av_channel_layout_copy(&from,&f->ch_layout);
    if (from.order==AV_CHANNEL_ORDER_UNSPEC) { av_channel_layout_uninit(&from); usual_layout(&f->ch_layout,&from); }
    // The same speakers under their other name, so nothing gets mixed.
    if (from.order==AV_CHANNEL_ORDER_NATIVE && usual_names(from.u.mask)==s->to.u.mask) { av_channel_layout_uninit(&from); av_channel_layout_copy(&from,&s->to); }
    int bad=swr_alloc_set_opts2(&s->convert,&s->to,AV_SAMPLE_FMT_S32,s->rate,&from,f->format,f->sample_rate,0,NULL);
    av_channel_layout_uninit(&from);
    if (bad>=0) bad=swr_init(s->convert);
    if (bad<0) swr_free(&s->convert);
    return bad;
}

int smpv_sound_decode(smpv_sound *s,const uint8_t *data,int size,const int32_t **samples) {
    int total=0;
    if (av_new_packet(s->packet,size)<0) return -1;
    memcpy(s->packet->data,data,(size_t)size);
    int sent=avcodec_send_packet(s->codec,s->packet);
    av_packet_unref(s->packet);
    if (sent<0 && sent!=AVERROR(EAGAIN)) return -1;
    while (avcodec_receive_frame(s->codec,s->frame)>=0) {
        if (s->frame->nb_samples>0 && s->frame->ch_layout.nb_channels>0 && sound_setup(s)>=0) {
            const int most=swr_get_out_samples(s->convert,s->frame->nb_samples), channels=s->to.nb_channels;
            if (total+most>s->room) {
                int32_t *more=realloc(s->samples,(size_t)(total+most)*(size_t)channels*4);
                if (!more) { av_frame_unref(s->frame); return -1; }
                s->samples=more; s->room=total+most;
            }
            uint8_t *out[1]={(uint8_t *)(s->samples+(size_t)total*(size_t)channels)};
            const int got=swr_convert(s->convert,out,most,(const uint8_t **)s->frame->extended_data,s->frame->nb_samples);
            if (got>0) total+=got;
        }
        av_frame_unref(s->frame);
    }
    *samples=s->samples;
    return total;
}
void smpv_sound_want(smpv_sound *s,int rate,int channels) {
    AVChannelLayout plain={0};
    av_channel_layout_default(&plain,channels);
    plain.order=AV_CHANNEL_ORDER_UNSPEC;
    av_channel_layout_uninit(&s->to);
    usual_layout(&plain,&s->to);
    s->rate=rate;
}
int smpv_sound_rate(const smpv_sound *s) { return s->rate; }
int smpv_sound_channels(const smpv_sound *s) { return s->to.nb_channels; }
int smpv_sound_bits(const smpv_sound *s) { return s->bits; }
void smpv_sound_close(smpv_sound *s) {
    if (!s) return;
    swr_free(&s->convert);
    av_channel_layout_uninit(&s->from); av_channel_layout_uninit(&s->to);
    av_frame_free(&s->frame); av_packet_free(&s->packet);
    avcodec_free_context(&s->codec);
    free(s->samples);
    free(s);
}

struct smpv_flac { AVCodecContext *codec; AVFrame *frame; AVPacket *packet; int channels,block; };

smpv_flac *smpv_flac_open(int rate,int channels,int bits,int block) {
    const AVCodec *codec=avcodec_find_encoder(AV_CODEC_ID_FLAC);
    smpv_flac *f=codec ? calloc(1,sizeof *f) : NULL;
    if (!f) return NULL;
    f->channels=channels; f->block=block;
    f->codec=avcodec_alloc_context3(codec); f->frame=av_frame_alloc(); f->packet=av_packet_alloc();
    if (!f->codec || !f->frame || !f->packet) goto fail;
    AVChannelLayout plain={0};
    av_channel_layout_default(&plain,channels);
    plain.order=AV_CHANNEL_ORDER_UNSPEC;       // or three become 5.1 and four 6.1, with everything in the wrong place
    usual_layout(&plain,&f->codec->ch_layout);
    av_channel_layout_uninit(&plain);
    f->codec->sample_rate=rate;
    f->codec->sample_fmt=bits>16 ? AV_SAMPLE_FMT_S32 : AV_SAMPLE_FMT_S16;
    f->codec->bits_per_raw_sample=bits>16 ? 24 : 16;
    f->codec->compression_level=1;             // it only travels inside the phone
    f->codec->frame_size=block;
    f->codec->thread_count=1;
    if (avcodec_open2(f->codec,codec,NULL)<0 || f->codec->extradata_size<34) goto fail;
    f->frame->format=f->codec->sample_fmt; f->frame->nb_samples=block; f->frame->sample_rate=rate;
    av_channel_layout_copy(&f->frame->ch_layout,&f->codec->ch_layout);
    if (av_frame_get_buffer(f->frame,0)<0) goto fail;
    return f;
fail:
    smpv_flac_close(f);
    return NULL;
}
const uint8_t *smpv_flac_info(const smpv_flac *f) { return f->codec->extradata; }
int smpv_flac_encode(smpv_flac *f,const int32_t *samples,const uint8_t **data) {
    if (av_frame_make_writable(f->frame)<0) return -1;
    const size_t count=(size_t)f->block*(size_t)f->channels;
    if (f->codec->sample_fmt==AV_SAMPLE_FMT_S16) {
        int16_t *out=(int16_t *)f->frame->data[0];
        for (size_t i=0;i<count;i++) out[i]=(int16_t)(samples[i]>>16);
    } else memcpy(f->frame->data[0],samples,count*4);
    av_packet_unref(f->packet);
    if (avcodec_send_frame(f->codec,f->frame)<0 || avcodec_receive_packet(f->codec,f->packet)<0) return -1;
    *data=f->packet->data;
    return f->packet->size;
}
void smpv_flac_close(smpv_flac *f) {
    if (!f) return;
    av_frame_free(&f->frame); av_packet_free(&f->packet);
    avcodec_free_context(&f->codec);
    free(f);
}

struct smpv_aac { AVCodecContext *codec; AVFrame *frame; AVPacket *packet; int channels; };

smpv_aac *smpv_aac_open(int rate,int channels) {
    // By its name, because the system's own encoder has the same number.
    const AVCodec *codec=channels==1 || channels==2 ? avcodec_find_encoder_by_name("aac") : NULL;
    smpv_aac *a=codec ? calloc(1,sizeof *a) : NULL;
    if (!a) return NULL;
    a->channels=channels;
    a->codec=avcodec_alloc_context3(codec); a->frame=av_frame_alloc(); a->packet=av_packet_alloc();
    if (!a->codec || !a->frame || !a->packet) goto fail;
    av_channel_layout_from_mask(&a->codec->ch_layout,AV_CH_LAYOUT_STEREO);
    a->codec->sample_rate=rate; a->codec->sample_fmt=AV_SAMPLE_FMT_FLTP;
    a->codec->time_base=(AVRational){1,rate};
    a->codec->bit_rate=256000;
    a->codec->flags|=AV_CODEC_FLAG_GLOBAL_HEADER;
    a->codec->thread_count=1;
    // Shaping the noise in time now and then makes a click twice as loud. Short blocks keep it near the click as well.
    av_opt_set(a->codec->priv_data,"aac_tns","0",0);
    if (avcodec_open2(a->codec,codec,NULL)<0 || a->codec->extradata_size<2 || a->codec->frame_size!=1024) goto fail;
    a->frame->format=AV_SAMPLE_FMT_FLTP; a->frame->nb_samples=1024; a->frame->sample_rate=rate;
    av_channel_layout_copy(&a->frame->ch_layout,&a->codec->ch_layout);
    if (av_frame_get_buffer(a->frame,0)<0) goto fail;
    return a;
fail:
    smpv_aac_close(a);
    return NULL;
}
int smpv_aac_setup(const smpv_aac *a,const uint8_t **data) { *data=a->codec->extradata; return a->codec->extradata_size; }
int smpv_aac_encode(smpv_aac *a,const int32_t *samples,int64_t *at,const uint8_t **data) {
    if (av_frame_make_writable(a->frame)<0) return -1;
    for (int side=0;side<2;side++) {
        float *out=(float *)a->frame->data[side];
        const int32_t *in=samples+(a->channels>1 ? side : 0);
        for (int i=0;i<1024;i++) out[i]=(float)in[i*a->channels]/2147483648.f;
    }
    a->frame->pts=*at;
    av_packet_unref(a->packet);
    if (avcodec_send_frame(a->codec,a->frame)<0) return -1;
    const int got=avcodec_receive_packet(a->codec,a->packet);
    if (got==AVERROR(EAGAIN)) return 0;
    if (got<0) return -1;
    *at=a->packet->pts; *data=a->packet->data;
    return a->packet->size;
}
void smpv_aac_close(smpv_aac *a) {
    if (!a) return;
    av_frame_free(&a->frame); av_packet_free(&a->packet);
    avcodec_free_context(&a->codec);
    free(a);
}

// ---- Subtitles ----

struct picture { double x,y,w,h; int width,height; uint8_t *data; };
struct packet { int64_t start,duration; int size; uint8_t *data; };

struct smpv_subs {
    int kind,plain;
    int quiet;                                 // without what is only for those who can't hear it
    int headed;                                // each line starts with its name and its settings, on lines of their own
    AVCodecContext *codec;
    ASS_Library *library;
    ASS_Renderer *renderer;
    ASS_Track *track, *said;     // said: every line, when they are joined for showing
    uint64_t which;
    smpv_look look;
    char *font,*family;
    int w,h,top,bottom,left,right,video_w,video_h;
    int fresh;                                 // something other than the time changed
    int bare;                                  // there were no lines last time
    int fonts_added;
    int moved;                                 // what the margins of styled text got, to the right
    // Styles for speech get a second one with the viewer's look, and the lines go from one to the other.
    int styles,*dressed;                       // how many the file has, and for each of them the second one or -1
    int dresses,looked;                        // whether they are in use, and how many lines were looked at
    char odd[4096]; int odds;                  // lines that aren't UTF-8, to tell from them together which letters the film has
    uint8_t *canvas; size_t canvas_size;
    // Lines that go where the viewer wants them are drawn by themselves, and what has a place of its own stays there.
    struct part { uint8_t *canvas; size_t size; uint64_t print,inside; smpv_rect rect; } parts[2];
    struct fit { uint64_t which; double wide,small; int joined; } fit;   // how the lines of the moment fit in
    // Pictures are decoded when they are due. They can build on the ones before.
    struct packet *packets; int count,room; size_t held;
    int shown,shown_count;                     // the packet on screen, or -1
    int64_t until;
    struct picture *pictures; int picture_count;
    int drawn;                                 // rectangles last time
};

static void quiet(int level,const char *format,va_list args,void *data) { (void)level; (void)format; (void)args; (void)data; }

static enum AVCodecID text_codec(const char *name,int *kind) {
    static const struct { const char *name; enum AVCodecID id; int kind; } known[]={
        {"S_TEXT/ASS",AV_CODEC_ID_ASS,SMPV_STYLED},{"S_TEXT/SSA",AV_CODEC_ID_ASS,SMPV_STYLED},{"S_ASS",AV_CODEC_ID_ASS,SMPV_STYLED},{"S_SSA",AV_CODEC_ID_ASS,SMPV_STYLED},
        {"S_TEXT/UTF8",AV_CODEC_ID_SUBRIP,SMPV_PLAIN},{"S_TEXT/ASCII",AV_CODEC_ID_SUBRIP,SMPV_PLAIN},{"S_TEXT/WEBVTT",AV_CODEC_ID_WEBVTT,SMPV_PLAIN},
        {"D_WEBVTT/SUBTITLES",AV_CODEC_ID_WEBVTT,SMPV_PLAIN},
        {"S_HDMV/PGS",AV_CODEC_ID_HDMV_PGS_SUBTITLE,SMPV_PICTURES},{"S_VOBSUB",AV_CODEC_ID_DVD_SUBTITLE,SMPV_PICTURES},{"S_DVBSUB",AV_CODEC_ID_DVB_SUBTITLE,SMPV_PICTURES}};
    for (size_t i=0;i<sizeof known/sizeof *known;i++) if (!strcmp(name,known[i].name)) { *kind=known[i].kind; return known[i].id; }
    return AV_CODEC_ID_NONE;
}

static const char kPlainHeader[]="[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\n"
    "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
    "Style: Default,Arial,16,&Hffffff,&Hffffff,&H0,&H0,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n\n[Events]\n"
    "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

static smpv_subs *subs_start(enum AVCodecID id,int kind,const uint8_t *priv,int size,int plain,const char *fonts,const char *family) {
    smpv_subs *s=calloc(1,sizeof *s);
    if (!s) return NULL;
    s->quiet=plain&2; plain&=1;
    s->kind=kind; s->plain=plain || kind==SMPV_PLAIN; s->shown=-1; s->fresh=1;
    s->look=(smpv_look){.font_size=38,.scale=1,.border=1.65,.color=0xFFFFFFFF,.border_color=0xFF,.back_color=0xFF,.border_style=1,.align_y=1,.margin_x=19,.margin_y=34,.pos=100,.gain=1};
    const AVCodec *codec=avcodec_find_decoder(id);
    if (codec && (s->codec=avcodec_alloc_context3(codec))) {
        if (size>0 && priv && (s->codec->extradata=av_mallocz((size_t)size+AV_INPUT_BUFFER_PADDING_SIZE))) {
            memcpy(s->codec->extradata,priv,(size_t)size);
            s->codec->extradata_size=size;
        }
        s->codec->pkt_timebase=s->codec->time_base=(AVRational){1,1000};
        if (avcodec_open2(s->codec,codec,NULL)<0) avcodec_free_context(&s->codec);
    }
    if (!s->codec) goto fail;
    if (kind==SMPV_PICTURES) return s;
    s->family=strdup(family ?: "sans-serif");
    if (!(s->library=ass_library_init())) goto fail;
    ass_set_message_cb(s->library,quiet,NULL);
    ass_set_extract_fonts(s->library,1);
    if (fonts) ass_set_fonts_dir(s->library,fonts);
    if (!(s->renderer=ass_renderer_init(s->library)) || !(s->track=ass_new_track(s->library))) goto fail;
    s->track->track_type=TRACK_TYPE_ASS;
    if (s->plain) ass_process_codec_private(s->track,kPlainHeader,sizeof kPlainHeader-1);
    else if (s->codec->subtitle_header) ass_process_codec_private(s->track,(const char *)s->codec->subtitle_header,s->codec->subtitle_header_size);
    if (!s->track->n_styles) ass_process_codec_private(s->track,kPlainHeader,sizeof kPlainHeader-1);
    if (plain && kind==SMPV_STYLED) {
        if (!(s->said=ass_new_track(s->library))) goto fail;
        s->said->track_type=TRACK_TYPE_ASS;
        ass_process_codec_private(s->said,kPlainHeader,sizeof kPlainHeader-1);
    }
    ass_set_shaper(s->renderer,ASS_SHAPING_COMPLEX);
    ass_set_hinting(s->renderer,ASS_HINTING_NONE);
    ass_set_fonts(s->renderer,NULL,s->family,ASS_FONTPROVIDER_AUTODETECT,NULL,1);
    return s;
fail:
    smpv_subs_close(s);
    return NULL;
}

smpv_subs *smpv_subs_open(const char *name,const uint8_t *priv,int size,int plain,const char *fonts,const char *family) {
    int kind=0;
    enum AVCodecID id=text_codec(name,&kind);
    smpv_subs *s=id==AV_CODEC_ID_NONE ? NULL : subs_start(id,kind,priv,size,plain,fonts,family);
    if (s) s->headed=!strncmp(name,"D_WEBVTT/",9);
    return s;
}
int smpv_subs_kind(const smpv_subs *s) { return s->kind; }

void smpv_subs_font(smpv_subs *s,const char *name,const uint8_t *data,int size) {
    if (!s->library || size<=0) return;
    ass_add_font(s->library,name,(const char *)data,size);
    s->fonts_added=s->fresh=1;
}
void smpv_subs_look(smpv_subs *s,const smpv_look *look) {
    char *font=look->font && *look->font ? strdup(look->font) : NULL;
    free(s->font);
    s->font=font;
    if (s->look.gain!=look->gain || s->look.gray!=look->gray) s->shown=-1;   // pictures are stored in their final colours
    s->look=*look;
    s->look.font=font;
    s->fresh=1;
}
void smpv_subs_frame(smpv_subs *s,int w,int h,int top,int bottom,int left,int right,int video_w,int video_h) {
    if (s->w==w && s->h==h && s->top==top && s->bottom==bottom && s->left==left && s->right==right && s->video_w==video_w && s->video_h==video_h) return;
    s->w=w; s->h=h; s->top=top; s->bottom=bottom; s->left=left; s->right=right; s->video_w=video_w; s->video_h=video_h;
    s->fresh=1;
}

// Everything but the words of one line, "order,layer,style,name,left,right,vertical,effect,text".
static char *only_words(const char *line) {
    const char *text=line;
    for (int i=0;i<8;i++) { text=strchr(text,','); if (!text) return NULL; text++; }
    const size_t n=strlen(text);
    char *out=malloc(n+64), *to;
    if (!out) return NULL;
    to=out+snprintf(out,48,"%d,0,Default,,0,0,0,,",atoi(line));
    int words=0;
    for (const char *p=text;*p;p++) {
        if (*p=='{') {
            const char *end=strchr(p,'}');
            if (end) {
                for (const char *q=p;q+2<end;q++) if (q[0]=='\\' && q[1]=='p' && q[2]>='1' && q[2]<='9') { free(out); return NULL; }   // a drawing
                p=end; continue;
            }
        }
        *to++=*p; words|=*p>' ';
    }
    *to=0;
    if (words) return out;
    free(out);
    return NULL;
}

// ---- Only what is said ----
// The letter at the beginning of a text, and how many bytes it takes.
static int letter_at(const char *text,int *size) {
    const uint8_t *p=(const uint8_t *)text;
    const int more=*p<0x80 ? 0 : *p>>5==6 ? 1 : *p>>4==14 ? 2 : *p>>3==30 ? 3 : 0;
    int letter=more ? *p&(0x3F>>more) : *p;
    *size=1;
    for (;*size<=more && p[*size]>>6==2;++*size) letter=letter<<6|(p[*size]&0x3F);
    return letter;
}
static int is_capital(int letter) {
    return (letter>='A' && letter<='Z') || (letter>=0xC0 && letter<=0xDE && letter!=0xD7) || (letter>=0x100 && letter<0x180 && !(letter&1))
        || (letter>=0x386 && letter<=0x3AB && letter!=0x390) || (letter>=0x400 && letter<=0x42F);
}
// Neither a letter nor a digit, in any language.
static int is_sign(int letter) {
    return letter<'0' || (letter>'9' && letter<'A') || (letter>'Z' && letter<'a') || (letter>'z' && letter<0xC0)
        || (letter>=0x2000 && letter<0x2070) || (letter>=0x2669 && letter<=0x266C) || (letter>=0x3000 && letter<=0x3003);
}
static int is_dash(int letter) { return letter=='-' || (letter>=0x2010 && letter<=0x2015); }

// Takes out of a line what is only for those who can't hear it: "[door creaks]", "(sighs)", "ANNA:", and signs for music without words.
// What stands in {} stays. Returns whether there is anything left.
static int only_said(char *text) {
    const int n=(int)strlen(text);
    enum { SHOWN,TAG,BREAK,GONE };
    char *is=calloc((size_t)n+1,1);
    if (!is) return 1;
    for (int i=0;i<n;i++) {
        if (text[i]=='\\' && text[i+1]) {
            if (text[i+1]=='N' || text[i+1]=='n') is[i]=is[i+1]=BREAK;
            i++;
        } else if (text[i]=='{') {
            const char *end=strchr(text+i,'}');
            if (end) { const int to=(int)(end-text); memset(is+i,TAG,(size_t)(to-i+1)); i=to; }
        }
    }
    int changed=0;
    for (int i=0;i<n;i++) if (is[i]==SHOWN) {
        // Japanese has wide ones.
        int size=1, step=1;
        const int open=letter_at(text+i,&size), close=open=='[' ? ']' : open=='(' ? ')' : open==0xFF08 ? 0xFF09 : open==0xFF3B ? 0xFF3D : 0;
        if (!close) { i+=size-1; continue; }
        int depth=0, end=i, small=0, words=0, letters=0;
        for (;end<n;end+=step) {
            step=1;
            if (is[end]==SHOWN) {
                const int c=letter_at(text+end,&step);
                letters++;
                if (c==open) depth++;
                else if (c==close && !--depth) break;
                else if ((c>='a' && c<='z') || c>=0x80) small=1;
                if (c==' ') { words+=small; small=0; }
            } else if (is[end]==BREAK) { words+=small; small=0; }
        }
        if (end>=n) continue;                       // it never ends
        // A longer one is something that somebody says. Those with wide ones have no spaces between their words.
        if ((open=='(' && words+small>4) || (open==0xFF08 && letters>22)) { i=end+step-1; continue; }
        for (int k=i;k<end+step;k++) if (is[k]!=TAG) is[k]=GONE;
        changed=1; i=end+step-1;
    }
    // One line after another. A dash says that somebody else speaks.
    int spoken=0, dashes=0, before=0, alone=-1, named=0;
    int names[8];
    for (int from=0,to;from<=n;from=to+2) {
        for (to=from;to<n && is[to]!=BREAK;to++) {}
        int at=from, start=from, dash=-1, size=1, touched=0, letters=0, name=0;
        for (int i=from;i<to;i++) touched|=is[i]==GONE;
        while (at<to && (is[at]!=SHOWN || text[at]==' ')) at++;
        if (at<to && is_dash(letter_at(text+at,&size))) for (dash=at,start=at+=size;at<to && (is[at]!=SHOWN || text[at]==' ');at++) {}
        // A name in capitals, and not "AT 10:30". Many languages have none, and there it could be anything.
        for (int i=at,seen=0;i<to && seen<32;i+=size) {
            size=1;
            if (is[i]!=SHOWN) continue;
            const int letter=letter_at(text+i,&size);
            seen++;
            if (letter==':') {
                int next=i+1;
                while (next<to && is[next]!=SHOWN) next++;
                if (letters>1 && !(next<to && text[next]>='0' && text[next]<='9')) name=i+1;
                break;
            }
            if (is_capital(letter)) letters++; else if (!is_sign(letter) && !(letter>='0' && letter<='9')) break;
        }
        for (int i=at;i<name;i++) if (is[i]==SHOWN) { is[i]=GONE; touched=1; }
        // What is left, without the spaces that have nothing between them any more.
        int end=-1, words=0, music=0, last=dash<0 ? ' ' : '-';
        for (int i=start;i<to;i+=size) {
            size=1;
            if (is[i]!=SHOWN) continue;
            const int letter=letter_at(text+i,&size);
            if (touched && letter==' ' && last==' ') { is[i]=GONE; continue; }
            last=letter;
            if (letter==' ') continue;
            if ((letter>=0x2669 && letter<=0x266C) || letter=='#') music=1; else if (!touched || !is_sign(letter)) words=1;
            end=i+size;
        }
        before+=dash>=0;
        // Music that has words is a song.
        if (!words && (music || touched || end<0)) {
            for (int i=from;i<to;i++) if (is[i]!=TAG) is[i]=GONE;
            changed=1;
        } else {
            for (int i=end;touched && i<to;i++) if (is[i]==SHOWN) is[i]=GONE;
            if (spoken) is[from-2]=is[from-1]=BREAK;
            if (dash>=0) { alone=spoken ? -1 : dash; dashes++; }
            else if (name && named<8 && is[at]==GONE && is[at+1]==GONE) names[named++]=at;
            spoken++;
        }
        changed|=touched;
        if (to<n) is[to]=is[to+1]=GONE;
    }
    // Whoever is left alone needs no dash, and two who lost their names do.
    if (dashes==1 && before>1 && alone>=0) {
        int size=1;
        letter_at(text+alone,&size);
        for (int i=alone;i<n && (i<alone+size || is[i]!=SHOWN || text[i]==' ');i++) if (is[i]==SHOWN) is[i]=GONE;
    }
    if (named>1) for (int i=0;i<named;i++) { memcpy(text+names[i],"- ",2); is[names[i]]=is[names[i]+1]=SHOWN; }
    if (changed) {
        int to=0;
        for (int i=0;i<n;i++) if (is[i]!=GONE) text[to++]=text[i];
        text[to]=0;
    }
    free(is);
    return spoken>0;
}

static void keep_packet(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration) {
    int at=s->count;
    while (at && s->packets[at-1].start>start) at--;
    if (at && s->packets[at-1].start==start && s->packets[at-1].size==size) return;
    if (s->count==s->room) {
        struct packet *more=realloc(s->packets,(size_t)(s->room ? s->room*2 : 64)*sizeof *more);
        if (!more) return;
        s->packets=more; s->room=s->room ? s->room*2 : 64;
    }
    uint8_t *copy=av_mallocz((size_t)size+AV_INPUT_BUFFER_PADDING_SIZE);
    if (!copy) return;
    memcpy(copy,data,(size_t)size);
    memmove(s->packets+at+1,s->packets+at,(size_t)(s->count-at)*sizeof *s->packets);
    s->packets[at]=(struct packet){start,duration,size,copy};
    s->count++; s->held+=(size_t)size;
    if (at<=s->shown) s->shown=-1;             // what follows may build on it
    // Hardly any film has this much. What is dropped only comes back when the track is chosen again.
    while (s->held>(128u<<20) && s->count>1) {
        const int drop=s->shown>s->count/2 || s->shown<0 ? 0 : s->count-1;
        s->held-=(size_t)s->packets[drop].size;
        av_free(s->packets[drop].data);
        memmove(s->packets+drop,s->packets+drop+1,(size_t)(s->count-drop-1)*sizeof *s->packets);
        s->count--;
        if (!drop && s->shown>=0) s->shown--;
    }
}

static int is_utf8(const uint8_t *p,int64_t n);
static char *as_utf8(const uint8_t *data,int64_t size,const char *sample,int64_t sampled,int64_t *length);

// Where WebVTT's settings put a line: 8 above, 5 in the middle, or 2. The same as lines::keyVTT, without the sides.
static int place_of(const uint8_t *settings,size_t size) {
    char text[200];
    snprintf(text,sizeof text,"%.*s",(int)FFMIN(size,sizeof text-1),(const char *)settings);
    const char *at=strstr(text,"line:");
    char *end=NULL;
    const double line=at ? strtod(at+5,&end) : 0;
    if (!at || end==at+5) return 2;
    return *end=='%' ? line<33 ? 8 : line<60 ? 5 : 2 : line>=0 && line<6 ? 8 : 2;
}
// "&amp;" and the like, in place. Neither of FFmpeg's readers for plain lines knows all of them.
static void without_entities(char *text) {
    static const struct { const char *name; unsigned letter; } known[]={{"amp",'&'},{"lt",'<'},{"gt",'>'},{"quot",'"'},{"apos",'\''},{"nbsp",0xA0},{"lrm",0x200E},{"rlm",0x200F}};
    char *to=text;
    for (const char *at=text;*at;) {
        const char *end=*at=='&' ? strchr(at,';') : NULL;
        unsigned letter=0;
        if (end && end-at>2 && end-at<10) {
            if (at[1]=='#') letter=(unsigned)((at[2]|32)=='x' ? strtoul(at+3,NULL,16) : strtoul(at+2,NULL,10));
            else for (size_t i=0;i<sizeof known/sizeof *known;i++) if (strlen(known[i].name)==(size_t)(end-at-1) && !memcmp(at+1,known[i].name,(size_t)(end-at-1))) letter=known[i].letter;
        }
        // These would be marks, and what is no letter stays as it was written.
        if (letter<' ' || letter>0x10FFFF || letter>>11==0x1B || letter=='{' || letter=='}' || letter=='\\') { *to++=*at++; continue; }
        if (letter<0x80) *to++=(char)letter;
        else if (letter<0x800) { *to++=(char)(0xC0|letter>>6); *to++=(char)(0x80|(letter&63)); }
        else if (letter<0x10000) { *to++=(char)(0xE0|letter>>12); *to++=(char)(0x80|(letter>>6&63)); *to++=(char)(0x80|(letter&63)); }
        else { *to++=(char)(0xF0|letter>>18); *to++=(char)(0x80|(letter>>12&63)); *to++=(char)(0x80|(letter>>6&63)); *to++=(char)(0x80|(letter&63)); }
        at=end+1;
    }
    *to=0;
}
// The viewer's font and size count, also when a line of an SRT asks for its own. Everything else in the braces stays.
static void without_fonts(char *text) {
    char *to=text;
    for (const char *at=text;*at;) {
        const char *end=*at=='{' && at[1]=='\\' ? strchr(at,'}') : NULL;
        if (!end) { *to++=*at++; continue; }
        char *open=to;
        *to++=*at++;
        while (at<end) {
            const int font=!strncmp(at,"\\fn",3), size=!strncmp(at,"\\fs",3) && !strchr("cp",at[3]);
            if (font || size) for (at+=3;at<end && *at!='\\' && (font || *at!=')');) at++;
            else *to++=*at++;
        }
        at++;
        if (to==open+1) to=open; else *to++='}';
    }
    *to=0;
}
// The words of a plain line, with its place in front of them.
static char *plain_words(const smpv_subs *s,const char *line,int key) {
    const char *text=line;
    for (int i=0;i<8;i++) { text=strchr(text,','); if (!text) return NULL; text++; }
    char *out=malloc(strlen(line)+8), *to=out;
    if (!out) return NULL;
    memcpy(to,line,(size_t)(text-line)); to+=text-line;
    if (key!=2) to+=sprintf(to,"{\\an%d}",key);
    strcpy(to,text);
    if (s->codec->codec_id==AV_CODEC_ID_SUBRIP) without_fonts(to);
    without_entities(to);
    return out;
}

static void add_placed(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration,int key);
void smpv_subs_add(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration) { add_placed(s,data,size,start,duration,2); }
static void add_placed(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration,int key) {
    if (size<=0) return;
    if (s->kind==SMPV_PICTURES) { keep_packet(s,data,size,start,duration); return; }
    for (int i=0;s->headed && i<2;i++) {
        const uint8_t *end=memchr(data,'\n',(size_t)size);
        if (!end) return;
        if (i) key=place_of(data,(size_t)(end-data));
        size-=(int)(end+1-data);
        data=end+1;
    }
    if (size<=0) return;
    // A Matroska file should have UTF-8, but old ones don't always. FFmpeg would leave those lines out.
    char *text=NULL;
    if (!is_utf8(data,size)) {
        const int more=FFMIN(size,(int)sizeof s->odd-s->odds);
        memcpy(s->odd+s->odds,data,(size_t)more);
        s->odds+=more;
        int64_t length=0;
        text=as_utf8(data,size,s->odd,s->odds,&length);
        if (text && length<INT_MAX/2) { data=(uint8_t *)text; size=(int)length; }
    }
    AVPacket *packet=av_packet_alloc();
    if (!packet || av_new_packet(packet,size)<0) { av_packet_free(&packet); free(text); return; }
    memcpy(packet->data,data,(size_t)size);
    free(text);
    packet->pts=start; packet->duration=duration;
    AVSubtitle sub={0};
    int got=0;
    if (avcodec_decode_subtitle2(s->codec,&sub,&got,packet)>=0 && got) {
        for (unsigned i=0;i<sub.num_rects;i++) {
            const char *line=sub.rects[i]->ass;
            if (!line) continue;
            char *words=s->kind==SMPV_PLAIN ? plain_words(s,line,key) : s->plain ? only_words(line) : NULL;
            if (s->plain && s->kind==SMPV_STYLED && !words) continue;
            if (s->plain && s->quiet && (words || (words=strdup(line)))) {
                char *text=words;
                for (int k=0;k<8 && text;k++) if ((text=strchr(text,','))) text++;
                if (text && !only_said(text)) { free(words); continue; }
            }
            ass_process_chunk(s->said ?: s->track,words ?: line,(int)strlen(words ?: line),start,duration<0 ? 5000 : duration);
            free(words);
        }
    }
    avsubtitle_free(&sub);
    av_packet_free(&packet);
}

int smpv_only_said(char *text) { return only_said(text); }

// A line that stays keeps its event, or it would move when another one goes.
void smpv_subs_each(const smpv_subs *s,void *to,void (*give)(void *to,const char *text,int64_t start,int64_t length)) {
    const ASS_Track *t=s->track;
    for (int i=0;t && i<t->n_events;i++) if (t->events[i].Text) give(to,t->events[i].Text,t->events[i].Start,t->events[i].Duration);
}

void smpv_subs_say(smpv_subs *s,const char *lines) {
    ASS_Track *t=s->track;
    if (!*lines) { ass_flush_events(t); return; }
    for (int i=0;i<t->n_events;i++) t->events[i].Duration=0;
    for (size_t size;*lines;lines+=size+(lines[size]!=0)) {
        size=strcspn(lines,"\n");
        int at=0;
        while (at<t->n_events && (t->events[at].Duration || strlen(t->events[at].Text)!=size || memcmp(t->events[at].Text,lines,size))) at++;
        if (at==t->n_events) {
            char *text=strndup(lines,size);
            if (!text || (at=ass_alloc_event(t))<0) { free(text); return; }
            t->events[at].Text=text;
            t->events[at].Style=t->default_style;
            t->events[at].ReadOrder=at;
        }
        t->events[at].Duration=INT_MAX;
    }
}

struct source { const uint8_t *data; int64_t size,at; };
static int source_read(void *opaque,uint8_t *to,int n) {
    struct source *s=opaque;
    const int64_t left=s->size-s->at;
    if (left<=0) return AVERROR_EOF;
    if (n>left) n=(int)left;
    memcpy(to,s->data+s->at,(size_t)n);
    s->at+=n;
    return n;
}
static int64_t source_seek(void *opaque,int64_t to,int whence) {
    struct source *s=opaque;
    if (whence==AVSEEK_SIZE) return s->size;
    if (whence==SEEK_CUR) to+=s->at; else if (whence==SEEK_END) to+=s->size;
    if (to<0 || to>s->size) return -1;
    return s->at=to;
}

// A Blu-ray subtitle file: parts of pictures, each after "PG", two times in ticks of 90 kHz, its kind and its size.
// Our FFmpeg has the decoder for it, and not the reader.
static smpv_subs *disc_file(const uint8_t *data,int64_t size,const char *fonts,const char *family) {
    smpv_subs *s=subs_start(AV_CODEC_ID_HDMV_PGS_SUBTITLE,SMPV_PICTURES,NULL,0,0,fonts,family);
    int64_t from=-1, start=0;                 // of the picture, whose parts go to the decoder together
    int length=0;
    uint8_t *whole=s ? malloc((size_t)size) : NULL;
    for (int64_t at=0;whole && at+13<=size && data[at]=='P' && data[at+1]=='G';) {
        const uint8_t *p=data+at;
        const int part=3+(p[11]<<8|p[12]);
        if (at+10+part>size) break;
        // The later parts can have earlier times than the first.
        if (p[10]==0x16) { from=at; length=0; start=((int64_t)p[2]<<24|p[3]<<16|p[4]<<8|p[5])/90; }
        if (from>=0) { memcpy(whole+length,p+10,(size_t)part); length+=part; }
        if (p[10]==0x80 && from>=0) { smpv_subs_add(s,whole,length,start,-1); from=-1; }
        at+=10+part;
    }
    free(whole);
    return s;
}

// A time as people and programs write it: "00:01:02,500", "1:02.5" or "00:01:02:500". In milliseconds, or -1. Moves at past it.
static int64_t loose_time(const char **at) {
    const char *p=*at+strspn(*at," \t");
    long part[4]={0};
    int parts=0, dot=0;
    for (;parts<4;p++) {
        char *end=NULL;
        if (*p<'0' || *p>'9') return -1;
        part[parts++]=strtol(p,&end,10);
        const int digits=(int)(end-p);
        p=end;
        if (dot || parts==4) { for (int i=digits;i<3;i++) part[parts-1]*=10; dot=1; break; }
        if (*p==',' || *p=='.') dot=1; else if (*p!=':') break;
    }
    const int whole=parts-dot;
    if (whole<2 || part[parts-1]<0) return -1;
    int64_t time=0;
    for (int i=0;i<whole;i++) { if (part[i]<0 || part[i]>99999) return -1; time=time*60+part[i]; }
    *at=p;
    return time*1000+(dot ? FFMIN(part[parts-1],999) : 0);
}
// What FFmpeg's readers don't take, as an SRT: those without numbers or with odd times, MicroDVD ("{25}{50}Hello|there", in pictures) and
// MPL2 ("[10][20]Hello|there", in tenths of a second). NULL when there is nothing like that.
static char *as_srt(const char *text,int64_t size,int64_t *length) {
    AVBPrint out;
    av_bprint_init(&out,0,AV_BPRINT_SIZE_UNLIMITED);
    char *all=malloc((size_t)size+1);
    if (!all) return NULL;
    memcpy(all,text,(size_t)size); all[size]=0;
    double rate=24000/1001.;
    int count=0, open=0;
    const char *digits=NULL;                   // a line of nothing else is the next one's number, or something that is said
    for (char *line=all+(memcmp(all,"\xEF\xBB\xBF",3) ? 0 : 3), *next;line;line=next) {
        next=line+strcspn(line,"\r\n");
        const char ending=*next;
        *next=0;
        next=ending ? next+1+(ending=='\r' && next[1]=='\n') : NULL;
        const char *arrow=strstr(line,"-->"), *from=line, *to=arrow ? arrow+3 : NULL;
        int64_t start=arrow ? loose_time(&from) : -1, end=arrow ? loose_time(&to) : -1;
        const char mark=*line=='{' ? '}' : *line=='[' ? ']' : 0;
        if (start>=0 && end>=0) {
            av_bprintf(&out,"\n\n%d\n",++count);
            open=1; digits=NULL;
        } else if (mark && open!=1) {
            char *p=line+1, *close=NULL;
            const long first=strtol(p,&close,10);
            if (close==p || close[0]!=mark || close[1]!=*line || first<0) continue;
            p=close+2;
            const long last=strtol(p,&close,10);
            if (*close!=mark || last<0) continue;
            const int none=close==p;
            p=close+1;
            // The first line can say how many pictures a second there are.
            if (mark=='}' && first<=1 && last<=1 && !none) { const double said=strtod(p,NULL); if (said>=10 && said<=120) rate=said; continue; }
            const double each=mark=='}' ? 1000/rate : 100;
            start=llround(first*each); end=none ? start+3000 : llround(last*each);
            av_bprintf(&out,"\n\n%d\n",++count);
            open=2;
            line=p;
        }
        if (start>=0 && end>=0) {
            for (int i=0;i<2;i++) {
                const int64_t t=i ? end : start;
                av_bprintf(&out,"%02d:%02d:%02d,%03d%s",(int)(t/3600000),(int)(t/60000%60),(int)(t/1000%60),(int)(t%1000),i ? "" : " --> ");
            }
            if (open!=2) continue;
            for (char *part=line;part;) {
                char *bar=strchr(part,'|');
                if (bar) *bar=0;
                while (*part=='{' && part[1] && part[2]==':' && strchr(part,'}')) part=strchr(part,'}')+1;      // "{y:i}" and the like
                const int leans=mark==']' && *part=='/';
                av_bprintf(&out,leans ? "\n<i>%s</i>" : "\n%s",part+leans);
                part=bar ? bar+1 : NULL;
            }
            open=0;
        } else if (open) {
            if (digits) av_bprintf(&out,"\n%s",digits);
            digits=*line && !line[strspn(line,"0123456789 ")] ? line : NULL;
            if (*line && !digits) av_bprintf(&out,"\n%s",line);
        }
    }
    if (digits) av_bprintf(&out,"\n%s",digits);
    free(all);
    char *made=NULL;
    if (count && av_bprint_is_complete(&out)) { av_bprintf(&out,"\n\n"); *length=out.len; }
    else count=0;
    av_bprint_finalize(&out,count ? &made : NULL);
    return made;
}

static smpv_subs *read_file(const uint8_t *data,int64_t size,const char *name,int plain,const char *fonts,const char *family);
smpv_subs *smpv_subs_file(const uint8_t *data,int64_t size,const char *name,int plain,const char *fonts,const char *family) {
    smpv_subs *s=read_file(data,size,name,plain,fonts,family);
    const ASS_Track *lines=s ? s->said ?: s->track : NULL;
    if (size<4 || size>1<<24 || (s && (!lines || lines->n_events))) return s;
    int64_t length=size, made=0;                // some files that nobody can read open as another kind, without any lines
    char *text=as_utf8(data,size,(const char *)data,size,&length), *srt=as_srt(text ?: (const char *)data,length,&made);
    free(text);
    smpv_subs *found=srt ? read_file((const uint8_t *)srt,made,"a.srt",plain,fonts,family) : NULL;
    av_free(srt);
    if (!found) return s;
    if (s) smpv_subs_close(s);
    return found;
}
static smpv_subs *read_file(const uint8_t *data,int64_t size,const char *name,int plain,const char *fonts,const char *family) {
    if (size<4) return NULL;
    if (!memcmp(data,"PG",2)) return disc_file(data,size,fonts,family);
    char *text=NULL;
    struct source source={data,size,0};
    if (memcmp(data,"\0\0\1\xBA",4)) {
        int64_t length=0;
        text=as_utf8(data,size,(const char *)data,size,&length);
        if (text) source=(struct source){(uint8_t *)text,length,0};
    }
    smpv_subs *s=NULL;
    AVFormatContext *file=avformat_alloc_context();
    uint8_t *buffer=av_malloc(32768);
    AVIOContext *io=buffer ? avio_alloc_context(buffer,32768,0,&source,source_read,NULL,source_seek) : NULL;
    AVPacket *packet=av_packet_alloc();
    if (!file || !io || !packet) { avformat_free_context(file); file=NULL; goto done; }
    file->pb=io;
    if (avformat_open_input(&file,name ?: "",NULL,NULL)<0) goto done;     // frees file itself
    for (unsigned i=0;i<file->nb_streams;i++) {
        AVStream *stream=file->streams[i];
        const AVCodecParameters *p=stream->codecpar;
        if (p->codec_type!=AVMEDIA_TYPE_SUBTITLE) continue;
        const AVCodecDescriptor *about=avcodec_descriptor_get(p->codec_id);
        const int kind=about && about->props&AV_CODEC_PROP_BITMAP_SUB ? SMPV_PICTURES : p->codec_id==AV_CODEC_ID_ASS || p->codec_id==AV_CODEC_ID_SSA ? SMPV_STYLED : SMPV_PLAIN;
        s=subs_start(p->codec_id,kind,p->extradata,p->extradata_size,plain,fonts,family);
        if (!s) continue;
        while (av_read_frame(file,packet)>=0) {
            if (packet->stream_index==(int)i && packet->pts!=AV_NOPTS_VALUE) {
                const AVRational ms={1,1000};
                const int64_t start=av_rescale_q(packet->pts,stream->time_base,ms);
                size_t length=0;
                const uint8_t *settings=av_packet_get_side_data(packet,AV_PKT_DATA_WEBVTT_SETTINGS,&length);
                add_placed(s,packet->data,packet->size,start,packet->duration>0 ? av_rescale_q(packet->duration,stream->time_base,ms) : -1,settings ? place_of(settings,length) : 2);
            }
            av_packet_unref(packet);
        }
        break;
    }
done:
    avformat_close_input(&file);
    if (io) { av_freep(&io->buffer); avio_context_free(&io); } else av_free(buffer);
    av_packet_free(&packet);
    free(text);
    return s;
}

// uchardet, which mpv uses for the same.
typedef struct uchardet *uchardet_t;
uchardet_t uchardet_new(void);
void uchardet_delete(uchardet_t);
int uchardet_handle_data(uchardet_t,const char *,size_t);
void uchardet_data_end(uchardet_t);
const char *uchardet_get_charset(uchardet_t);

static int is_utf8(const uint8_t *p,int64_t n) {
    for (int64_t i=0;i<n;) {
        const int more=p[i]<0x80 ? 0 : p[i]>>5==6 ? 1 : p[i]>>4==14 ? 2 : p[i]>>3==30 ? 3 : -1;
        if (more<0) return 0;
        if (i+more>=n) return i+more==n || more==0;
        for (int k=1;k<=more;k++) if (p[i+k]>>6!=2) return 0;
        i+=more+1;
    }
    return 1;
}
// Some programs write UTF-16 without the mark at its beginning. Its digits and spaces are half zeros, which no other text has.
// 1 when the zeros come first, -1 when they come second.
static int wide_order(const uint8_t *p,int64_t n) {
    int zeros[2]={0};
    const int seen=(int)FFMIN(n,4096);
    if (seen<16) return 0;
    for (int i=0;i<seen;i++) zeros[i&1]+=!p[i];
    if (zeros[0]>seen/8 && zeros[0]>4*zeros[1]) return 1;
    return zeros[1]>seen/8 && zeros[1]>4*zeros[0] ? -1 : 0;
}
// The sample tells which letters it has. It can be more than the text itself.
static char *as_utf8(const uint8_t *data,int64_t size,const char *sample,int64_t sampled,int64_t *length) {
    char from[64]="";
    if (size>1 && data[0]==0xFF && data[1]==0xFE) strcpy(from,"UTF-16LE");
    else if (size>1 && data[0]==0xFE && data[1]==0xFF) strcpy(from,"UTF-16BE");
    else if (wide_order(data,size)) strcpy(from,wide_order(data,size)>0 ? "UTF-16BE" : "UTF-16LE");
    else if (is_utf8(data,size)) return NULL;
    else {
        uchardet_t guess=uchardet_new();
        if (guess) {
            uchardet_handle_data(guess,sample,(size_t)FFMIN(sampled,1<<20));
            uchardet_data_end(guess);
            snprintf(from,sizeof from,"%s",uchardet_get_charset(guess));
            uchardet_delete(guess);
        }
        if (!*from) strcpy(from,"WINDOWS-1252");
    }
    iconv_t convert=iconv_open("UTF-8",from);
    if (convert==(iconv_t)-1) return NULL;
    size_t in=(size_t)size, room=(size_t)size*4+16, out=room;
    char *text=malloc(room), *to=text, *at=(char *)data;
    while (text && in) {
        if (iconv(convert,&at,&in,&to,&out)!=(size_t)-1) break;
        if (errno==E2BIG || out<4) break;
        const size_t letter=FFMIN(in,!strncmp(from,"UTF-16",6) ? 2 : 1);
        *to++='?'; out--; at+=letter; in-=letter;      // one damaged letter shouldn't lose the rest
    }
    iconv_close(convert);
    if (text) *length=to-text;
    return text;
}

static void style_from(const smpv_look *look,ASS_Style *style,double height) {
    const double scale=height/720;
#define TURNED(c) (((c)&0xFFFFFF00)|(0xFF-((c)&0xFF)))
    free(style->FontName); style->FontName=strdup(look->font ? look->font : "sans-serif");
    style->FontSize=look->font_size*scale;
    style->PrimaryColour=style->SecondaryColour=TURNED(look->color);
    style->OutlineColour=TURNED(look->border_color);
    style->BackColour=TURNED(look->back_color);
    style->BorderStyle=look->border_style;
    style->Outline=look->border*scale; style->Shadow=look->shadow*scale; style->Spacing=look->spacing*scale;
    style->MarginL=style->MarginR=(int)(look->margin_x*scale); style->MarginV=(int)(look->margin_y*scale);
    style->ScaleX=style->ScaleY=1;
    style->Alignment=1+(look->align_x+1)+(look->align_y+2)%3*4;
    style->Blur=look->blur; style->Bold=look->bold; style->Italic=look->italic;
#undef TURNED
}

// Whether a track's own place gives way to the viewer's.
static int moves(const smpv_subs *s) { return s->plain || s->look.override==1 || s->look.override==3; }

// More room on one side moves the middle by half of it. Long lines break earlier, so they stay on the picture.
static void widen(ASS_Style *style,int by) { *(by>0 ? &style->MarginL : &style->MarginR)+=abs(by); }

// Only what stands in the middle at the bottom, which is what people say. mpv gets the same from StyledSides.h.
static void move_styled(smpv_subs *s) {
    ASS_Track *t=s->track;
    // As libass does it for files that leave these out.
    const int across=t->PlayResX>0 ? t->PlayResX : t->PlayResY<=0 ? 384 : t->PlayResY==1024 ? 1280 : FFMAX(1,t->PlayResY*4/3);
    const int by=(int)lrint(2*s->look.side*across), before=s->moved;
    if (by==before) return;
    for (int i=0;i<(s->dressed ? s->styles : t->n_styles);i++) if (t->styles[i].Alignment==2) {
        *(before>0 ? &t->styles[i].MarginL : &t->styles[i].MarginR)-=abs(before);
        widen(t->styles+i,by);
    }
    s->moved=by;
}

// Gives each style for speech its second one, once.
static void find_spoken(smpv_subs *s) {
    ASS_Track *t=s->track;
    const int count=t->n_styles;
    spoken_style *known=calloc((size_t)count+1,sizeof *known);
    bool *is=calloc((size_t)count+1,sizeof *is);
    int *dressed=malloc(((size_t)count+1)*sizeof *dressed);
    if (!known || !is || !dressed) { free(known); free(is); free(dressed); return; }
    for (int i=0;i<count;i++) {
        const ASS_Style *one=t->styles+i;
        known[i]=(spoken_style){one->Name ?: "",one->FontName ?: "",one->FontSize,one->Alignment>=1 && one->Alignment<=3};
        dressed[i]=-1;
    }
    spoken_find(known,count,is);
    for (int i=0;i<count;i++) {
        if (!is[i]) continue;
        const size_t size=strlen(known[i].name)+2;
        char *name=malloc(size);
        const int at=name ? ass_alloc_style(t) : -1;      // moves the others
        if (at<0) { free(name); break; }
        // Lines ask for styles by name, and none may get this one that way.
        name[0]=1; memcpy(name+1,known[i].name,size-1);
        t->styles[at].Name=name;
        dressed[i]=at;
    }
    free(known); free(is);
    s->styles=count; s->dressed=dressed;
}

// What people say gets the viewer's look and height. Lines that the file puts at the top stay there.
static void dress_styles(smpv_subs *s) {
    ASS_Track *t=s->track;
    const int on=s->look.override==4;
    if (on && !s->dressed) find_spoken(s);
    if (on!=s->dresses) s->looked=0;
    s->dresses=on;
    if (!on || !s->dressed) return;
    // The usual place of plain lines, which counts from 96. What they are moved up by is the renderer's part.
    const double size=s->look.scale, margin=s->look.margin_y*size/720+(100-FFMAX(96,s->look.pos))/100.;
    for (int i=0;i<s->styles;i++) if (s->dressed[i]>=0) {
        ASS_Style *to=t->styles+s->dressed[i];
        const ASS_Style from=t->styles[i];
        char *name=to->Name, *font=to->FontName;
        *to=from;
        to->Name=name; to->FontName=font;
        style_from(&s->look,to,t->PlayResY);
        to->FontSize*=size; to->Outline*=size; to->Shadow*=size; to->Spacing*=size;
        to->MarginL=from.MarginL; to->MarginR=from.MarginR;
        to->MarginV=from.Alignment>=1 && from.Alignment<=3 ? (int)lrint(margin*t->PlayResY) : from.MarginV;
        to->Alignment=from.Alignment; to->Angle=0;
        if (from.Italic) to->Italic=from.Italic;   // that means something
    }
}

// Signs and songs keep their own look, also those that share a style with speech.
static void dress_lines(smpv_subs *s) {
    ASS_Track *t=s->track;
    for (;s->dressed && s->looked<t->n_events;s->looked++) {
        ASS_Event *e=t->events+s->looked;
        int style=e->Style;
        for (int i=0;style>=s->styles && i<s->styles;i++) if (s->dressed[i]==style) style=i;
        if (s->dresses && style>=0 && style<s->styles && s->dressed[style]>=0 && !spoken_not(e->Text ?: "",e->Effect)) style=s->dressed[style];
        e->Style=style;
    }
}

// The same rules as mpv's sd_ass.c, so a video looks the same in both players.
static void subs_configure(smpv_subs *s) {
    const smpv_look *look=&s->look;
    const int whole=s->plain || look->override==3;
    ASS_Renderer *r=s->renderer;
    const int tall=s->h-s->top-s->bottom, wide=s->w-s->left-s->right;
    // This looks through every font, so once for all of them.
    if (s->fonts_added) ass_set_fonts(r,NULL,s->family,ASS_FONTPROVIDER_AUTODETECT,NULL,1);
    s->fonts_added=0;
    ass_set_frame_size(r,s->w,s->h);
    ass_set_storage_size(r,s->plain ? 0 : s->video_w,s->plain ? 0 : s->video_h);
    ass_set_margins(r,s->top,s->bottom,s->left,s->right);
    ass_set_use_margins(r,look->margins || look->free);
    // Signs with a place of their own stay there, and what people say goes up by as much as the viewer moved it.
    ass_set_line_position(r,look->free ? 0 : moves(s) ? 100-look->pos : FFMAX(look->covered,96-look->pos));
    const double scale=whole || look->override==2 ? look->scale : 1;
    ass_set_font_scale(r,scale);
    int force=0;
    if (whole) force|=ASS_OVERRIDE_BIT_FONT_NAME|ASS_OVERRIDE_BIT_FONT_SIZE_FIELDS|ASS_OVERRIDE_BIT_COLORS|ASS_OVERRIDE_BIT_BORDER|ASS_OVERRIDE_BIT_SELECTIVE_FONT_SCALE|ASS_OVERRIDE_BIT_BLUR;
    if (look->override==2) force|=ASS_OVERRIDE_BIT_SELECTIVE_FONT_SCALE;
    if (s->plain) force|=ASS_OVERRIDE_BIT_ALIGNMENT;
    ass_set_selective_style_override_enabled(r,force);
    ASS_Style style={0};
    style_from(look,&style,288);
    ass_set_selective_style_override(r,&style);
    free(style.FontName);
    if (!s->plain) { move_styled(s); dress_styles(s); }
    if (s->plain && s->track->default_style<s->track->n_styles) {
        // Outlines keep their shape when the picture isn't 4:3, and the margins stay where they were set.
        s->track->PlayResX=(int)(s->track->PlayResY*(double)wide/(tall>0 ? tall : 1));
        ASS_Style *own=s->track->styles+s->track->default_style;
        style_from(look,own,s->track->PlayResY);
        own->MarginL=own->MarginR=(int)lrint(own->MarginL*(s->track->PlayResX/384.));
        own->MarginV=(int)lrint(own->MarginV*scale);
        widen(own,(int)lrint(2*look->side*s->track->PlayResX));
        own->Encoding=-1;                       // the direction of the text is up to the text
        ass_track_set_feature(s->track,ASS_FEATURE_WRAP_UNICODE,1);
        ass_track_set_feature(s->track,ASS_FEATURE_BIDI_BRACKETS,1);
        ass_track_set_feature(s->track,ASS_FEATURE_WHOLE_TEXT_LAYOUT,1);
    }
}

// Styled lines shown without their styling are one text, first line first. Otherwise they'd stack from the bottom up.
static int join_lines(smpv_subs *s,int64_t now) {
    ASS_Track *all=s->said;
    uint64_t which=14695981039346656037u;
    size_t size=1;
    int count=0;
    for (int i=0;i<all->n_events;i++) {
        const ASS_Event *e=all->events+i;
        if (now<e->Start || now>=e->Start+e->Duration) continue;
        count++;
        which=(which^(uint64_t)(i+1))*1099511628211u;
        size+=strlen(e->Text)+2;
    }
    if (which==s->which) return 0;
    s->which=which;
    ass_flush_events(s->track);
    if (size==1) return 1;
    char *text=malloc(size), *to=text;
    const char **taken=malloc((size_t)count*sizeof *taken);
    if (!text || !taken) { free(text); free(taken); return 1; }
    count=0;
    for (int i=0;i<all->n_events;i++) {
        const ASS_Event *e=all->events+i;
        if (now<e->Start || now>=e->Start+e->Duration) continue;
        // Signs are drawn in layers, each with the same words.
        int known=0;
        while (known<count && strcmp(taken[known],e->Text)) known++;
        if (known<count) continue;
        taken[count++]=e->Text;
        if (to!=text) { memcpy(to,"\\N",2); to+=2; }
        const size_t n=strlen(e->Text);
        memcpy(to,e->Text,n); to+=n;
    }
    *to=0;
    free(taken);
    const int at=ass_alloc_event(s->track);      // moves the others
    if (at<0) { free(text); return 1; }
    ASS_Event *e=s->track->events+at;
    e->Start=0; e->Duration=INT_MAX; e->Style=s->track->default_style; e->Text=text;
    return 1;
}

// Old styled subtitles were made for players that mixed up two ways of storing colour, and picked theirs to
// come out right there. mpv does the same.
static uint32_t corrected(uint32_t c) {
    const double r=c>>24, g=c>>16&0xFF, b=c>>8&0xFF, y=.299*r+.587*g+.114*b, u=(b-y)/1.772, v=(r-y)/1.402;
    const double to[]={y+1.5748*v,y-.1873*u-.4681*v,y+1.8556*u};
    uint32_t out=c&0xFF;
    for (int i=0;i<3;i++) out|=(uint32_t)lrint(FFMAX(0,FFMIN(255,to[i])))<<(24-8*i);
    return out;
}

// mpv holds a line over a gap this short, so it doesn't flicker.
static int64_t steady(const smpv_subs *s,int64_t now) {
    int64_t before=INT64_MIN, after=INT64_MAX;
    const ASS_Track *all=s->said ?: s->track;
    for (int i=0;i<all->n_events;i++) {
        const ASS_Event *e=all->events+i;
        const int64_t end=e->Start+e->Duration;
        if (e->Start<=now && now<end) return now;
        if (end<=now && end>before) before=end;
        if (e->Start>now && e->Start<after) after=e->Start;
    }
    return before!=INT64_MIN && after!=INT64_MAX && after-before<=210 ? before-1 : now;
}

static uint32_t dimmed(uint32_t colour,double gain) {      // 0xRRGGBB..
    if (gain==1) return colour;
    const double g=pow(gain,1/2.2);
    uint32_t out=colour&0xFF;
    for (int shift=8;shift<32;shift+=8) out|=(uint32_t)FFMIN(255,lrint((colour>>shift&0xFF)*g))<<shift;
    return out;
}

// Puts what libass made into one picture. Says whether there is anything to see.
static int paint(const smpv_subs *s,const ASS_Image *list,uint8_t **canvas,size_t *room,smpv_rect *rect) {
    const int matrix=s->track->YCbCrMatrix, old=!s->plain && s->look.bt709 && (matrix==YCBCR_DEFAULT || matrix==YCBCR_BT601_TV);
    int x0=INT_MAX,y0=INT_MAX,x1=0,y1=0;
    for (const ASS_Image *i=list;i;i=i->next) if (i->w>0 && i->h>0 && (i->color&0xFF)!=0xFF) {
        x0=FFMIN(x0,i->dst_x); y0=FFMIN(y0,i->dst_y); x1=FFMAX(x1,i->dst_x+i->w); y1=FFMAX(y1,i->dst_y+i->h);
    }
    if (x1<=x0 || y1<=y0) return 0;
    const int w=x1-x0, h=y1-y0, stride=(w*4+63)&~63;
    const size_t size=(size_t)stride*(size_t)h;
    if (size>*room) {
        free(*canvas);
        *canvas=malloc(size);
        *room=*canvas ? size : 0;
        if (!*canvas) return 0;
    }
    memset(*canvas,0,size);
    for (const ASS_Image *i=list;i;i=i->next) {
        if (i->w<=0 || i->h<=0) continue;
        const uint32_t colour=dimmed(old ? corrected(i->color) : i->color,s->look.gain), a=255-(colour&0xFF);
        if (!a) continue;
        const uint32_t r=colour>>24, g=colour>>16&0xFF, b=colour>>8&0xFF;
        for (int y=0;y<i->h;y++) {
            const uint8_t *restrict from=i->bitmap+(ptrdiff_t)y*i->stride;
            uint8_t *restrict to=*canvas+(size_t)(i->dst_y-y0+y)*(size_t)stride+(size_t)(i->dst_x-x0)*4;
            for (int x=0;x<i->w;x++) {
                const uint32_t k=(from[x]*a*257+32896)>>16, left=255-k;           // the exact quotient by 255
                to[x*4]=(uint8_t)((b*k+to[x*4]*left+127)*257>>16);
                to[x*4+1]=(uint8_t)((g*k+to[x*4+1]*left+127)*257>>16);
                to[x*4+2]=(uint8_t)((r*k+to[x*4+2]*left+127)*257>>16);
                to[x*4+3]=(uint8_t)((255*k+to[x*4+3]*left+127)*257>>16);
            }
        }
    }
    *rect=(smpv_rect){x0,y0,w,h,w,h,stride,*canvas};
    return 1;
}

// ---- Anywhere on the screen ----

#define MIXED(hash,value) (((hash)^(uint64_t)(value))*1099511628211u)
static const uint64_t kFirst=14695981039346656037u;

// Where lines may stand, in dots. A second language stands below a line that the two share, which moves with them.
struct room { double gap,top,bottom,widest; };
static struct room room_for(const smpv_subs *s,double line) {
    const smpv_look *look=&s->look;
    const double gap=.018*FFMIN(s->w,s->h), roof=FFMAX(gap,look->roof*s->h), floor=look->floor>0 ? look->floor*s->h : s->h-gap;
    struct room room={gap,roof,FFMAX(roof+1,floor),s->w-2*gap};
    if (!look->part) return room;
    // Two lines for each, as long as there is room for that.
    const double less=FFMIN(1,(floor-roof)/(2*line*(1+look->other))), above=2*line*less*(look->part==2 ? look->other : 1), below=2*line*less*(look->part==2 ? 1 : look->other);
    double shared=roof+above+look->y*FFMAX(0,floor-roof-above-below);
    if (look->covered>0) shared=FFMIN(shared,FFMAX(roof+line,s->h*(1-look->covered/100.)-below));
    if (look->part==2) room.top=shared; else room.bottom=shared;
    return room;
}
// The upper edge of something so high.
static double top_of(const smpv_subs *s,struct room room,double high) {
    const smpv_look *look=&s->look;
    if (look->part) return look->part==2 ? room.top : room.bottom-high;
    const double left=room.bottom-room.top-high;
    if (left<=0) return room.bottom-high;
    double top=room.top+look->y*left;
    if (look->covered>0) top=FFMIN(top,FFMAX(room.top,s->h*(1-look->covered/100.)-high));
    return top;
}
static double middle_of(const smpv_subs *s,struct room room,double wide) {
    const double least=room.gap+wide/2;
    return least>=s->w/2. ? s->w/2. : av_clipd(s->look.x*s->w,least,s->w-least);
}

// Whether a line goes where the viewer wants it. Not what its maker gave a place or a shape.
static int is_loose(const smpv_subs *s,const ASS_Event *e) {
    if (e->Effect && *e->Effect) return 0;
    if (!s->plain && (e->Style<0 || e->Style>=s->track->n_styles || s->track->styles[e->Style].Alignment!=2)) return 0;
    static const char *const own[]={"pos","move","org","clip","iclip",NULL};
    int inside=0;
    for (const char *at=e->Text ?: "";*at;at++) {
        if (*at=='{') inside=1;
        else if (*at=='}') inside=0;
        else if (inside && *at=='\\') {
            while (at[1]==' ') at++;
            for (const char *const *one=own;*one;one++) if (!strncmp(at+1,*one,strlen(*one))) return 0;
            const char *number=at[1]=='a' ? at+(at[2]=='n' ? 3 : 2) : NULL;
            if (number && *number>='0' && *number<='9' && (*number!='2' || (number[1]>='0' && number[1]<='9'))) return 0;
            if (at[1]=='p' && at[2]>='1' && at[2]<='9') return 0;
        }
    }
    return 1;
}

// How many lines a text has by itself.
static int own_lines(const char *text) {
    int count=1;
    for (const char *at=text;*at;at++) if (*at=='\\' && at[1]=='N') count++;
    return count;
}
// Whether somebody else says what comes now: "- Who?", ">> Who?" or "ANNA: Who?"
static int speaks_anew(const char *text) {
    if (*text=='-' || !strncmp(text,"\u2010",3) || !strncmp(text,"\u2013",3) || !strncmp(text,"\u2014",3) || !strncmp(text,">>",2)) return 1;
    int letters=0;
    for (const char *at=text;*at && at-text<32;at++) {
        if (*at==':') return letters>1 && !(at[1]>='0' && at[1]<='9');       // and not "AT 10:30"
        if (*at=='\\' || *at=='{' || (*at>='a' && *at<='z')) return 0;
        if ((*at>='A' && *at<='Z') || (*at&0x80)) letters++;
    }
    return 0;
}
// Smaller, or with its own breaks taken out. What somebody else says keeps its break.
static char *refit(const char *text,const ASS_Style *style,double small,int joined) {
    char *out=malloc(strlen(text)+96), *to=out;
    if (!out) return NULL;
    if (small<1) to+=snprintf(out,96,"{\\fscx%d\\fscy%d\\bord%.2f\\shad%.2f}",(int)lrint(100*small*(style->ScaleX>0 ? style->ScaleX : 1)),
                              (int)lrint(100*small*(style->ScaleY>0 ? style->ScaleY : 1)),style->Outline*small,style->Shadow*small);
    for (const char *at=text;*at;) {
        if (joined && *at=='\\' && at[1]=='N') {
            const char *next=at+2;
            while (*next=='{') { const char *end=strchr(next,'}'); if (!end) break; next=end+1; }
            while (*next==' ') next++;
            if (!speaks_anew(next)) { if (to>out && to[-1]!=' ') *to++=' '; at+=2; continue; }
        }
        *to++=*at++;
    }
    *to=0;
    return out;
}

struct bounds { int x0,y0,x1,y1; };
static uint64_t look_at(const ASS_Image *list,struct bounds *b) {
    uint64_t print=kFirst;
    *b=(struct bounds){INT_MAX,INT_MAX,0,0};
    for (const ASS_Image *i=list;i;i=i->next) {
        print=MIXED(print,(uintptr_t)i->bitmap); print=MIXED(print,i->color);
        print=MIXED(print,(uint64_t)(uint32_t)i->dst_x<<32|(uint32_t)i->dst_y); print=MIXED(print,(uint64_t)(uint32_t)i->w<<32|(uint32_t)i->h);
        if (i->w<=0 || i->h<=0 || (i->color&0xFF)==0xFF) continue;
        b->x0=FFMIN(b->x0,i->dst_x); b->y0=FFMIN(b->y0,i->dst_y); b->x1=FFMAX(b->x1,i->dst_x+i->w); b->y1=FFMAX(b->y1,i->dst_y+i->h);
    }
    return print;
}

// Whether they look different from last time. libass makes a new picture of a box around letters every time, with the same in it.
static int differs(struct part *part,const ASS_Image *list,uint64_t print,int fresh) {
    if (print==part->print && !fresh) return 0;
    uint64_t inside=kFirst;
    for (const ASS_Image *i=list;i;i=i->next) {
        inside=MIXED(inside,i->color); inside=MIXED(inside,(uint64_t)(uint32_t)i->dst_x<<32|(uint32_t)i->dst_y); inside=MIXED(inside,(uint64_t)(uint32_t)i->w<<32|(uint32_t)i->h);
        for (int y=0;y<i->h;y++) {
            const uint8_t *row=i->bitmap+(ptrdiff_t)y*i->stride;
            int x=0;
            for (uint64_t eight;x+8<=i->w;x+=8) { memcpy(&eight,row+x,8); inside=MIXED(inside,eight); inside^=inside>>29; }
            for (;x<i->w;x++) inside=MIXED(inside,row[x]);
        }
    }
    const int same=part->print && inside==part->inside;
    part->print=print; part->inside=inside;
    return fresh || !same;
}

// Renders some of the lines alone. libass keeps things with each event, which go back to where they were.
static ASS_Image *render_some(smpv_subs *s,const int *which,int count,int64_t now,const struct fit *fit,double across,int below) {
    ASS_Track some=*s->track;
    ASS_Event *events=calloc((size_t)count,sizeof *events);
    char **texts=calloc((size_t)count,sizeof *texts);
    if (!events || !texts) { free(events); free(texts); return NULL; }
    for (int i=0;i<count;i++) {
        ASS_Event *e=events+i;
        *e=s->track->events[which[i]];
        if (!fit) continue;
        // The margins say how wide they may be. Below there is as little as the edge and the shadow need, so that much fits above.
        e->MarginV=below;
        e->MarginL=e->MarginR=FFMAX(1,(int)lrint((s->w-fit->wide)/2*some.PlayResX/across));
        const ASS_Style *style=some.styles+(s->plain ? some.default_style : e->Style);
        if ((fit->small<1 || fit->joined) && (texts[i]=refit(e->Text ?: "",style,fit->small,fit->joined))) e->Text=texts[i];
    }
    if (fit) some.WrapStyle=0;
    some.events=events; some.n_events=some.max_events=count;
    ASS_Image *list=ass_render_frame(s->renderer,&some,now,NULL);
    for (int i=0;i<count;i++) { s->track->events[which[i]].render_priv=events[i].render_priv; free(texts[i]); }
    free(events); free(texts);
    return list;
}
static void forget_places(smpv_subs *s,const int *which,int count) {
    for (int i=0;i<count;i++) { ASS_Event *e=s->track->events+which[i]; free(e->render_priv); e->render_priv=NULL; }
}

// Finds out how the lines fit in, and puts them there.
static int draw_loose(smpv_subs *s,const int *which,int count,int64_t now,int fresh) {
    struct part *part=s->parts+1;
    const ASS_Track *t=s->track;
    const smpv_look *look=&s->look;
    const ASS_Event *first=t->events+which[0];
    const ASS_Style *style=t->styles+(s->plain ? t->default_style : first->Style);
    // As libass counts: the picture as large as it is without filling the screen.
    const double wide=FFMAX(1,s->w-s->left-s->right), tall=FFMAX(1,s->h-s->top-s->bottom);
    const double across=FFMIN(s->w,s->h*wide/tall), down=FFMIN(s->h,s->w*tall/wide);
    const double size=style->FontSize*down/FFMAX(1,t->PlayResY)*(s->plain || look->override==2 || look->override==3 ? look->scale : 1);
    // What reaches below the letters would be cut off at the edge of the screen before they are moved away from there.
    const int below=(int)ceil(1+size/down*t->PlayResY*(.1+(style->Outline+fabs(style->Shadow)+2*style->Blur)/FFMAX(1,style->FontSize)));
    const double foot=s->h-below*down/FFMAX(1,t->PlayResY);        // the lower edge of the lines that libass draws
    const struct room room=room_for(s,size);
    const double high=room.bottom-room.top, half=FFMIN(look->x,1-look->x)*s->w-room.gap;
    uint64_t key=kFirst;
    int own=0;
    for (int i=0;i<count;i++) { key=MIXED(MIXED(key,which[i]+1),(uintptr_t)t->events[which[i]].Text); own+=own_lines(t->events[which[i]].Text ?: ""); }
    ASS_Image *list=NULL;
    struct bounds b;
    uint64_t print=0;
    double lines=0;
#define RENDER() do { list=render_some(s,which,count,now,&s->fit,across,below); print=look_at(list,&b); \
        lines=b.x1>b.x0 ? FFMAX(1,ceil((foot-b.y0)/(size*s->fit.small)-.2))*size*s->fit.small : 0; } while (0)
    if (fresh || key!=s->fit.which) {
        // A width of the viewer's own is for all of the text, so breaks that it brings don't count.
        const double most_wide=look->wide>0 ? FFMIN(room.widest,look->wide*s->w) : room.widest;
        s->fit=(struct fit){key,av_clipd(FFMIN(2*half,most_wide),FFMIN(4.5*size,room.widest),room.widest),1,look->wide>0};
        for (int i=0,most=40;i<=most;i++) {
            if (fresh || i) forget_places(s,which,count);
            RENDER();
            if (b.x1<=b.x0 || i==most) break;
            const double broad=b.x1-b.x0;
            if (!s->fit.joined && own>count && s->fit.wide<room.widest && lines>(own+.5)*size) { s->fit.joined=1; continue; }
            // A line above the screen isn't there at all, so one that is this near to its edge may not be the first.
            if (lines>high || b.y0<.75*size*s->fit.small) {
                // Too many lines. First they get wider again, and only then smaller.
                if (s->fit.wide<room.widest) s->fit.wide=FFMIN(room.widest,s->fit.wide*1.25);
                else if (s->fit.small>.05) s->fit.small=FFMAX(.05,s->fit.small*av_clipd(sqrt(high/lines),.6,.95));
                else break;
            } else if (broad>room.widest+size*.2 && s->fit.small>.05) s->fit.small=FFMAX(.05,s->fit.small*av_clipd(room.widest/broad,.6,.97));
            else break;
        }
    } else RENDER();
#undef RENDER
    if (b.x1<=b.x0) print=0;
    if (!differs(part,print ? list : NULL,print,fresh)) return 0;
    if (!print || !paint(s,list,&part->canvas,&part->size,&part->rect)) { part->rect.data=NULL; return 1; }
    smpv_rect *r=&part->rect;
    // The box around letters, or their edge, is part of what has to fit. Lines stand on the same height whatever letters they have.
    r->x+=rint(middle_of(s,room,r->w)-s->w/2.);
    r->y+=rint(top_of(s,room,lines)-(foot-lines));
    if (r->h<=s->h) r->y=av_clipd(r->y,0,s->h-r->h);
    if (r->w<=s->w) r->x=av_clipd(r->x,0,s->w-r->w);
    return 1;
}

static int draw_free(smpv_subs *s,int64_t now,int fresh,smpv_rect *rects) {
    const ASS_Track *t=s->track;
    int changed=fresh, counts[2]={0}, *which[2]={calloc((size_t)t->n_events+1,sizeof(int)),calloc((size_t)t->n_events+1,sizeof(int))};
    if (which[0] && which[1]) {
        for (int i=0;i<t->n_events;i++) {
            const ASS_Event *e=t->events+i;
            if (now<e->Start || now>=e->Start+e->Duration) continue;
            const int loose=is_loose(s,e);
            which[loose][counts[loose]++]=i;
        }
        for (int i=0;i<2;i++) if (!counts[i] && s->parts[i].print) { s->parts[i].print=0; s->parts[i].rect.data=NULL; changed=1; }
        if (counts[0]) {
            struct part *part=s->parts;
            struct bounds b;
            const ASS_Image *list=render_some(s,which[0],counts[0],now,NULL,0,0);
            const uint64_t print=look_at(list,&b);
            if (differs(part,list,print,fresh)) {
                changed=1;
                if (!paint(s,list,&part->canvas,&part->size,&part->rect)) part->rect.data=NULL;
            }
        }
        if (counts[1] && draw_loose(s,which[1],counts[1],now,fresh)) changed=1;
    }
    free(which[0]); free(which[1]);
    if (!changed) return -1;
    int count=0;
    for (int i=0;i<2;i++) if (s->parts[i].print && s->parts[i].rect.data) rects[count++]=s->parts[i].rect;
    return count;
}

static int draw_text(smpv_subs *s,int64_t now,smpv_rect *rects) {
    if (s->w<=0 || s->h<=0) return s->fresh=0, -1;
    const int fresh=s->fresh;
    if (fresh) subs_configure(s);
    s->fresh=0;
    dress_lines(s);
    if (s->plain && s->look.fix_timing) now=steady(s,now);
    const int joined=s->said && join_lines(s,now);
    if (s->look.free) return draw_free(s,s->said ? 0 : now,fresh || joined,rects);
    int changed=0;
    ASS_Image *list=ass_render_frame(s->renderer,s->track,s->said ? 0 : now,&changed);
    // Without any lines libass keeps the picture from before to compare with. So it calls a line that comes back unchanged.
    const int bare=s->bare;
    s->bare=!s->track->n_events;
    if (!changed && !fresh && !joined && !bare) return -1;
    return paint(s,list,&s->canvas,&s->canvas_size,rects);
}

static void forget_pictures(smpv_subs *s) {
    for (int i=0;i<s->picture_count;i++) av_free(s->pictures[i].data);
    av_freep(&s->pictures);
    s->picture_count=0;
}

// Blu-ray subtitles say where decoding can begin: the first segment's state is an epoch or acquisition point.
static int can_begin(const smpv_subs *s,int i) {
    if (s->codec->codec_id!=AV_CODEC_ID_HDMV_PGS_SUBTITLE) return s->codec->codec_id==AV_CODEC_ID_DVD_SUBTITLE;
    const struct packet *p=s->packets+i;
    return p->size>=11 && p->data[0]==0x16 && p->data[10]&0xC0;
}

static void decode_picture(smpv_subs *s,int at,int wanted) {
    const struct packet *p=s->packets+at;
    AVPacket *packet=av_packet_alloc();
    AVSubtitle sub={0};
    int got=0;
    // Most don't say how long they stay. After a skip the one that ends them can be missing, so they get a minute, as in mpv.
    if (wanted) { forget_pictures(s); s->until=p->start+(p->duration>0 ? p->duration : 60000); }
    if (packet && av_new_packet(packet,p->size)>=0) {
        memcpy(packet->data,p->data,(size_t)p->size);
        packet->pts=p->start;
        if (avcodec_decode_subtitle2(s->codec,&sub,&got,packet)>=0 && got && wanted) {
            if (sub.end_display_time && sub.end_display_time!=UINT32_MAX && p->duration<=0) s->until=p->start+sub.end_display_time;
            s->pictures=av_calloc(sub.num_rects ?: 1,sizeof *s->pictures);
            const double gain=s->look.gain==1 ? 1 : pow(s->look.gain,1/2.2);
            for (unsigned i=0;s->pictures && i<sub.num_rects;i++) {
                const AVSubtitleRect *r=sub.rects[i];
                if (r->type!=SUBTITLE_BITMAP || r->w<=0 || r->h<=0 || !r->data[0] || !r->data[1]) continue;
                uint8_t *out=av_malloc((size_t)r->w*(size_t)r->h*4);
                if (!out) continue;
                uint8_t table[256][4]={{0}};
                const uint32_t *palette=(const uint32_t *)r->data[1];
                for (int c=0;c<FFMIN(256,r->nb_colors ?: 256);c++) {
                    const uint32_t v=palette[c], a=v>>24;
                    double rgb[3]={v&0xFF,v>>8&0xFF,v>>16&0xFF};       // blue, green, red
                    if (s->look.gray) rgb[0]=rgb[1]=rgb[2]=.114*rgb[0]+.587*rgb[1]+.299*rgb[2];
                    for (int k=0;k<3;k++) table[c][k]=(uint8_t)lrint(FFMIN(255,rgb[k]*gain)*a/255);
                    table[c][3]=(uint8_t)a;
                }
                for (int y=0;y<r->h;y++) for (int x=0;x<r->w;x++) memcpy(out+((size_t)y*(size_t)r->w+(size_t)x)*4,table[r->data[0][y*r->linesize[0]+x]],4);
                s->pictures[s->picture_count++]=(struct picture){r->x,r->y,r->w,r->h,r->w,r->h,out};
            }
        }
        avsubtitle_free(&sub);
    }
    av_packet_free(&packet);
}

// Pictures can't break into more lines. They stay on the screen, and get smaller where they are too large for it.
struct placed { double left,top,xscale,yscale,grow,line; };
static int place_pictures(const smpv_subs *s,smpv_rect *rects,int count,int frame_h,struct placed as) {
    double x0=1e9,y0=1e9,x1=-1e9,y1=-1e9;
    for (int i=0;i<count;i++) {
        const struct picture *p=s->pictures+i;
        const double w=p->w*as.xscale*as.grow, h=p->h*as.yscale*as.grow, x=as.left+(p->x+p->w/2)*as.xscale-w/2, y=as.top+(p->y+p->h/2)*as.yscale-h/2;
        rects[i]=(smpv_rect){x,y,w,h,p->width,p->height,p->width*4,p->data};
        if (p->y<frame_h/2) { rects[i].y=FFMAX(0,FFMIN(y,s->h-h)); continue; }      // what is at the top is no speech
        x0=FFMIN(x0,x); y0=FFMIN(y0,y); x1=FFMAX(x1,x+w); y1=FFMAX(y1,y+h);
    }
    if (x1<=x0 || y1<=y0) return count;
    const struct room room=room_for(s,as.line);
    const double small=FFMIN(1,FFMIN(room.widest/(x1-x0),FFMAX(as.line,room.bottom-room.top)/(y1-y0)));
    const double wide=(x1-x0)*small, high=(y1-y0)*small, x=rint(middle_of(s,room,wide)-wide/2), y=rint(top_of(s,room,high));
    for (int i=0;i<count;i++) if (s->pictures[i].y>=frame_h/2) {
        smpv_rect *r=rects+i;
        r->x=x+(r->x-x0)*small; r->y=y+(r->y-y0)*small; r->w*=small; r->h*=small;
    }
    return count;
}

static int draw_pictures(smpv_subs *s,int64_t now,smpv_rect *rects,int most) {
    int at=-1;
    for (int low=0,high=s->count-1;low<=high;) {
        const int middle=(low+high)/2;
        if (s->packets[middle].start<=now) { at=middle; low=middle+1; } else high=middle-1;
    }
    int changed=s->fresh;
    s->fresh=0;
    if (at!=s->shown || s->shown<0) {
        if (at<0) { if (s->picture_count) changed=1; forget_pictures(s); }
        else {
            int from=s->shown>=0 && at>s->shown && at-s->shown<=16 ? s->shown+1 : -1;
            if (from<0) {
                from=at;
                while (from>0 && at-from<96 && !can_begin(s,from)) from--;
                avcodec_flush_buffers(s->codec);
            }
            for (int i=from;i<=at;i++) decode_picture(s,i,i==at);
            changed=1;
        }
        s->shown=at;
    }
    int count=at>=0 && now<s->until ? FFMIN(most,s->picture_count) : 0;
    if (!changed && count==s->drawn) return -1;
    s->drawn=count;
    int frame_w=s->codec->width ?: s->video_w, frame_h=s->codec->height ?: s->video_h;
    const int disc=s->codec->codec_id==AV_CODEC_ID_HDMV_PGS_SUBTITLE;
    if (frame_w<=0 || frame_h<=0) { frame_w=disc ? 1920 : 720; frame_h=disc ? 1080 : 576; }
    const double wide=s->w-s->left-s->right, tall=s->h-s->top-s->bottom;
    const double yscale=tall/frame_h, xscale=disc ? yscale : wide/frame_w;
    const double left=s->left+(wide-frame_w*xscale)/2, lift=(moves(s) ? 100-s->look.pos : FFMAX(0,96-s->look.pos))/100.*s->h;   // 96 is where nobody moved them
    const double grow=s->plain || s->look.override ? s->look.scale : 1;
    if (s->look.free) return place_pictures(s,rects,count,frame_h,(struct placed){left,s->top,xscale,yscale,grow,.072*tall*s->look.scale});
    for (int i=0;i<count;i++) {
        const struct picture *p=s->pictures+i;
        const double w=p->w*xscale*grow, h=p->h*yscale*grow, x=left+(p->x+p->w/2)*xscale-w/2;
        double y=s->top+(p->y+p->h/2)*yscale-h/2;
        if (p->y>=frame_h/2) y-=lift;          // what is at the top is no speech
        y=FFMAX(0,FFMIN(y,s->h-h));
        rects[i]=(smpv_rect){x,y,w,h,p->width,p->height,p->width*4,p->data};
    }
    return count;
}

int smpv_subs_draw(smpv_subs *s,int64_t now,smpv_rect *rects,int most) {
    return s->kind==SMPV_PICTURES ? draw_pictures(s,now,rects,most) : draw_text(s,now,rects);
}

void smpv_subs_clear(smpv_subs *s) {
    if (s->track) ass_flush_events(s->track);
    if (s->said) ass_flush_events(s->said);
    s->which=0; s->looked=0;
    for (int i=0;i<s->count;i++) av_free(s->packets[i].data);
    s->count=0; s->held=0; s->shown=-1; s->fresh=1;
}

void smpv_subs_close(smpv_subs *s) {
    if (!s) return;
    if (s->track) ass_free_track(s->track);
    if (s->said) ass_free_track(s->said);
    if (s->renderer) ass_renderer_done(s->renderer);
    if (s->library) ass_library_done(s->library);
    avcodec_free_context(&s->codec);
    forget_pictures(s);
    for (int i=0;i<s->count;i++) av_free(s->packets[i].data);
    free(s->packets); free(s->canvas); free(s->parts[0].canvas); free(s->parts[1].canvas); free(s->font); free(s->family); free(s->dressed);
    free(s);
}
