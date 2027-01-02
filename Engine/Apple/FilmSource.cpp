#include "FilmSource.h"
#include "AnnexB.h"
#include <chrono>
#include <deque>
#include <map>
#include <tuple>
extern "C" {
#include <libavcodec/avcodec.h>
#include <libavcodec/bsf.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/dict.h>
#include <libavutil/dovi_meta.h>
#include <libavutil/mem.h>
#include <libavutil/pixdesc.h>
}

namespace film {
namespace {
constexpr AVRational kTicks={1,90000};
constexpr int64_t kSecond=90000;                     // ticks
constexpr double kUsualPiece=6, kShortest=2.5;       // seconds
constexpr double kLivePiece=2, kLiveKept=300, kDay=86400;
constexpr int64_t kNever=INT64_MAX;

struct Free {
    void operator()(AVFormatContext *c) const { avformat_close_input(&c); }
    void operator()(AVIOContext *c) const { if (c) av_freep(&c->buffer); avio_context_free(&c); }
    void operator()(AVPacket *p) const { av_packet_free(&p); }
    void operator()(AVBSFContext *b) const { av_bsf_free(&b); }
};
using Packet=std::unique_ptr<AVPacket,Free>;

mkv::Bytes bytes(const void *p,int n) { return p && n>0 ? mkv::bytes((const uint8_t *)p,(size_t)n) : mkv::Bytes{}; }
std::string said(const AVDictionary *d,const char *name) {
    const AVDictionaryEntry *e=av_dict_get(d,name,nullptr,0);
    return e && e->value ? e->value : "";
}

const char *subtitleName(const AVCodecParameters *p) {
    switch (p->codec_tag) {
        case MKTAG('w','v','t','t'): return "S_MP4/wvtt";
        case MKTAG('s','t','p','p'): return "S_MP4/stpp";
        case MKTAG('c','6','0','8'): return "S_MP4/c608";
    }
    switch (p->codec_id) {
        case AV_CODEC_ID_SUBRIP: case AV_CODEC_ID_TEXT: case AV_CODEC_ID_MOV_TEXT: return "S_TEXT/UTF8";
        case AV_CODEC_ID_ASS: case AV_CODEC_ID_SSA: return "S_TEXT/ASS";
        case AV_CODEC_ID_WEBVTT: return "D_WEBVTT/SUBTITLES";
        case AV_CODEC_ID_HDMV_PGS_SUBTITLE: return "S_HDMV/PGS";
        case AV_CODEC_ID_DVD_SUBTITLE: return "S_VOBSUB";
        case AV_CODEC_ID_DVB_SUBTITLE: return "S_DVBSUB";
        default: return nullptr;
    }
}
const char *soundName(enum AVCodecID id) {
    switch (id) {
        case AV_CODEC_ID_AAC: return "A_AAC";
        case AV_CODEC_ID_AC3: return "A_AC3";
        case AV_CODEC_ID_EAC3: return "A_EAC3";
        case AV_CODEC_ID_TRUEHD: return "A_TRUEHD";
        case AV_CODEC_ID_MLP: return "A_MLP";
        case AV_CODEC_ID_DTS: return "A_DTS";
        case AV_CODEC_ID_OPUS: return "A_OPUS";
        case AV_CODEC_ID_VORBIS: return "A_VORBIS";
        case AV_CODEC_ID_FLAC: return "A_FLAC";
        case AV_CODEC_ID_MP3: return "A_MPEG/L3";
        case AV_CODEC_ID_MP2: return "A_MPEG/L2";
        case AV_CODEC_ID_MP1: return "A_MPEG/L1";
        default: return nullptr;
    }
}

struct Stream {
    int track=-1;                    // place in tracks, or -1 for one that isn't handed on
    bool annexB=false;               // pictures with start codes
    bool hevc=false;
    bool counts=false;               // the pictures' times are counted, and only led by what the file says
    bool whole=false;                // its packets were handed on ahead
    std::unique_ptr<AVBSFContext,Free> filter;
    int64_t last=AV_NOPTS_VALUE;     // when what came before ends, for packets without a time
};

struct Reading : Source {
    Address address;                                 // of what isn't one file
    std::unique_ptr<Input> bytes;
    std::unique_ptr<AVIOContext,Free> io;
    std::unique_ptr<AVFormatContext,Free> file;
    uint64_t at=0;
    Wanted wanted;                                   // of whoever reads now
    bool lost=false;                                 // bytes were wanted and didn't come
    std::vector<Stream> streams;
    int picture=-1;
    bool streamed=false;                             // MPEG, made for sending: no list of places, and none needed to start anywhere
    bool clustered=false;                            // an MKV. One without a list can only be started at a cluster
    int64_t zero=0;                                  // when the film starts, in ticks
    std::vector<int64_t> marks;                      // each piece's keyframe, by the file's own list
    bool listsShown=false;                           // which says when they are shown, not when they are decoded
    struct Known { int64_t byte,tick; };
    std::map<int64_t,int64_t> known;                 // where in the file which time was seen, for files without a list
    std::map<int64_t,int64_t> starts;                // and where the keyframes are that were seen, by tick

    // Whose turn it is
    std::mutex lock;
    std::condition_variable changed;
    std::vector<size_t> waiting;
    bool busy=false;
    // Where reading stands
    size_t next=SIZE_MAX;
    int64_t apart=0;                                 // the longest from one keyframe to the next, in ticks, as far as known
    bool begun=true;                                 // the next piece's first keyframe is what comes next, or has been
    std::deque<int64_t> lately;                      // when the last pictures are shown
    std::deque<Packet> kept;                         // read already, and part of the next piece
    bool found=false;                                // where DASH's list is
    bool ended=false, broken=false;                  // for good, or before its end

    static int fill(void *me,uint8_t *to,int most) {
        auto *r=(Reading *)me;
        const int64_t n=r->bytes->read(r->at,to,(size_t)most,r->wanted);
        if (n<0) { r->lost=true; return AVERROR(EIO); }
        if (!n) return AVERROR_EOF;
        r->at+=(uint64_t)n;
        return (int)n;
    }
    static int64_t move(void *me,int64_t to,int whence) {
        auto *r=(Reading *)me;
        const auto size=(int64_t)r->bytes->size();
        whence&=~AVSEEK_FORCE;
        if (whence==AVSEEK_SIZE) return size ? size : AVERROR(ENOSYS);
        if (whence==SEEK_END && !size) return AVERROR(ENOSYS);
        if (whence==SEEK_CUR) to+=(int64_t)r->at;
        if (whence==SEEK_END) to+=size;
        if (to<0) return AVERROR(EINVAL);
        r->at=(uint64_t)to;
        return to;
    }
    static int stopped(void *me) { auto *r=(Reading *)me; return r->wanted && !r->wanted(); }

    // One part of a film that comes in parts, or their list.
    struct Part { std::unique_ptr<Input> input; uint64_t at=0; Reading *film; };
    static int fillPart(void *me,uint8_t *to,int most) {
        auto *p=(Part *)me;
        const int64_t n=p->input->read(p->at,to,(size_t)most,p->film->wanted);
        if (n<0) { p->film->lost=true; return AVERROR(EIO); }
        if (!n) return AVERROR_EOF;
        p->at+=(uint64_t)n;
        return (int)n;
    }
    static int64_t movePart(void *me,int64_t to,int whence) {
        auto *p=(Part *)me;
        whence&=~AVSEEK_FORCE;
        if (whence==AVSEEK_SIZE) return p->input->size() ? (int64_t)p->input->size() : AVERROR(ENOSYS);
        if (whence==SEEK_CUR) to+=(int64_t)p->at;
        else if (whence!=SEEK_SET) return AVERROR(ENOSYS);
        if (to<0) return AVERROR(EINVAL);
        p->at=(uint64_t)to;
        return to;
    }
    static int openPart(AVFormatContext *c,AVIOContext **io,const char *url,int flags,AVDictionary **options) {
        auto *film=(Reading *)c->opaque;
        if (flags&AVIO_FLAG_WRITE) return AVERROR(EPERM);
        auto number=[&](const char *name) { const auto *e=options ? av_dict_get(*options,name,nullptr,0) : nullptr; return e ? strtoll(e->value,nullptr,10) : 0; };
        auto input=film->address.open(url,number("offset"),number("end_offset"));
        if (!input) return AVERROR(EIO);
        // The list's parts are named from where the list really is. Later on FFmpeg still holds on to the old name.
        if (!film->found) {
            film->found=true;
            if (char *there=input->url.empty() ? nullptr : av_strdup(input->url.c_str())) { av_free(c->url); c->url=there; }
        }
        auto *buffer=(uint8_t *)av_malloc(64<<10);
        auto *part=new Part{std::move(input),0,film};
        *io=buffer ? avio_alloc_context(buffer,64<<10,0,part,fillPart,nullptr,movePart) : nullptr;
        if (*io) return 0;
        av_free(buffer);
        delete part;
        return AVERROR(ENOMEM);
    }
    static int closePart(AVFormatContext *,AVIOContext *io) {
        if (!io) return 0;
        delete (Part *)io->opaque;
        av_freep(&io->buffer);
        avio_context_free(&io);
        return 0;
    }

    std::string begin() {
        AVFormatContext *c=avformat_alloc_context();
        if (!c) return "No memory";
        c->interrupt_callback={stopped,this};
        AVDictionary *options=nullptr;
        av_dict_set(&options,"scan_all_pmts","0",0);
        const AVInputFormat *kind=nullptr;
        const char *url="";
        if (address.list) {
            c->opaque=this; c->io_open=openPart; c->io_close2=closePart;
            kind=av_find_input_format("dash");
            url=address.url.c_str();
        } else if (!bytes) {
            url=address.url.c_str();
            // Without these FFmpeg waits for a silent server for ever. Microseconds.
            av_dict_set(&options,"rw_timeout","15000000",0);
            if (address.url.compare(0,4,"rtsp")==0) {
                av_dict_set(&options,"timeout","15000000",0);
                // The other way loses pictures on Wi-Fi, and most routers don't let it in.
                av_dict_set(&options,"rtsp_flags","prefer_tcp",0);
            }
            av_dict_set(&options,"tls_verify",address.trusts ? "0" : "1",0);
            if (!address.authorities.empty()) av_dict_set(&options,"ca_file",address.authorities.c_str(),0);
        } else {
            auto *buffer=(uint8_t *)av_malloc(256<<10);
            io.reset(buffer ? avio_alloc_context(buffer,256<<10,0,this,fill,nullptr,bytes->size() ? move : nullptr) : nullptr);
            if (!io) { av_free(buffer); avformat_free_context(c); return "No memory"; }
            c->pb=io.get();
            c->flags|=AVFMT_FLAG_CUSTOM_IO;
        }
        const int bad=avformat_open_input(&c,url,kind,&options);
        av_dict_free(&options);
        if (bad<0) return lost ? "The stream could not be read" : "This isn’t a film that can be read";
        file.reset(c);
        container=c->iformat->name;
        streamed=container.compare(0,4,"mpeg")==0 || (container=="flv" && (!c->nb_streams || avformat_index_get_entries_count(c->streams[0])<2));
        clustered=container.find("matroska")!=std::string::npos;
        const bool listed=container.find("mp4")!=std::string::npos || clustered || address.list;
        if (address.list) pick();
        c->probesize=listed ? 2<<20 : 6<<20;
        // RTMP and RTSP come no faster than they play, and say what they are ahead.
        c->max_analyze_duration=(listed ? 1 : bytes ? 5 : 2)*(int64_t)AV_TIME_BASE;
        if (avformat_find_stream_info(c,nullptr)<0) return "This film’s tracks could not be read";
        return describe();
    }

    // DASH offers the same film in many sizes. The best that can be handed on as it is, and each sound once.
    void pick() {
        AVFormatContext *c=file.get();
        AVStream *best=nullptr;
        std::map<std::pair<std::string,int>,AVStream *> sounds;
        auto rate=[](const AVStream *s) {
            const auto *e=av_dict_get(s->metadata,"variant_bitrate",nullptr,0);
            return e ? strtoll(e->value,nullptr,10) : (long long)s->codecpar->bit_rate;
        };
        auto worth=[&](const AVStream *s) {
            const auto *p=s->codecpar;
            const bool known=p->codec_id==AV_CODEC_ID_HEVC || p->codec_id==AV_CODEC_ID_H264;
            return std::make_tuple(known,(long long)p->width*p->height,rate(s));
        };
        for (unsigned i=0;i<c->nb_streams;i++) {
            AVStream *s=c->streams[i];
            const auto type=s->codecpar->codec_type;
            if (type==AVMEDIA_TYPE_VIDEO) {
                if (!best || worth(s)>worth(best)) { if (best) best->discard=AVDISCARD_ALL; best=s; } else s->discard=AVDISCARD_ALL;
            } else if (type==AVMEDIA_TYPE_AUDIO) {
                AVStream *&one=sounds[{said(s->metadata,"language"),(int)s->codecpar->codec_id}];
                if (!one || rate(s)>rate(one)) { if (one) one->discard=AVDISCARD_ALL; one=s; } else s->discard=AVDISCARD_ALL;
            }
        }
    }

    std::string describe() {
        AVFormatContext *c=file.get();
        for (unsigned i=0;i<c->nb_streams;i++) {
            const AVStream *s=c->streams[i];
            const auto *p=s->codecpar;
            if (p->codec_type!=AVMEDIA_TYPE_VIDEO || s->discard==AVDISCARD_ALL || s->disposition&(AV_DISPOSITION_ATTACHED_PIC|AV_DISPOSITION_TIMED_THUMBNAILS) || p->width<=0 || p->height<=0) continue;
            // The film's poster can come first.
            auto still=[](const AVStream *one) { return one->codecpar->codec_id==AV_CODEC_ID_MJPEG || one->codecpar->codec_id==AV_CODEC_ID_PNG; };
            if (picture<0 || (still(c->streams[picture]) && !still(s))) picture=(int)i;
        }
        if (picture<0) return "There is no picture in this file";
        duration=c->duration>0 ? c->duration/(double)AV_TIME_BASE : 0;
        // Some were never finished, and FFmpeg then guesses by the size.
        if (clustered && (duration<=0 || c->duration_estimation_method==AVFMT_DURATION_FROM_BITRATE)) duration=ending();
        // Only what isn't a file can be live. A file without a length isn't whole.
        if (duration<=0 && (address.list || !bytes || !bytes->size())) { live=true; streamed=false; duration=kDay; }
        if (duration<=0 || duration>1e6) return "This film doesn’t say how long it is";
        if (bytes && !bytes->size() && !live) return "This server doesn’t say how long the film is";
        zero=c->start_time!=AV_NOPTS_VALUE ? av_rescale_q(c->start_time,AV_TIME_BASE_Q,kTicks) : 0;
        streams.resize(c->nb_streams);
        add(picture);
        for (unsigned i=0;i<c->nb_streams;i++) if ((int)i!=picture && c->streams[i]->discard!=AVDISCARD_ALL) add((int)i);
        for (unsigned i=0;i<c->nb_streams;i++) if (streams[i].track<0) c->streams[i]->discard=AVDISCARD_ALL;
        for (unsigned i=0;i<c->nb_chapters;i++) {
            const AVChapter *one=c->chapters[i];
            const int64_t start=av_rescale_q(one->start,one->time_base,{1,1000000000})-av_rescale_q(zero,kTicks,{1,1000000000});
            chapters.push_back({(uint64_t)std::max<int64_t>(0,start),said(one->metadata,"title")});
        }
        for (unsigned i=0;i<c->nb_streams;i++) if (streams[i].track>=0 && tracks[(size_t)streams[i].track].codec=="S_MP4/stpp") readWhole((int)i);
        return "";
    }

    void readWhole(int i) {
        AVStream *s=file->streams[i];
        const int count=avformat_index_get_entries_count(s);
        int64_t size=0;
        for (int k=0;k<count;k++) size+=std::max(0,avformat_index_get_entry(s,k)->size);
        if (!count || duration/count<12 || size>(4<<20)) return;
        const int64_t back=avio_tell(file->pb);
        std::vector<Whole> all;
        for (int k=0;k<count;k++) {
            const AVIndexEntry *e=avformat_index_get_entry(s,k);
            const int64_t start=ticks(e->timestamp,i), end=k+1<count ? ticks(avformat_index_get_entry(s,k+1)->timestamp,i) : llround(duration*90000);
            mkv::Bytes data((size_t)std::max(0,e->size),'\0');
            if (data.empty() || end<=start) continue;
            if (avio_seek(file->pb,e->pos,SEEK_SET)<0 || avio_read(file->pb,(uint8_t *)&data[0],e->size)!=e->size) { all.clear(); break; }
            all.push_back({(size_t)streams[(size_t)i].track,std::max<int64_t>(0,start),end-std::max<int64_t>(0,start),std::move(data)});
        }
        avio_seek(file->pb,back,SEEK_SET);
        streams[(size_t)i].whole=!all.empty();
        for (auto &one : all) whole.push_back(std::move(one));
    }

    // How many speakers have a name, and then the number of each. None if the file doesn't say all of them.
    static mkv::Bytes speakers(const AVChannelLayout &all) {
        mkv::Bytes names;
        if (all.order==AV_CHANNEL_ORDER_NATIVE || all.order==AV_CHANNEL_ORDER_CUSTOM)
            for (int i=0;i<all.nb_channels && i<64;i++) {
                const int one=av_channel_layout_channel_from_index(&all,(unsigned)i);
                if (one<0 || one>63) return mkv::Bytes(1,'\0');
                names+=(char)one;
            }
        return (int)names.size()==all.nb_channels ? (char)names.size()+names : mkv::Bytes(1,'\0');
    }

    void add(int i) {
        const AVStream *s=file->streams[i];
        const AVCodecParameters *p=s->codecpar;
        mkv::Track t;
        t.number=(uint64_t)i+1;
        t.language=said(s->metadata,"language");
        if (t.language.empty()) t.language="und";
        t.name=said(s->metadata,"title");
        t.usual=s->disposition&AV_DISPOSITION_DEFAULT;
        t.forced=s->disposition&AV_DISPOSITION_FORCED;
        t.commentary=s->disposition&AV_DISPOSITION_COMMENT;
        t.deaf=s->disposition&AV_DISPOSITION_HEARING_IMPAIRED;
        t.described=s->disposition&AV_DISPOSITION_VISUAL_IMPAIRED;
        t.original=s->disposition&AV_DISPOSITION_ORIGINAL;
        t.priv=film::bytes(p->extradata,p->extradata_size);
        const char *own=avcodec_get_name(p->codec_id);
        Stream &stream=streams[(size_t)i];
        if (p->codec_type==AVMEDIA_TYPE_VIDEO) {
            // The only other one that means anything is Dolby Vision's second layer.
            if (i!=picture && (p->codec_id!=AV_CODEC_ID_HEVC || s->disposition&AV_DISPOSITION_ATTACHED_PIC)) return;
            describePicture(t,s,stream);
            t.type=1;
            if (i==picture) copies=canCopy(t);
            else if (t.priv.empty()) return;
        } else if (p->codec_type==AVMEDIA_TYPE_AUDIO) {
            t.type=2;
            t.rate=p->sample_rate; t.channels=(unsigned)std::max(0,p->ch_layout.nb_channels); t.bits=(unsigned)std::max(p->bits_per_raw_sample,p->bits_per_coded_sample);
            if (p->codec_id==AV_CODEC_ID_NONE || !t.channels || p->sample_rate<=0) return;
            if (const char *name=soundName(p->codec_id)) t.codec=name;
            else {
                // Only our own decoder reads this. Some kinds need to know more than an MKV says.
                t.codec=mkv::Bytes("A_FF/")+own;
                t.priv=mkv::Box().u32((uint32_t)p->block_align).u32((uint32_t)std::min<int64_t>(p->bit_rate,INT32_MAX)).raw(speakers(p->ch_layout)).raw(t.priv).d;
            }
            if (p->codec_id==AV_CODEC_ID_FLAC && t.priv.size()==34) t.priv=mkv::Bytes("fLaC\x80\0\0\x22",8)+t.priv;
            if (p->codec_id==AV_CODEC_ID_OPUS && p->initial_padding>0) t.delay=(uint64_t)llround(p->initial_padding*1e9/48000);
        } else if (p->codec_type==AVMEDIA_TYPE_SUBTITLE || (p->codec_type==AVMEDIA_TYPE_DATA && p->codec_tag==MKTAG('w','v','t','t'))) {
            t.type=17;
            const char *name=subtitleName(p);
            t.codec=name ? mkv::Bytes(name) : mkv::Bytes("S_FF/")+own;
            if (p->codec_id==AV_CODEC_ID_HDMV_PGS_SUBTITLE) {
                // Discs send one picture in several packets.
                AVBSFContext *filter=nullptr;
                const AVBitStreamFilter *kind=av_bsf_get_by_name("pgs_frame_merge");
                if (kind && av_bsf_alloc(kind,&filter)>=0) {
                    stream.filter.reset(filter);
                    filter->time_base_in=s->time_base;
                    if (avcodec_parameters_copy(filter->par_in,p)<0 || av_bsf_init(filter)<0) stream.filter.reset();
                }
            }
        } else return;
        stream.track=(int)tracks.size();
        tracks.push_back(std::move(t));
    }

    void describePicture(mkv::Track &t,const AVStream *s,Stream &stream) {
        const AVCodecParameters *p=s->codecpar;
        t.width=(unsigned)p->width; t.height=(unsigned)p->height;
        const AVRational shape=s->sample_aspect_ratio.num ? s->sample_aspect_ratio : p->sample_aspect_ratio;
        if (shape.num>0 && shape.den>0 && shape.num!=shape.den) {
            t.displayWidth=(unsigned)av_rescale(p->width,shape.num,shape.den); t.displayHeight=t.height;
        }
        t.primaries=(unsigned)p->color_primaries; t.transfer=(unsigned)p->color_trc; t.matrix=(unsigned)p->color_space;
        t.range=p->color_range==AVCOL_RANGE_JPEG ? 2 : p->color_range==AVCOL_RANGE_MPEG ? 1 : 0;
        // On discs several small pictures share a packet, and FFmpeg can't say which one its time belongs to.
        stream.counts=container=="mpeg" && (p->codec_id==AV_CODEC_ID_MPEG2VIDEO || p->codec_id==AV_CODEC_ID_MPEG1VIDEO);
        t.undated=stream.counts || (container=="avi" && p->codec_id!=AV_CODEC_ID_AV1);
        t.interlaced=p->field_order!=AV_FIELD_UNKNOWN && p->field_order!=AV_FIELD_PROGRESSIVE;
        const AVRational rate=s->avg_frame_rate.num>0 && s->avg_frame_rate.den>0 ? s->avg_frame_rate : s->r_frame_rate;
        if (rate.num>0 && rate.den>0 && av_q2d(rate)<=240) t.defaultDuration=(uint64_t)av_rescale(1000000000,rate.den,rate.num);
        const bool hevc=p->codec_id==AV_CODEC_ID_HEVC, avc=p->codec_id==AV_CODEC_ID_H264;
        t.codec=hevc ? "V_MPEGH/ISO/HEVC" : avc ? "V_MPEG4/ISO/AVC" : p->codec_id==AV_CODEC_ID_AV1 ? "V_AV1" : mkv::Bytes("V_FF/")+avcodec_get_name(p->codec_id);
        stream.hevc=hevc;
        if ((hevc || avc) && annexb::is(p->extradata,(size_t)p->extradata_size)) {
            stream.annexB=true;
            t.priv=annexb::setup(p->extradata,(size_t)p->extradata_size,hevc);
        }
        const AVPacketSideData *dolby=av_packet_side_data_get(p->coded_side_data,p->nb_coded_side_data,AV_PKT_DATA_DOVI_CONF);
        if (dolby && dolby->size>=sizeof(AVDOVIDecoderConfigurationRecord)) {
            const auto *d=(const AVDOVIDecoderConfigurationRecord *)dolby->data;
            t.dolby=mkv::Box().u8(d->dv_version_major).u8(d->dv_version_minor).u8(d->dv_profile<<1|d->dv_level>>5)
                .u8((d->dv_level&31)<<3|d->rpu_present_flag<<2|d->el_present_flag<<1|d->bl_present_flag).u8(d->dv_bl_signal_compatibility_id<<4).d;
        }
    }

    // Their setup has to be known, and every picture's time.
    bool canCopy(const mkv::Track &t) const {
        if (t.codec.compare(0,5,"V_FF/")==0 || t.priv.size()<4) return false;
        return !t.undated;
    }

    // ---- Where the pieces start

    int64_t ticks(int64_t time,int stream) const { return av_rescale_q(time,file->streams[stream]->time_base,kTicks)-zero; }

    std::string index(double near,const Wanted &go) override {
        wanted=go;
        AVStream *s=file->streams[picture];
        // How far apart the keyframes are can be seen anywhere, and what is read here is played next.
        const bool away=streamed && !clustered && !live && near>10 && near<duration-30 && bytes && bytes->size();
        // Far enough before it for a keyframe, but in the largest films a second is 15 MB.
        if (away && !search(llround((near-std::clamp((24<<20)*duration/(double)bytes->size(),2.,6.))*kSecond))) return "The stream could not be read";
        // An MKV's list is only read once someone looks for a place. MPEG streams have none, just what was seen so far.
        if (clustered) av_seek_frame(file.get(),picture,s->start_time!=AV_NOPTS_VALUE ? s->start_time : 0,AVSEEK_FLAG_BACKWARD);
        if (clustered && lost) {
            // It is at the end, and that can't be had yet.
            lost=false;
            if (!cluster(-kNever/4)) return "The stream could not be read";
        }
        int count=streamed || live || address.list ? 0 : avformat_index_get_entries_count(s);
        // Whoever watches something live wants to see it soon, and what comes in parts comes slowly.
        const int enough=live ? 2 : address.list ? 3 : 4;
        // Without a list, FFmpeg knows the places that went by so far, and the last piece would be all the rest.
        if (clustered && count) if (const AVIndexEntry *e=avformat_index_get_entry(s,count-1); duration-ticks(e->timestamp,picture)/90000.>20) count=0;
        // MP4 lists pictures by when they are decoded. How much later they are shown is the same for almost every keyframe.
        int64_t shown=0;
        double longest=0, before=0;
        int keys=0;
        std::deque<Packet> read;
        while (true) {
            Packet p;
            if (!take(p)) break;
            const bool dated=p->stream_index==picture && p->pts!=AV_NOPTS_VALUE, key=dated && p->flags&AV_PKT_FLAG_KEY;
            const double time=dated ? ticks(p->pts,picture)/90000. : 0;
            if (key) {
                if (!keys && p->dts!=AV_NOPTS_VALUE) shown=p->pts-p->dts;
                if (!keys) for (int i=0;i<count;i++) if (const AVIndexEntry *e=avformat_index_get_entry(s,i); e->flags&AVINDEX_KEYFRAME) {
                    listsShown=e->timestamp==p->pts;
                    break;
                }
                if (keys) longest=std::max(longest,time-before);
                before=time;
                keys++;
            }
            read.push_back(std::move(p));
            // Nobody sees anything before this ends, so it reads little more than the first piece needs anyway.
            if (away) {
                // The one before it was missed. The first piece looks further back.
                if (key && keys==1 && time>near-.5) { longest=5; break; }
                if (keys && dated && time>=near+(keys>1 ? 0 : 6)) { if (keys==1) longest=10; break; }
                continue;
            }
            if (count>1 ? keys>=1 : keys>=enough || (key && keys>1 && time>=8)) break;
            if (count<2 && keys && time-before>20) { longest=time-before; break; }
            if (!keys && read.size()>4000) break;
        }
        // AAC from a broadcast says in every packet what an MP4 says once.
        for (auto &p : read) {
            const Stream &s=streams[(size_t)p->stream_index];
            mkv::Track &t=tracks[(size_t)s.track];
            if (t.codec=="A_AAC" && t.priv.empty()) t.priv=annexb::aacSetup(p->data,(size_t)p->size);
        }
        // RTSP only says what time it is after its first picture, which then counts as earlier than the start.
        if (live) {
            int64_t first=0;
            for (auto &p : read) if (p->stream_index==picture && p->pts!=AV_NOPTS_VALUE) first=std::min(first,ticks(p->pts,picture));
            zero+=first;
        }
        kept=std::move(read);
        if (lost) return "The stream could not be read";
        if (away && (!keys || longest>20)) {
            // It may only be like that there.
            forget();
            return this->go(0) ? index(0,go) : "The stream could not be read";
        }
        if (!keys) return "This film has no place to start";
        next=away ? SIZE_MAX : 0;
        if (count>1) for (int i=0;i<count;i++) {
            const AVIndexEntry *e=avformat_index_get_entry(s,i);
            if (!(e->flags&AVINDEX_KEYFRAME) || e->flags&AVINDEX_DISCARD_FRAME) continue;
            const double start=std::max(0.,ticks(e->timestamp+(listsShown ? 0 : shown),picture)/90000.);
            if (start>=duration) break;
            if (!marks.empty() && start-pieces.back().start<kShortest) continue;
            if (marks.empty() && start>1) break;
            marks.push_back(e->timestamp);
            pieces.push_back({marks.size()==1 ? 0 : start,0});
        }
        double widest=0;
        for (size_t i=0;i<pieces.size();i++) {
            pieces[i].length=(i+1<pieces.size() ? pieces[i+1].start : duration)-pieces[i].start;
            widest=std::max(widest,pieces[i].length);
        }
        exact=!pieces.empty() && widest<=60;
        if (exact) return "";
        // Nothing lists them, so the film is cut evenly.
        marks.clear(); pieces.clear();
        if (clustered) streamed=true;
        if (longest>20) return "This film has too few places to start";
        cut=!live;
        apart=llround(longest*kSecond);
        const double each=std::max(live ? kLivePiece : kUsualPiece,longest*1.2);
        if (live) for (size_t i=0;i<(size_t)(duration/each);i++) pieces.push_back({i*each,each});
        else {
            pieces.push_back({0,duration});
            for (const double start : mkv::cuts(0,duration,each,near)) {
                pieces.back().length=start-pieces.back().start;
                pieces.push_back({start,duration-start});
            }
        }
        return "";
    }

    // ---- Reading

    // Of the picture, whether a piece ends before this one.
    bool opens(const AVPacket &p,size_t piece) const {
        if (!(p.flags&AV_PKT_FLAG_KEY) || piece>=pieces.size()) return false;
        if (exact) return (p.dts!=AV_NOPTS_VALUE && !listsShown ? p.dts : p.pts)>=marks[piece];
        return ticks(p.pts!=AV_NOPTS_VALUE ? p.pts : p.dts,picture)>=border(piece)-(int64_t)(file->streams[picture]->avg_frame_rate.num>0 ? 45000/av_q2d(file->streams[picture]->avg_frame_rate) : 900);
    }
    int64_t border(size_t piece) const { return piece<pieces.size() ? llround(pieces[piece].start*90000) : kNever; }

    bool take(Packet &p) {
        if (!kept.empty()) { p=std::move(kept.front()); kept.pop_front(); } else if (!fetch(p)) return false;
        if (p->stream_index!=picture) return true;
        if (p->pts==AV_NOPTS_VALUE) guess(*p);
        lately.push_back(p->pts);
        if (lately.size()>16) lately.pop_front();
        return true;
    }
    // Some films only give a time to some pictures. One that others lean on is shown after them, in the gap that they leave.
    void guess(AVPacket &p) {
        AVStream *s=file->streams[picture];
        const int64_t each=p.duration>0 ? p.duration : s->avg_frame_rate.num>0 ? av_rescale_q(1,av_inv_q(s->avg_frame_rate),s->time_base) : 1;
        std::vector<int64_t> others(lately.begin(),lately.end());
        size_t near=0;
        for (size_t i=0;near<4 && i<400;i++) {
            if (i==kept.size()) {
                Packet more;
                if (!fetch(more)) break;
                kept.push_back(std::move(more));
            }
            if (kept[i]->stream_index!=picture) continue;
            near++;
            if (kept[i]->pts!=AV_NOPTS_VALUE) others.push_back(kept[i]->pts);
        }
        p.pts=p.dts!=AV_NOPTS_VALUE ? p.dts : lately.empty() ? 0 : *std::max_element(lately.begin(),lately.end())+each;
        for (int i=0;i<16;i++,p.pts+=each)
            if (std::none_of(others.begin(),others.end(),[&](int64_t one) { return std::llabs(one-p.pts)*2<each; })) return;
    }
    void count(AVPacket &p,Stream &s) const {
        const AVStream *of=file->streams[p.stream_index];
        const int64_t each=p.duration>0 ? p.duration : of->avg_frame_rate.num>0 ? av_rescale_q(1,av_inv_q(of->avg_frame_rate),of->time_base) : 3600;
        // They are stored one picture earlier than they are shown, if any leans on a later one.
        const int64_t says=p.dts==AV_NOPTS_VALUE ? AV_NOPTS_VALUE : p.dts+(of->codecpar->video_delay>0 ? each : 0), usual=av_rescale_q(3,{1,20},of->time_base);
        int64_t now=s.last!=AV_NOPTS_VALUE ? s.last : says!=AV_NOPTS_VALUE ? says : 0;
        if (says!=AV_NOPTS_VALUE && std::llabs(says-now)>usual) now=says>now || now-says>5*usual ? says : now-each/2;
        p.pts=p.dts=now;
        s.last=now+each;
    }

    bool fetch(Packet &p) {
        if (ended) return false;
        while (true) {
            p.reset(av_packet_alloc());
            if (!p) return false;
            const int bad=av_read_frame(file.get(),p.get());
            if (bad==AVERROR(EAGAIN)) continue;
            if (bad<0) { ended=true; broken=bad!=AVERROR_EOF; return false; }
            if (p->stream_index<0 || p->stream_index>=(int)streams.size() || streams[(size_t)p->stream_index].track<0 || p->size<=0) continue;
            Stream &s=streams[(size_t)p->stream_index];
            if (p->stream_index==picture) {
                if (s.counts) count(*p,s);
                if (tracks[(size_t)s.track].undated && p->pts==AV_NOPTS_VALUE) p->pts=p->dts;
                if (!clustered && !live && p->pos>=0 && p->dts!=AV_NOPTS_VALUE) known[p->pos]=ticks(p->dts,picture);
                if (streamed && !clustered && !live && p->pos>=0 && p->pts!=AV_NOPTS_VALUE && p->flags&AV_PKT_FLAG_KEY) starts[ticks(p->pts,picture)]=p->pos;
            } else {
                // Broadcasts say the time of the first packet of several.
                if (p->pts==AV_NOPTS_VALUE) p->pts=p->dts!=AV_NOPTS_VALUE ? p->dts : s.last;
                if (p->pts!=AV_NOPTS_VALUE) s.last=p->pts+std::max<int64_t>(0,p->duration);
            }
            return true;
        }
    }

    void forget() {
        kept.clear(); lately.clear();
        ended=false;
        next=SIZE_MAX;
        for (auto &s : streams) { s.last=AV_NOPTS_VALUE; if (s.filter) av_bsf_flush(s.filter.get()); }
    }
    // Goes to somewhere before a piece, but not far before. All that comes from there on is read. back is how much earlier a keyframe
    // can be, in ticks.
    bool approach(size_t piece,int64_t back=0) {
        forget();
        lost=false;
        if (exact) return keyframe(piece);
        if (streamed && clustered) return cluster(piece ? border(piece)-22500-back : -kNever/4);
        if (streamed) return piece ? search(border(piece)-22500-back) : go(0);
        return av_seek_frame(file.get(),picture,av_rescale_q(border(piece)+zero,kTicks,file->streams[picture]->time_base),AVSEEK_FLAG_BACKWARD)>=0;
    }
    // Goes to the keyframe that a piece starts with. The list has the time when each is decoded, and FFmpeg looks for one by when it is shown, which
    // is a little later. So asked for that very time it goes to the keyframe before, and all of the piece before would be read for nothing. Up to
    // the next keyframe any time means this one. The next can come long before the next piece, as after a cut in the film.
    bool keyframe(size_t piece) {
        AVStream *s=file->streams[picture];
        const int64_t mark=marks[piece];
        const bool isLast=piece+1>=marks.size();
        int64_t to=mark+av_rescale_q(1,{1,1},s->time_base);
        if (!isLast) to=std::min(to,marks[piece+1]-1);
        // What FFmpeg points to is only good until the next question.
        if (const AVIndexEntry *next=avformat_index_get_entry_from_timestamp(s,mark+1,0); next && next->timestamp>mark) to=std::min(to,next->timestamp-1);
        if (bytes) {
            int64_t from=-1, until=0;
            if (const AVIndexEntry *own=avformat_index_get_entry_from_timestamp(s,mark,AVSEEK_FLAG_BACKWARD)) from=own->pos;
            if (!isLast) if (const AVIndexEntry *next=avformat_index_get_entry_from_timestamp(s,marks[piece+1],AVSEEK_FLAG_BACKWARD)) until=next->pos;
            if (from>=0) bytes->comes((uint64_t)from,until>from ? (uint64_t)until : 0); else bytes->leave();
        }
        return av_seek_frame(file.get(),picture,std::max(to,mark),AVSEEK_FLAG_BACKWARD)>=0;
    }
    // Goes to a keyframe that was seen not long before a place.
    bool nearby(int64_t tick) {
        const auto next=starts.upper_bound(tick);
        if (next==starts.begin() || tick-std::prev(next)->first>apart+kSecond) return false;
        forget();
        lost=false;
        return go(std::prev(next)->second);
    }
    bool go(int64_t byte) { return avformat_seek_file(file.get(),-1,INT64_MIN,byte,INT64_MAX,AVSEEK_FLAG_BYTE)>=0; }
    // The first cluster from a place on, if one comes before another place. time is the film's own.
    bool probe(int64_t from,int64_t until,int64_t &found,int64_t &time) {
        mkv::Bytes held;
        std::vector<uint8_t> part(64<<10);
        size_t looked=0;
        while (from+(int64_t)held.size()<until+64) {
            const int64_t n=bytes->read((uint64_t)from+held.size(),part.data(),part.size(),wanted);
            if (n<0) { lost=true; return false; }
            held.append((const char *)part.data(),(size_t)n);
            for (size_t i;(i=held.find("\x1F\x43\xB6\x75",looked))!=mkv::Bytes::npos;looked=i+1) {
                if (from+(int64_t)i>=until) return false;
                if (held.size()-i<64 && n) break;
                mkv::Cursor c((const uint8_t *)held.data()+i,std::min<size_t>(64,held.size()-i));
                mkv::Cursor::Element e;
                if (!c.header(e)) continue;
                // A checksum and the like can come before its time.
                while (c.header(e) && e.id!=0xE7 && e.size<=c.n-c.at) c.at+=(size_t)e.size;
                if (e.id!=0xE7 || !e.size || e.size>8 || e.size>c.n-c.at) continue;
                found=from+(int64_t)i;
                time=(int64_t)mkv::number(c.p+c.at,(size_t)e.size);
                return true;
            }
            if (!n || held.size()>(64u<<20)) return false;
            looked=std::max(looked,held.size()>3 ? held.size()-3 : 0);
        }
        return false;
    }
    // How long an MKV is that doesn't say so, going by the last thing in it.
    double ending() {
        const auto size=(int64_t)bytes->size();
        const double unit=av_q2d(file->streams[picture]->time_base);
        for (int64_t back=2<<20;;back*=6) {
            int64_t at=std::max<int64_t>(0,size-back),found=0,time=0,last=-1;
            while (probe(at,size,found,time)) { last=std::max(last,time); at=found+4; }
            if (lost) return 0;
            if (last>=0) return last*unit+1;
            if (back>=size || back>(256<<20)) return 0;
        }
    }
    // Goes to a cluster that isn't far before a time. As search, but only clusters can be told apart from the rest.
    bool cluster(int64_t tick) {
        AVStream *s=file->streams[picture];
        const auto size=(int64_t)bytes->size();
        int64_t after=-1,then=0,before=size,until=llround(duration*90000);
        for (int look=0;look<14;look++) {
            after=-1; then=0; before=size; until=llround(duration*90000);
            for (auto &k : known) {
                if (k.second<=tick || after<0) { after=k.first; then=k.second; }
                else { before=k.first; until=k.second; break; }
            }
            if (after>=0 && (then>=tick-3*90000 || before-after<(1<<20))) break;
            int64_t from=0;
            if (after>=0) {
                const double part=(double)(tick-90000-then)/std::max<double>(1,(double)(until-then));
                from=look<9 ? after+(int64_t)((double)(before-after)*std::clamp(part,0.,1.)) : after+(before-after)/2;
                if (from<=after+4) break;
            }
            int64_t found=0,time=0;
            if (probe(from,before,found,time)) known[found]=ticks(time,picture);
            else if (lost || (wanted && !wanted()) || after<0) return false;
            else known[from]=until;                  // no cluster starts from here on
        }
        if (after<0) return false;
        const int64_t time=av_rescale_q(then+zero,kTicks,s->time_base);
        // FFmpeg doesn't trust the last one it knows of.
        av_add_index_entry(s,after,time,0,0,AVINDEX_KEYFRAME);
        av_add_index_entry(s,size,INT64_MAX/4,0,0,AVINDEX_KEYFRAME);
        return av_seek_frame(file.get(),picture,time,AVSEEK_FLAG_BACKWARD)>=0;
    }
    // Broadcasts and discs have no list at all. Going by how much film there is in how much file finds the place in two or
    // three looks, where halving the file each time takes a dozen.
    bool search(int64_t tick) {
        const int64_t size=(int64_t)bytes->size(), full=llround(duration*90000);
        const int64_t near=8<<20;                    // about what comes in the time of another look
        int64_t from=0;
        for (int look=0;look<12;look++) {
            int64_t after=0,then=0,before=size,until=full;
            for (auto &k : known) {
                if (k.second<=tick) { after=k.first; then=k.second; }
                else { before=k.first; until=k.second; break; }
            }
            // Near enough to read on from there. A second of the largest films is 15 MB.
            const double each=(double)(before-after)/std::max<double>(1,(double)(until-then));
            if ((then>=tick-3*90000 && each*(double)(tick-then)<near) || before-after<(1<<20)) { from=after; break; }
            const double early=std::min(each*90000,near/2.);
            from=look<8 ? after+(int64_t)std::clamp(each*(double)(tick-then)-early,0.,(double)(before-after)) : after+(before-after)/2;
            if (from<=after) { from=after; break; }
            forget();
            bytes->leave();
            if (!go(from)) return false;
            bool found=false;
            const size_t had=known.size();
            for (int i=0;i<20000 && !found;i++) {
                Packet p;
                if (!take(p)) break;
                found=known.size()>had || (p->stream_index==picture && p->dts!=AV_NOPTS_VALUE);
            }
            if (lost || (wanted && !wanted())) return false;
            if (!found) { known[from]=until; }       // nothing to see from here on
        }
        forget();
        return go(from);
    }

    static void write(mkv::Bytes &out,const mkv::Track &t,int64_t tick,int64_t length,bool key,const mkv::Bytes &data) {
        auto element=[](mkv::Bytes &to,std::initializer_list<uint8_t> id,uint64_t size) {
            for (uint8_t b : id) to+=(char)b;
            to+=(char)0x01;
            for (int i=6;i>=0;i--) to+=(char)(size>>(8*i));
        };
        auto number=[](uint64_t v) { mkv::Bytes b; for (int i=7;i>=0;i--) b+=(char)(v>>(8*i)); return b; };
        mkv::Bytes head;                             // track, no time of its own, flags
        if (t.number<127) head+=(char)(0x80|t.number); else { head+=(char)(0x40|t.number>>8); head+=(char)t.number; }
        head.append(2,'\0');
        const bool group=t.type==17;
        head+=(char)(key && !group ? 0x80 : 0);
        const size_t block=head.size()+data.size();
        const uint64_t body=group ? 9+block+(length>0 ? 17 : 0) : block;
        element(out,{0x1F,0x43,0xB6,0x75},9+8+(group ? 9 : 9)+body);
        element(out,{0xE7},8); out+=number((uint64_t)std::max<int64_t>(0,tick));
        if (group) {
            element(out,{0xA0},body);
            if (length>0) { element(out,{0x9B},8); out+=number((uint64_t)length); }
            element(out,{0xA1},block);
        } else element(out,{0xA3},block);
        out+=head; out+=data;
    }

    void give(AVPacket *p,mkv::Bytes &out) {
        Stream &s=streams[(size_t)p->stream_index];
        const mkv::Track &t=tracks[(size_t)s.track];
        if (s.filter) {
            if (av_bsf_send_packet(s.filter.get(),p)<0) return;
            Packet whole(av_packet_alloc());
            while (whole && av_bsf_receive_packet(s.filter.get(),whole.get())>=0) { hand(whole.get(),t,s,out); av_packet_unref(whole.get()); }
        } else hand(p,t,s,out);
    }
    void hand(AVPacket *p,const mkv::Track &t,const Stream &s,mkv::Bytes &out) {
        const int i=p->stream_index;
        if (p->pts==AV_NOPTS_VALUE || s.whole) return;
        const int64_t length=av_rescale_q(std::max<int64_t>(0,p->duration),file->streams[i]->time_base,kTicks);
        const uint8_t *data=p->data;
        size_t size=(size_t)p->size;
        mkv::Bytes made;
        if (s.annexB) {
            made=annexb::stored(data,size,s.hevc,t.priv);
            if (made.empty()) return;
        } else {
            const auto id=file->streams[i]->codecpar->codec_id;
            if (id==AV_CODEC_ID_MOV_TEXT && t.codec=="S_TEXT/UTF8") {
                // Its length comes first, and its styles last. An empty one only says that nothing is said.
                const size_t words=size>2 ? (size_t)(data[0]<<8|data[1]) : 0;
                if (!words || words>size-2) return;
                data+=2; size=words;
            }
            if (id==AV_CODEC_ID_AAC && !t.priv.empty()) { const size_t head=annexb::aacHeader(data,size); data+=head; size-=std::min(head,size); }
            if (id==AV_CODEC_ID_DVB_SUBTITLE && size>2 && data[0]==0x20 && !data[1]) { data+=2; size-=2; }
            made=mkv::bytes(data,size);
            if (mkv::webSubtitle(t) && size) {
                size_t length=0;
                const uint8_t *put=av_packet_get_side_data(p,AV_PKT_DATA_WEBVTT_SETTINGS,&length);
                made="\n"+(put ? mkv::bytes(put,length) : "")+"\n"+made;
            }
        }
        const int64_t tick=ticks(p->pts,i);
        if (t.type==17 && tick<0) return;
        write(out,t,tick,length,p->flags&AV_PKT_FLAG_KEY,made);
    }

    bool turn(size_t piece,const Wanted &go) {
        std::unique_lock<std::mutex> hold(lock);
        waiting.push_back(piece);
        auto mine=[&] {
            if (busy) return false;
            // Going on from where it is costs the least. Otherwise the earliest piece is the one that is needed first.
            if (piece==next) return true;
            size_t first=SIZE_MAX;
            for (size_t one : waiting) { if (one==next) return false; first=std::min(first,one); }
            return piece==first;
        };
        bool worth=true;
        while (worth && !mine()) {
            changed.wait_for(hold,std::chrono::milliseconds(100));
            hold.unlock();
            worth=!go || go();
            hold.lock();
        }
        waiting.erase(std::find(waiting.begin(),waiting.end(),piece));
        if (worth) busy=true;
        changed.notify_all();
        return worth;
    }
    void done() {
        std::lock_guard<std::mutex> hold(lock);
        busy=false;
        changed.notify_all();
    }

    bool read(size_t piece,mkv::Bytes &out,const std::function<void()> &arrived,const Wanted &go,bool peeks) override {
        if (piece>=pieces.size() || !turn(piece,go)) return false;
        wanted=go;
        std::deque<Packet> all;
        const bool worked=copy(piece,out,arrived,peeks ? &all : nullptr);
        if (peeks && !lost && !all.empty()) {
            // Whoever reads the piece itself gets these again.
            for (;!all.empty();all.pop_back()) kept.push_front(std::move(all.back()));
            next=piece;
            for (auto &s : streams) if (s.filter) av_bsf_flush(s.filter.get());
        }
        wanted=nullptr;
        done();
        return worked;
    }

    bool copy(size_t piece,mkv::Bytes &out,const std::function<void()> &arrived,std::deque<Packet> *all) {
        if (cut) return part(piece,out,arrived,all);
        const bool goes=next==piece;
        if (!goes && !approach(piece)) return false;
        bool started=goes && begun;
        const bool was=started;
        next=SIZE_MAX;
        lost=false;
        const int64_t from=piece ? border(piece) : INT64_MIN, to=border(piece+1);
        std::deque<Packet> later;
        bool shut=false;                             // the next piece's keyframe has come
        int64_t seen=INT64_MIN;                      // how far the picture has come
        auto heard=silence();
        size_t told=0;
        while (!(shut && quiet(heard,to,seen))) {
            Packet p;
            if (wanted && !wanted()) { begun=was; return false; }
            if (!take(p)) break;
            if (all) if (AVPacket *again=av_packet_clone(p.get())) all->emplace_back(again);
            const int i=p->stream_index;
            if (p->pts==AV_NOPTS_VALUE) continue;
            const int64_t tick=ticks(p->pts,i);
            if (tracks[(size_t)streams[(size_t)i].track].type==1) {
                if (i==picture) {
                    seen=std::max(seen,tick);
                    if (!started && opens(*p,piece)) started=true;
                    if (!shut && opens(*p,piece+1)) {
                        shut=true;
                        started=true;                // a piece without a keyframe still has its sound
                    }
                }
                // Dolby Vision's second layer goes by the picture it belongs to, which comes just before it.
                if (!started) continue;
                if (shut) { later.push_back(std::move(p)); continue; }
            } else {
                auto h=heard.find(i);
                if (h!=heard.end()) h->second=std::max(h->second,tick);
                if (tick<from) continue;
                if (tick>=to) { later.push_back(std::move(p)); continue; }
            }
            give(p.get(),out);
            if (arrived && out.size()-told>=(128<<10)) { told=out.size(); arrived(); }
        }
        // The sound can go on for minutes after the last picture.
        if (lost || (!started && (exact || !ended || broken))) return false;
        begun=was;
        if (!all) { goOn(later); begun=true; }
        next=piece+1;
        return true;
    }
    // Nothing lists the keyframes, so pieces start and end anywhere. The pictures start at the last keyframe before that, and those
    // that are stored between a piece's own are handed on too, because its own can lean on them. mkv::fit hides both.
    bool part(size_t piece,mkv::Bytes &out,const std::function<void()> &arrived,std::deque<Packet> *all) {
        const bool goes=next==piece;
        const int64_t from=piece ? border(piece) : INT64_MIN, to=border(piece+1);
        for (int64_t back=apart;;back=std::max(back*3,5*kSecond)) {
            if (!goes && !(back==apart && nearby(from)) && !approach(piece,back)) return false;
            // Without a keyframe from before it, it would start with a gap, and be off by that after a jump.
            const bool again=!goes && piece && back<30*kSecond;
            next=SIZE_MAX;
            lost=false;
            if (all) all->clear();
            std::deque<Packet> later, before, after, held;       // for the next piece, from the last keyframe on, after its end, and sound
            bool started=false, shut=false, late=false;
            int64_t seen=INT64_MIN, opened=INT64_MAX;            // how far the picture has come, and the next piece's keyframe
            auto heard=silence();
            size_t told=out.size();
            auto start=[&] {
                started=true;
                for (auto &p : before) give(p.get(),out);
                for (auto &p : held) give(p.get(),out);
                before.clear(); held.clear();
            };
            while (!(shut && quiet(heard,to,seen))) {
                Packet p;
                if (wanted && !wanted()) return false;
                if (!take(p)) break;
                if (all) if (AVPacket *again=av_packet_clone(p.get())) all->emplace_back(again);
                const int i=p->stream_index;
                if (p->pts==AV_NOPTS_VALUE) continue;
                const int64_t tick=ticks(p->pts,i);
                if (tracks[(size_t)streams[(size_t)i].track].type==1) {
                    const bool key=i==picture && p->flags&AV_PKT_FLAG_KEY;
                    if (i==picture) {
                        seen=std::max(seen,tick);
                        if (key && tick>=to) opened=std::min(opened,tick);
                        // None that are stored later are shown earlier than that.
                        shut=shut || tick-kSecond>=to || (opened!=INT64_MAX && tick>opened);
                    }
                    if (key && tick<=to) later.erase(std::remove_if(later.begin(),later.end(),[&](Packet &q) { return tracks[(size_t)streams[(size_t)q->stream_index].track].type==1; }),later.end());
                    if (AVPacket *again=av_packet_clone(p.get())) if (key || !later.empty()) later.emplace_back(again);
                    if (!started) {
                        if (key && tick<=from) before.clear();
                        // Those that come before the keyframe lean on what isn't there.
                        if (!key && (before.empty() || tick<ticks(before.front()->pts,before.front()->stream_index))) continue;
                        before.push_back(std::move(p));
                        if (tick<from) continue;
                        late=again && ticks(before.front()->pts,before.front()->stream_index)>from+kSecond/4;
                        if (late) break;
                        start();
                    } else if (tick>=to || !after.empty()) {
                        after.push_back(std::move(p));
                        if (tick>=to) continue;
                        for (auto &q : after) give(q.get(),out);
                        after.clear();
                    } else give(p.get(),out);
                } else {
                    auto h=heard.find(i);
                    if (h!=heard.end()) h->second=std::max(h->second,tick);
                    if (tick<from) continue;
                    if (tick>=to) { later.push_back(std::move(p)); continue; }
                    if (!started) { held.push_back(std::move(p)); continue; }
                    give(p.get(),out);
                }
                if (arrived && started && out.size()-told>=(128<<10)) { told=out.size(); arrived(); }
            }
            if (late || (again && !started && before.empty() && !lost)) continue;
            if (lost || (!started && (!ended || broken))) return false;
            // The sound can go on for minutes after the last picture, which then stays.
            if (!started) start();
            if (!all) goOn(later);
            next=piece+1;
            return true;
        }
    }
    // How far each sound has come.
    std::map<int,int64_t> silence() const {
        std::map<int,int64_t> heard;
        for (size_t i=0;i<streams.size();i++) if (streams[i].track>=0 && tracks[(size_t)streams[i].track].type==2) heard[(int)i]=INT64_MIN;
        return heard;
    }
    // Sound lies a little before or after its picture. One that has stopped isn't waited for.
    static bool quiet(const std::map<int,int64_t> &heard,int64_t to,int64_t seen) {
        for (auto &h : heard) if (h.second<to && seen<to+3*kSecond) return false;
        return true;
    }
    void goOn(std::deque<Packet> &later) { kept.insert(kept.begin(),std::make_move_iterator(later.begin()),std::make_move_iterator(later.end())); }
};

// A live stream has to be taken as it comes, whether anybody watches or not. What came in is kept for a while.
struct Live : Source {
    explicit Live(std::unique_ptr<Reading> reading) : from(std::move(reading)) {
        container=from->container; duration=from->duration; tracks=from->tracks; copies=from->copies;
        live=true;
    }
    ~Live() override {
        stopped=true;
        if (thread.joinable()) thread.join();
    }
    std::string index(double near,const Wanted &wanted) override {
        const std::string problem=from->index(near,wanted);
        if (!problem.empty()) return problem;
        pieces=from->pieces; tracks=from->tracks;
        thread=std::thread([this] { run(); });
        return "";
    }
    bool read(size_t piece,mkv::Bytes &out,const std::function<void()> &,const Wanted &wanted,bool) override {
        std::unique_lock<std::mutex> hold(lock);
        while (piece>=first+kept.size()) {
            if (over.ended) return false;
            changed.wait_for(hold,std::chrono::milliseconds(100));
            hold.unlock();
            const bool go=!wanted || wanted();
            hold.lock();
            if (!go) return false;
        }
        if (piece<first || kept[piece-first]->empty()) return false;
        const auto data=kept[piece-first];
        hold.unlock();
        out+=*data;
        return true;
    }
    void stop() override { stopped=true; }
    There there() override {
        std::lock_guard<std::mutex> hold(lock);
        return {first,first+kept.size(),over.ended,over.lost};
    }

private:
    static constexpr size_t kMost=192u<<20, kPiece=96u<<20;
    std::unique_ptr<Reading> from;
    std::thread thread;
    std::atomic<bool> stopped{false};
    std::mutex lock;
    std::condition_variable changed;
    std::deque<std::shared_ptr<const mkv::Bytes>> kept;
    size_t first=0, held=0;                          // the oldest piece that is kept, and the size of all
    There over{0,0,false,false};

    void run() {
        size_t missing=0;
        for (size_t i=0;i<pieces.size() && !stopped;i++) {
            auto data=std::make_shared<mkv::Bytes>();
            std::atomic<bool> large{false};
            // One that never ends means that its clock was turned back.
            const auto until=std::chrono::steady_clock::now()+std::chrono::milliseconds((int64_t)(pieces[i].length*4000)+20000);
            const bool worked=from->read(i,*data,[&]{ large=data->size()>kPiece; },[&]{ return !stopped && !large && std::chrono::steady_clock::now()<until; },false);
            missing=worked ? 0 : missing+1;
            // A piece can lack a keyframe. Many in a row mean that the clock jumped, or that nothing comes any more.
            const bool stuck=!worked && from->next!=i+1, none=worked && data->empty();
            std::lock_guard<std::mutex> hold(lock);
            if (stuck || none || missing>8) {
                over.ended=true; over.lost=from->lost || from->broken || !none;
                changed.notify_all();
                return;
            }
            held+=data->size();
            kept.push_back(std::move(data));
            while (kept.size()>4 && (held>kMost || kept.size()*pieces[0].length>kLiveKept)) { held-=kept.front()->size(); kept.pop_front(); first++; }
            changed.notify_all();
        }
        std::lock_guard<std::mutex> hold(lock);
        over.ended=true;
        changed.notify_all();
    }
};
}

std::unique_ptr<Source> Source::open(const Address &address,const Wanted &wanted,std::string &problem) {
    auto r=std::make_unique<Reading>();
    r->address=address;
    r->wanted=wanted;
    if (!address.list && address.open && !(r->bytes=address.open(address.url,0,0))) { problem="The stream could not be opened"; return nullptr; }
    problem=r->begin();
    r->wanted=nullptr;
    if (!problem.empty()) return nullptr;
    if (r->live) return std::make_unique<Live>(std::move(r));
    return r;
}
std::unique_ptr<Source> Source::open(std::unique_ptr<Bytes> bytes,const Wanted &wanted,std::string &problem) {
    auto r=std::make_unique<Reading>();
    r->bytes=std::move(bytes);
    r->wanted=wanted;
    problem=r->begin();
    r->wanted=nullptr;
    if (!problem.empty()) return nullptr;
    return r;
}
}
