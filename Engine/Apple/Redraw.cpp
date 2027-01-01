#include "Redraw.h"
#include "AnnexB.h"
#include "Combs.h"
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstring>
#include <deque>
#include <map>
#include <set>
#include <thread>
extern "C" {
#include <libavcodec/avcodec.h>
#include <libavfilter/avfilter.h>
#include <libavfilter/buffersink.h>
#include <libavfilter/buffersrc.h>
#include <libavformat/avformat.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
}

namespace film {
namespace {
struct FreeCodec { void operator()(AVCodecContext *c) const { avcodec_free_context(&c); } };
struct FreeFrame { void operator()(AVFrame *f) const { av_frame_free(&f); } };
struct FreePacket { void operator()(AVPacket *p) const { av_packet_free(&p); } };
struct FreeGraph { void operator()(AVFilterGraph *g) const { avfilter_graph_free(&g); } };
using Codec=std::unique_ptr<AVCodecContext,FreeCodec>;
using Image=std::unique_ptr<AVFrame,FreeFrame>;
using Packet=std::unique_ptr<AVPacket,FreePacket>;
constexpr AVRational kClock={1,90000};               // as MP4 gets it
constexpr const char *kWhole="whole";                // on a picture that was stored in two halves of the same moment

// What an MKV calls it, or FFmpeg behind V_FF/.
struct Kind { AVCodecID id=AV_CODEC_ID_NONE; uint32_t tag=0; mkv::Bytes setup; bool undated=false; };
Kind kind(const mkv::Track &t) {
    Kind k;
    const auto &name=t.codec;
    auto is=[&](const char *start) { return name.compare(0,strlen(start),start)==0; };
    k.setup=t.priv;
    if (is("V_FF/")) {
        const AVCodecDescriptor *about=avcodec_descriptor_get_by_name(name.c_str()+5);
        k.id=about ? about->id : AV_CODEC_ID_NONE;
    } else if (is("V_MPEG4/ISO/AVC")) k.id=AV_CODEC_ID_H264;
    else if (is("V_MPEGH/ISO/HEVC")) k.id=AV_CODEC_ID_HEVC;
    else if (is("V_MPEGI/ISO/VVC")) k.id=AV_CODEC_ID_VVC;
    else if (is("V_MPEG4/ISO/")) k.id=AV_CODEC_ID_MPEG4;
    else if (is("V_MPEG4/MS/V3")) k.id=AV_CODEC_ID_MSMPEG4V3;
    else if (is("V_MPEG2")) k.id=AV_CODEC_ID_MPEG2VIDEO;
    else if (is("V_MPEG1")) k.id=AV_CODEC_ID_MPEG1VIDEO;
    else if (is("V_AV1")) k.id=AV_CODEC_ID_AV1;
    else if (is("V_VP9")) { k.id=AV_CODEC_ID_VP9; k.setup.clear(); }
    else if (is("V_VP8")) { k.id=AV_CODEC_ID_VP8; k.setup.clear(); }
    else if (is("V_THEORA")) k.id=AV_CODEC_ID_THEORA;
    else if (is("V_FFV1")) k.id=AV_CODEC_ID_FFV1;
    else if (is("V_PRORES") && t.priv.size()>=4) { k.id=AV_CODEC_ID_PRORES; memcpy(&k.tag,t.priv.data(),4); k.setup.clear(); }
    else if (is("V_REAL/RV") && t.priv.size()>=26) {
        const char which=name.size()>9 ? name[9] : 0;
        k.id=which=='4' ? AV_CODEC_ID_RV40 : which=='3' ? AV_CODEC_ID_RV30 : which=='2' ? AV_CODEC_ID_RV20 : AV_CODEC_ID_RV10;
        k.setup=t.priv.substr(26);
    } else if (is("V_MS/VFW/FOURCC") && t.priv.size()>=40) {
        // As an AVI has it. Like there, its times say when pictures are decoded.
        memcpy(&k.tag,t.priv.data()+16,4);
        const AVCodecTag *known[]={avformat_get_riff_video_tags(),nullptr};
        k.id=av_codec_get_id(known,k.tag);
        k.setup=t.priv.substr(40);
        k.undated=true;
    }
    if (t.undated) k.undated=true;
    return k;
}

double rate(const mkv::Track &t) { return t.defaultDuration ? 1e9/t.defaultDuration : 24000./1001; }

// How many bits a second it may have. It only travels inside this device, so it needn't be small, and what is lost here a shader would make clearer.
// With a quarter of this, what the eye sees of drawn 1080p films fell by .4 to .7 of 10, with this by .03 to .05. The most is what a 4K disc has.
int64_t bits(const mkv::Track &t,Redraw::Goal goal) {
    const double dots=(double)t.width*t.height*std::min(rate(t),60.);
    if (goal==Redraw::Goal::Simple) return (int64_t)std::clamp(dots*.3,4e6,16e6);
    return (int64_t)(goal==Redraw::Goal::Far ? std::clamp(dots*.6,6e6,40e6) : std::clamp(dots*2,10e6,100e6));
}
bool isHEVC(const mkv::Track &t) { return t.codec=="V_MPEGH/ISO/HEVC"; }
// HDR, as PQ or HLG.
bool isBright(const mkv::Track &t) { return t.transfer==16 || t.transfer==18; }

// What to say of what the encoder wrote. A 4K disc's level goes up to 60 pictures a second of 3840 x 2160. What is larger keeps its own.
mkv::Bytes told(const mkv::Track &t,const mkv::Bytes &setup) {
    if (!isHEVC(t)) return setup;
    const double dots=(double)t.width*t.height;
    return dots<=8912896 && dots*rate(t)<=534773760 ? annexb::asOnDisc(setup) : setup;
}

// The encoder. pictures says in which form it wants them.
Codec encoder(const mkv::Track &t,Redraw::Goal goal) {
    const bool simple=goal==Redraw::Goal::Simple;
    const AVCodec *codec=avcodec_find_encoder(simple ? AV_CODEC_ID_H264 : AV_CODEC_ID_HEVC);
    if (!codec) return nullptr;
    const void *takes=nullptr; int count=0;
    avcodec_get_supported_config(nullptr,codec,AV_CODEC_CONFIG_PIX_FORMAT,0,&takes,&count);
    // Ten bits also for a film of eight, or its skies get steps from being stored twice.
    // An encoder that can't be held to a limit does without one.
    for (bool limited : {true,false}) for (AVPixelFormat format : {AV_PIX_FMT_P010LE,AV_PIX_FMT_YUV420P10LE,AV_PIX_FMT_NV12,AV_PIX_FMT_YUV420P}) {
        if (simple ? format!=AV_PIX_FMT_NV12 && format!=AV_PIX_FMT_YUV420P : !limited) continue;
        const auto *all=(const AVPixelFormat *)takes;
        if (!all || std::find(all,all+count,format)==all+count) continue;
        Codec c(avcodec_alloc_context3(codec));
        if (!c) return nullptr;
        c->width=(int)t.width; c->height=(int)t.height; c->pix_fmt=format;
        c->time_base=kClock;
        c->framerate=av_d2q(rate(t),100100);
        c->gop_size=(int)std::max(12.,rate(t)*2);
        c->max_b_frames=0;
        c->flags|=AV_CODEC_FLAG_GLOBAL_HEADER;
        c->color_primaries=(AVColorPrimaries)t.primaries; c->color_trc=(AVColorTransferCharacteristic)t.transfer;
        c->colorspace=(AVColorSpace)t.matrix; c->color_range=AVCOL_RANGE_MPEG;
        c->bit_rate=bits(t,goal);
        c->rc_max_rate=0;
        c->thread_count=0;
        AVDictionary *wishes=nullptr;
        av_dict_parse_string(&wishes,Redraw::options().c_str(),"=",":",0);
        if (simple) {
            // The most that level 4 allows is 25 megabits.
            c->profile=AV_PROFILE_H264_HIGH;
            if (limited) { c->rc_max_rate=std::min<int64_t>(c->bit_rate*3/2,24000000); c->rc_buffer_size=(int)c->rc_max_rate; }
            av_dict_set(&wishes,"profile","high",0); av_dict_set(&wishes,"level",rate(t)>30.5 ? "4.2" : "4.0",0);
        }
        const int bad=avcodec_open2(c.get(),codec,&wishes);
        av_dict_free(&wishes);
        if (bad>=0 && c->extradata_size>0) return c;
    }
    return nullptr;
}

// Whether the halves of a picture are of two moments. YES where that can't be told.
bool combedPicture(const AVFrame *f) {
    const AVPixFmtDescriptor *about=av_pix_fmt_desc_get((AVPixelFormat)f->format);
    if (!about || about->flags&(AV_PIX_FMT_FLAG_RGB|AV_PIX_FMT_FLAG_PAL|AV_PIX_FMT_FLAG_BITSTREAM|AV_PIX_FMT_FLAG_HWACCEL|AV_PIX_FMT_FLAG_BE|AV_PIX_FMT_FLAG_FLOAT)) return true;
    const auto &light=about->comp[0];
    const int size=light.depth>8 ? 2 : 1;
    if (light.plane || light.offset || light.shift || light.step!=size || f->linesize[0]%size || !f->data[0]) return true;
    return size==1 ? combs::differ(f->data[0],f->linesize[0],f->width,f->height,8)
                   : combs::differ((const uint16_t *)f->data[0],f->linesize[0]/2,f->width,f->height,light.depth);
}

class Pass final : public Redraw::Run {
    const mkv::Track &from,&to;
    combs::Row &row;                                 // of the film's pictures
    const Kind what;
    const double scale;
    const Redraw::Goal goal;
    Codec decoder,writer;
    std::deque<Image> given;                         // what the encoder got and hasn't answered yet
    mkv::Bytes setup;                                // as the encoder wrote it
    std::unique_ptr<AVFilterGraph,FreeGraph> graph;
    AVFilterContext *in=nullptr,*out=nullptr;
    int width=0,height=0,format=-1;                  // of what the graph takes
    bool combed=false;                               // a picture was in two halves, though the file never said so
    std::set<int64_t> mine;                          // the times of the pictures that belong here
    std::map<int64_t,int64_t> times;                 // of an undated film's packets, by their number, until they are given away
    std::set<int64_t> hidden;                        // packets whose picture hasn't come out
    int64_t count=0;
    int64_t last=INT64_MIN;
    bool first=true;

    bool draw(AVFrame *f,mkv::Bytes &data,std::vector<mkv::Frame> &frames) {
        // Stored in two halves, but whole, it stays as it is.
        if (f->flags&AV_FRAME_FLAG_INTERLACED && (from.interlaced || !from.whole) && !row.take(combedPicture(f))) {
            f->flags&=~AV_FRAME_FLAG_INTERLACED;
            av_dict_set(&f->metadata,kWhole,"1",0);
        }
        const bool found=!combed && !from.interlaced && !from.whole && f->flags&AV_FRAME_FLAG_INTERLACED;
        if (found) combed=true;
        if (!graph || found || f->width!=width || f->height!=height || f->format!=format) {
            if (graph && !(push(nullptr) && pull(data,frames))) return false;
            if (!build(f)) return false;
        }
        return push(f) && pull(data,frames);
    }
    bool push(AVFrame *f) { return av_buffersrc_add_frame_flags(in,f,AV_BUFFERSRC_FLAG_KEEP_REF)>=0; }
    bool build(const AVFrame *f) {
        graph.reset(avfilter_graph_alloc());
        if (!graph) return false;
        graph->nb_threads=2;
        width=f->width; height=f->height; format=f->format;
        in=avfilter_graph_alloc_filter(graph.get(),avfilter_get_by_name("buffer"),"in");
        AVBufferSrcParameters *p=av_buffersrc_parameters_alloc();
        if (!in || !p) { av_free(p); return false; }
        p->format=f->format; p->width=f->width; p->height=f->height; p->time_base=kClock;
        p->sample_aspect_ratio={1,1}; p->color_space=f->colorspace; p->color_range=f->color_range;
        const bool ready=av_buffersrc_parameters_set(in,p)>=0;
        av_free(p);
        if (!ready || avfilter_init_dict(in,nullptr)<0) return false;
        const AVPixFmtDescriptor *about=av_pix_fmt_desc_get((AVPixelFormat)f->format);
        const bool rgb=about && about->flags&AV_PIX_FMT_FLAG_RGB;
        const bool full=f->color_range==AVCOL_RANGE_JPEG || (about && !strncmp(about->name,"yuvj",4));
        // Twice, because giving other colours to every dot of a 4K film takes three times as long.
        const bool darker=goal==Redraw::Goal::Simple && (isBright(from) || from.primaries==9);
        std::string chain;
        // How many pictures there are is settled by the time one of them turns out to be in halves, so then it stays that many.
        if (from.interlaced || combed) chain+=std::string("bwdif=mode=")+(from.interlaced ? "send_field" : "send_frame")+":deint=interlaced,";
        if (darker) chain+="scale="+std::to_string(writer->width)+":"+std::to_string(writer->height)+
            ":flags=bicubic,scale=out_range=tv:out_color_matrix=bt709:out_primaries=bt709:out_transfer=bt709:intent=perceptual,";
        else if (rgb || full || f->width!=writer->width || f->height!=writer->height) {
            chain+="scale="+std::to_string(writer->width)+":"+std::to_string(writer->height)+":flags=lanczos:out_range=tv";
            if (rgb) chain+=":out_color_matrix=bt709";
            chain+=",";
        }
        chain+=std::string("format=")+av_get_pix_fmt_name(writer->pix_fmt);
        out=avfilter_graph_alloc_filter(graph.get(),avfilter_get_by_name("buffersink"),"out");
        if (!out || avfilter_init_dict(out,nullptr)<0) return false;
        AVFilterInOut *end=avfilter_inout_alloc(),*start=avfilter_inout_alloc();
        if (end && start) {
            start->name=av_strdup("in"); start->filter_ctx=in; start->pad_idx=0; start->next=nullptr;
            end->name=av_strdup("out"); end->filter_ctx=out; end->pad_idx=0; end->next=nullptr;
        }
        const bool worked=end && start && avfilter_graph_parse_ptr(graph.get(),chain.c_str(),&end,&start,nullptr)>=0 && avfilter_graph_config(graph.get(),nullptr)>=0;
        avfilter_inout_free(&start); avfilter_inout_free(&end);
        return worked;
    }
    // Takes finished pictures from the graph to the encoder.
    bool pull(mkv::Bytes &data,std::vector<mkv::Frame> &frames) {
        while (true) {
            Image f(av_frame_alloc());
            const int got=av_buffersink_get_frame(out,f.get());
            if (got==AVERROR(EAGAIN) || got==AVERROR_EOF) return true;
            if (got<0) return false;
            f->pts=av_rescale_q(f->pts,av_buffersink_get_time_base(out),kClock);
            // Two at the same time would confuse the encoder.
            if (f->pts<=last) continue;
            last=f->pts;
            f->pict_type=first ? AV_PICTURE_TYPE_I : AV_PICTURE_TYPE_NONE;
            f->flags&=~(AV_FRAME_FLAG_KEY|AV_FRAME_FLAG_INTERLACED);
            first=false;
            // What it is like is said once, for the whole film.
            f->color_primaries=writer->color_primaries; f->color_trc=writer->color_trc; f->colorspace=writer->colorspace; f->color_range=writer->color_range;
            if (!write(f.get(),data,frames)) return false;
            // A film that has two moments in each picture elsewhere goes on with as many pictures as it said.
            if (!from.interlaced || !to.defaultDuration || !av_dict_get(f->metadata,kWhole,nullptr,0)) continue;
            f->pts=last+=llround((double)to.defaultDuration*kClock.den/1e9);
            f->pict_type=AV_PICTURE_TYPE_NONE;
            if (!write(f.get(),data,frames)) return false;
        }
    }
    // iOS takes the encoder away when the app goes out of sight, and whatever it had is lost. Another one goes on where it stopped.
    bool write(AVFrame *f,mkv::Bytes &data,std::vector<mkv::Frame> &frames) {
        if (f) {
            given.emplace_back(av_frame_clone(f));
            if (!given.back()) return false;
        }
        if (encode(f,data,frames)) return true;
        for (int again=0;again<15;again++) {
            if (again) std::this_thread::sleep_for(std::chrono::milliseconds(200));
            writer=encoder(to,goal);
            if (!writer) continue;
            setup=annexb::setup(writer->extradata,(size_t)writer->extradata_size,isHEVC(to));
            if (told(to,setup)!=to.priv) return false;       // it would need another description than the film was announced with
            std::vector<AVFrame *> left;
            for (auto &each : given) left.push_back(each.get());
            if (!left.empty()) left[0]->pict_type=AV_PICTURE_TYPE_I;
            bool worked=true;
            for (AVFrame *each : left) worked=worked && encode(each,data,frames);
            if (worked && (f || encode(nullptr,data,frames))) return true;
        }
        return false;
    }
    bool encode(AVFrame *f,mkv::Bytes &data,std::vector<mkv::Frame> &frames) {
        while (true) {
            const int sent=avcodec_send_frame(writer.get(),f);
            if (sent<0 && sent!=AVERROR(EAGAIN)) return false;
            while (true) {
                Packet p(av_packet_alloc());
                const int got=avcodec_receive_packet(writer.get(),p.get());
                if (got==AVERROR(EAGAIN) || got==AVERROR_EOF) break;
                if (got<0) return false;
                while (!given.empty() && given.front()->pts<=p->pts) given.pop_front();
                const mkv::Bytes stored=annexb::is(p->data,(size_t)p->size) ? annexb::stored(p->data,(size_t)p->size,isHEVC(to),setup) : mkv::bytes(p->data,(size_t)p->size);
                if (stored.empty()) continue;
                frames.push_back({data.size(),stored.size(),llround(p->pts*(1e9/kClock.den)/scale),(p->flags&AV_PKT_FLAG_KEY)!=0,p->pts});
                data+=stored;
            }
            if (sent>=0) return true;
        }
    }
    void note(int64_t tick) { if (what.undated) { times[++count]=tick; hidden.insert(count); } }
    // An undated film stores its pictures in another order than they are shown, and says only when they are decoded. So the
    // first to come out gets the first time, and so on. Some packets only say that nothing changes, and their time goes unused.
    int64_t moment(const AVFrame *f) {
        const auto number=(int64_t)(intptr_t)f->opaque;
        hidden.erase(number);
        if (what.id!=AV_CODEC_ID_H264 && what.id!=AV_CODEC_ID_HEVC) {
            // Of what came before, only the picture that this one leans on can still be on its way.
            auto end=hidden.lower_bound(number);
            if (f->pict_type==AV_PICTURE_TYPE_B && end!=hidden.begin()) --end;
            for (auto i=hidden.begin();i!=end;i=hidden.erase(i)) times.erase(*i);
        }
        if (times.empty()) return AV_NOPTS_VALUE;
        const int64_t at=times.begin()->second;
        times.erase(times.begin());
        return at;
    }
    // When a picture is shown, in nanoseconds: on the film's grid, if those around it are there too.
    double place(int64_t tick) const {
        std::vector<int64_t> near;
        auto begin=mine.lower_bound(tick), end=begin;
        for (int i=0;i<8 && begin!=mine.begin();i++) near.push_back(*--begin);
        for (int i=0;i<8 && end!=mine.end();i++) near.push_back(*end++);
        return from.grid.holds(near,scale) ? from.grid.time(from.grid.place(tick*scale)) : tick*scale;
    }
    bool decode(const uint8_t *bytes,size_t size,int64_t tick,mkv::Bytes &data,std::vector<mkv::Frame> &frames) {
        Packet p;
        if (bytes) {
            p.reset(av_packet_alloc());
            mkv::Bytes whole=from.strip+mkv::bytes(bytes,size);
            // An MKV leaves out what every picture starts with.
            if (what.id==AV_CODEC_ID_PRORES && (whole.size()<8 || whole.compare(4,4,"icpf"))) whole=mkv::Box().u32((uint32_t)whole.size()+8).raw("icpf").d+whole;
            if (!p || av_new_packet(p.get(),(int)whole.size())<0) return false;
            memcpy(p->data,whole.data(),whole.size());
            p->pts=what.undated ? AV_NOPTS_VALUE : tick;
            p->opaque=(void *)(intptr_t)count;
        }
        while (true) {
            const int sent=avcodec_send_packet(decoder.get(),p.get());
            // A damaged picture costs only itself.
            while (true) {
                Image f(av_frame_alloc());
                const int got=avcodec_receive_frame(decoder.get(),f.get());
                if (got<0) { if (got==AVERROR(ENOMEM)) return false; break; }
                const int64_t at=what.undated ? moment(f.get()) : f->pts;
                if (at==AV_NOPTS_VALUE || !mine.count(at)) continue;
                f->pts=llround(place(at)*kClock.den/1e9);
                if (goal==Redraw::Goal::Simple) {
                    // Without a word in the pictures the file's counts.
                    if (f->color_trc==AVCOL_TRC_UNSPECIFIED) f->color_trc=(AVColorTransferCharacteristic)from.transfer;
                    if (f->color_primaries==AVCOL_PRI_UNSPECIFIED) f->color_primaries=(AVColorPrimaries)from.primaries;
                    if (f->colorspace==AVCOL_SPC_UNSPECIFIED) f->colorspace=(AVColorSpace)from.matrix;
                }
                if (!draw(f.get(),data,frames)) return false;
            }
            if (sent!=AVERROR(EAGAIN)) return true;
        }
    }
public:
    Pass(const mkv::Track &from,const mkv::Track &to,double scale,Redraw::Goal goal,combs::Row &row) : from(from), to(to), row(row), what(kind(from)), scale(scale), goal(goal) {
        const AVCodec *codec=avcodec_find_decoder(what.id);
        decoder.reset(codec ? avcodec_alloc_context3(codec) : nullptr);
        if (!decoder) return;
        auto *c=decoder.get();
        c->codec_tag=what.tag;
        c->width=(int)from.width; c->height=(int)from.height;
        c->flags|=AV_CODEC_FLAG_COPY_OPAQUE;
        if (!what.setup.empty()) {
            c->extradata=(uint8_t *)av_mallocz(what.setup.size()+AV_INPUT_BUFFER_PADDING_SIZE);
            if (!c->extradata) { decoder.reset(); return; }
            memcpy(c->extradata,what.setup.data(),what.setup.size());
            c->extradata_size=(int)what.setup.size();
        }
        c->thread_count=(int)std::clamp(std::thread::hardware_concurrency(),2u,8u);
        if (avcodec_open2(c,codec,nullptr)<0) { decoder.reset(); return; }
        writer=encoder(to,goal);
        if (writer) setup=annexb::setup(writer->extradata,(size_t)writer->extradata_size,isHEVC(to));
    }
    bool ok() const { return decoder && writer && told(to,setup)==to.priv; }

    void recall(const uint8_t *data,size_t size,int64_t tick) override {
        note(tick);
        mkv::Bytes none; std::vector<mkv::Frame> nothing;
        decode(data,size,tick,none,nothing);
    }
    bool feed(const uint8_t *data,size_t size,int64_t tick,mkv::Bytes &all,std::vector<mkv::Frame> &frames,bool drawn) override {
        if (drawn) mine.insert(tick);
        note(tick);
        return decode(data,size,tick,all,frames);
    }
    bool finish(mkv::Bytes &all,std::vector<mkv::Frame> &frames) override {
        if (!decode(nullptr,0,0,all,frames)) return false;
        if (graph && !(push(nullptr) && pull(all,frames))) return false;
        return write(nullptr,all,frames);
    }
};

class Plan final : public Redraw {
public:
    mkv::Track from;
    double scale=1;
    Goal goal=Goal::Here;
    mutable combs::Row row;
    std::unique_ptr<Run> run() const override {
        auto r=std::make_unique<Pass>(from,track,scale,goal,row);
        return r->ok() ? std::move(r) : nullptr;
    }
};
}

std::string &Redraw::options() { static std::string all="allow_sw=1:prio_speed=1"; return all; }

bool Redraw::possible(const mkv::Track &t) {
    if (t.packed || !t.width || !t.height || t.width>8192 || t.height>8192) return false;
    const Kind k=kind(t);
    return k.id!=AV_CODEC_ID_NONE && avcodec_find_decoder(k.id);
}

bool Redraw::undated(const mkv::Track &t) { return kind(t).undated; }

// Dolby Vision 5 and its like for AV1 have no picture that is right by itself.
bool Redraw::simplifies(const mkv::Track &t) { return possible(t) && t.dolbyProfile()!=5 && !(t.dolbyProfile()==10 && !t.dolbyBase()); }

std::shared_ptr<const Redraw> Redraw::plan(const mkv::Track &t,double scale,Goal goal) {
    if (!possible(t)) return nullptr;
    auto p=std::make_shared<Plan>();
    p->from=t;
    p->scale=scale; p->goal=goal;
    mkv::Track &to=p->track;
    to=t;
    to.codec="V_MPEGH/ISO/HEVC"; to.strip.clear(); to.dolby.clear();
    // Chips only store pictures with an even number of dots.
    to.width&=~1u; to.height&=~1u;
    to.interlaced=false; to.range=1;
    // Some files give the time of each half already. Nothing interlaced has more than 30 pictures a second.
    if (t.interlaced && t.defaultDuration>25000000) { to.defaultDuration=t.defaultDuration/2; to.grid.each/=2; }   // both halves of a picture get their moment
    if (to.matrix==0) to.matrix=1;                   // red, green and blue
    if (goal==Goal::Simple) {
        to.codec="V_MPEG4/ISO/AVC";
        // Level 4.2 has room for 60 pictures a second of 1920 x 1080, or for twice as many of 1280 x 720.
        const bool fast=rate(to)>61;
        const double less=std::min({1.,(fast ? 1280. : 1920.)/t.width,(fast ? 720. : 1080.)/t.height});
        to.width=(unsigned)std::max(2l,lround(t.width*less/2)*2); to.height=(unsigned)std::max(2l,lround(t.height*less/2)*2);
        // The shape of its dots stays the same.
        if (t.displayWidth && t.displayHeight && t.displayUnit<4) {
            to.displayWidth=(unsigned)std::max(1l,lround((double)t.displayWidth*to.width/t.width)); to.displayHeight=(unsigned)std::max(1l,lround((double)t.displayHeight*to.height/t.height));
        }
        if (isBright(t) || t.primaries==9) to.primaries=to.transfer=to.matrix=1;
    }
    Codec c=encoder(to,goal);
    if (!c) return nullptr;
    to.priv=told(to,annexb::setup(c->extradata,(size_t)c->extradata_size,isHEVC(to)));
    p->megabits=(double)bits(to,goal)/1e6;
    if (to.priv.size()<(isHEVC(to) ? 23u : 7u) || !mkv::prepareVideo(to) || !p->run()) return nullptr;
    return p;
}
}
