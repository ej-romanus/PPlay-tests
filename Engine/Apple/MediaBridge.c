#include "MediaBridge.h"
#include "SpokenStyles.h"
#include <ass/ass.h>
#include <errno.h>
#include <iconv.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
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

smpv_sound *smpv_sound_open(const char *name,const uint8_t *priv,int size,int rate,int channels,int bits) {
    const AVCodec *codec=avcodec_find_decoder(sound_codec(name,bits));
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
    if (channels>0) av_channel_layout_default(&s->codec->ch_layout,channels);
    if (!strncmp(name,"A_FF/",5) && size>=8 && priv) {
        s->codec->block_align=(int)((uint32_t)priv[0]<<24|(uint32_t)priv[1]<<16|(uint32_t)priv[2]<<8|priv[3]);
        s->codec->bit_rate=(uint32_t)priv[4]<<24|(uint32_t)priv[5]<<16|(uint32_t)priv[6]<<8|priv[7];
        priv+=8; size-=8;
    }
    if (size>0 && priv) {
        s->codec->extradata=av_mallocz((size_t)size+AV_INPUT_BUFFER_PADDING_SIZE);
        if (!s->codec->extradata) goto fail;
        memcpy(s->codec->extradata,priv,(size_t)size);
        s->codec->extradata_size=size;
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
    uint64_t mask=from->order==AV_CHANNEL_ORDER_NATIVE ? from->u.mask : 0;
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

// ---- Subtitles ----

struct picture { double x,y,w,h; int width,height; uint8_t *data; };
struct packet { int64_t start,duration; int size; uint8_t *data; };

struct smpv_subs {
    int kind,plain;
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

void smpv_subs_add(smpv_subs *s,const uint8_t *data,int size,int64_t start,int64_t duration) {
    if (size<=0) return;
    if (s->kind==SMPV_PICTURES) { keep_packet(s,data,size,start,duration); return; }
    for (int i=0;s->headed && i<2;i++) {
        const uint8_t *end=memchr(data,'\n',(size_t)size);
        if (!end) return;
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
            char *words=s->plain && s->kind==SMPV_STYLED ? only_words(line) : NULL;
            if (s->plain && s->kind==SMPV_STYLED && !words) continue;
            ass_process_chunk(s->said ?: s->track,words ?: line,(int)strlen(words ?: line),start,duration<0 ? 5000 : duration);
            free(words);
        }
    }
    avsubtitle_free(&sub);
    av_packet_free(&packet);
}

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

smpv_subs *smpv_subs_file(const uint8_t *data,int64_t size,const char *name,int plain,const char *fonts,const char *family) {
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
                smpv_subs_add(s,packet->data,packet->size,start,packet->duration>0 ? av_rescale_q(packet->duration,stream->time_base,ms) : -1);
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
// The sample tells which letters it has. It can be more than the text itself.
static char *as_utf8(const uint8_t *data,int64_t size,const char *sample,int64_t sampled,int64_t *length) {
    char from[64]="";
    if (size>1 && data[0]==0xFF && data[1]==0xFE) strcpy(from,"UTF-16LE");
    else if (size>1 && data[0]==0xFE && data[1]==0xFF) strcpy(from,"UTF-16BE");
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
    ass_set_use_margins(r,look->margins);
    // Signs with a place of their own stay there, and what people say goes up by as much as the viewer moved it.
    ass_set_line_position(r,moves(s) ? 100-look->pos : FFMAX(look->covered,96-look->pos));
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
    for (int i=0;i<all->n_events;i++) {
        const ASS_Event *e=all->events+i;
        if (now<e->Start || now>=e->Start+e->Duration) continue;
        which=(which^(uint64_t)(i+1))*1099511628211u;
        size+=strlen(e->Text)+2;
    }
    if (which==s->which) return 0;
    s->which=which;
    ass_flush_events(s->track);
    if (size==1) return 1;
    char *text=malloc(size), *to=text;
    if (!text) return 1;
    for (int i=0;i<all->n_events;i++) {
        const ASS_Event *e=all->events+i;
        if (now<e->Start || now>=e->Start+e->Duration) continue;
        if (to!=text) { memcpy(to,"\\N",2); to+=2; }
        const size_t n=strlen(e->Text);
        memcpy(to,e->Text,n); to+=n;
    }
    *to=0;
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

static int draw_text(smpv_subs *s,int64_t now,smpv_rect *rect) {
    if (s->w<=0 || s->h<=0) return s->fresh=0, -1;
    const int fresh=s->fresh;
    if (fresh) subs_configure(s);
    s->fresh=0;
    dress_lines(s);
    if (s->plain && s->look.fix_timing) now=steady(s,now);
    const int joined=s->said && join_lines(s,now);
    int changed=0;
    ASS_Image *list=ass_render_frame(s->renderer,s->track,s->said ? 0 : now,&changed);
    // Without any lines libass keeps the picture from before to compare with. So it calls a line that comes back unchanged.
    const int bare=s->bare;
    s->bare=!s->track->n_events;
    if (!changed && !fresh && !joined && !bare) return -1;
    const int matrix=s->track->YCbCrMatrix, old=!s->plain && s->look.bt709 && (matrix==YCBCR_DEFAULT || matrix==YCBCR_BT601_TV);
    int x0=INT_MAX,y0=INT_MAX,x1=0,y1=0;
    for (ASS_Image *i=list;i;i=i->next) if (i->w>0 && i->h>0 && (i->color&0xFF)!=0xFF) {
        x0=FFMIN(x0,i->dst_x); y0=FFMIN(y0,i->dst_y); x1=FFMAX(x1,i->dst_x+i->w); y1=FFMAX(y1,i->dst_y+i->h);
    }
    if (x1<=x0 || y1<=y0) return 0;
    const int w=x1-x0, h=y1-y0, stride=(w*4+63)&~63;
    const size_t size=(size_t)stride*(size_t)h;
    if (size>s->canvas_size) {
        free(s->canvas);
        s->canvas=malloc(size);
        s->canvas_size=s->canvas ? size : 0;
        if (!s->canvas) return 0;
    }
    memset(s->canvas,0,size);
    for (ASS_Image *i=list;i;i=i->next) {
        if (i->w<=0 || i->h<=0) continue;
        const uint32_t colour=dimmed(old ? corrected(i->color) : i->color,s->look.gain), a=255-(colour&0xFF);
        if (!a) continue;
        const uint32_t r=colour>>24, g=colour>>16&0xFF, b=colour>>8&0xFF;
        for (int y=0;y<i->h;y++) {
            const uint8_t *restrict from=i->bitmap+(ptrdiff_t)y*i->stride;
            uint8_t *restrict to=s->canvas+(size_t)(i->dst_y-y0+y)*(size_t)stride+(size_t)(i->dst_x-x0)*4;
            for (int x=0;x<i->w;x++) {
                const uint32_t k=(from[x]*a*257+32896)>>16, left=255-k;           // the exact quotient by 255
                to[x*4]=(uint8_t)((b*k+to[x*4]*left+127)*257>>16);
                to[x*4+1]=(uint8_t)((g*k+to[x*4+1]*left+127)*257>>16);
                to[x*4+2]=(uint8_t)((r*k+to[x*4+2]*left+127)*257>>16);
                to[x*4+3]=(uint8_t)((255*k+to[x*4+3]*left+127)*257>>16);
            }
        }
    }
    *rect=(smpv_rect){x0,y0,w,h,w,h,stride,s->canvas};
    return 1;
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
    free(s->packets); free(s->canvas); free(s->font); free(s->family); free(s->dressed);
    free(s);
}
