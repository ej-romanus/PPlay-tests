#pragma once
// One open copy of a film: finds a place in it, decodes, and hands over small planes. Only HDRFrames.mm uses this.
#include "HDRFramesRemote.h"

namespace {

// MARK: - FFmpeg RAII Helpers & Hardware Decode Setup

struct AVFree {
    void operator()(AVFormatContext *c) const { avformat_close_input(&c); }
    void operator()(AVIOContext *c) const { if (c) av_freep(&c->buffer); avio_context_free(&c); }
    void operator()(AVCodecContext *c) const { avcodec_free_context(&c); }
    void operator()(AVFrame *f) const { av_frame_free(&f); }
    void operator()(AVPacket *p) const { av_packet_free(&p); }
    void operator()(AVBufferRef *b) const { av_buffer_unref(&b); }
};

using FramePtr = std::unique_ptr<AVFrame, AVFree>;

static std::mutex gCodecOpenMu;

static int interruptCheck(void *opaque) {
    auto *tok = static_cast<AbortToken *>(opaque);
    return (tok && tok->cancelled()) ? 1 : 0;
}

static enum AVPixelFormat pickVideoToolboxFormat(AVCodecContext *ctx, const enum AVPixelFormat *pixFmts) {
    for (const enum AVPixelFormat *p = pixFmts; *p != AV_PIX_FMT_NONE; ++p) {
        if (*p == AV_PIX_FMT_VIDEOTOOLBOX) return AV_PIX_FMT_VIDEOTOOLBOX;
    }
    return avcodec_default_get_format(ctx, pixFmts);
}

static bool codecPrefersVideoToolbox(const AVCodec *codec, const AVCodecParameters *par) {
    if (!codec || !par) return false;
    if (par->codec_id == AV_CODEC_ID_AV1) {
        if (@available(macOS 14.0, iOS 17.0, *)) {
            if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1)) return false;
        } else {
            return false;
        }
    } else if (par->codec_id == AV_CODEC_ID_VP9) {
        if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_VP9)) return false;
    }
    // VideoToolbox does not support 10-bit H.264 (Hi10P anime), 4:2:2/4:4:4 H.264, or >10-bit HEVC.
    if (par->bits_per_raw_sample > 10) return false;
    if (par->codec_id == AV_CODEC_ID_H264) {
        if (par->bits_per_raw_sample > 8) return false;
        const int prof = par->profile;
        if (prof == AV_PROFILE_H264_HIGH_10 || prof == AV_PROFILE_H264_HIGH_10_INTRA ||
            prof == AV_PROFILE_H264_HIGH_422 || prof == AV_PROFILE_H264_HIGH_422_INTRA ||
            prof == AV_PROFILE_H264_HIGH_444 || prof == AV_PROFILE_H264_HIGH_444_PREDICTIVE ||
            prof == AV_PROFILE_H264_HIGH_444_INTRA) {
            return false;
        }
    }
    const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get((AVPixelFormat)par->format);
    if (desc && desc->nb_components > 0) {
        const int depth = desc->comp[0].depth;
        if (par->codec_id == AV_CODEC_ID_H264 && depth > 8) return false;
        if (depth > 10) return false;
    }
    for (int i = 0;; ++i) {
        const AVCodecHWConfig *cfg = avcodec_get_hw_config(codec, i);
        if (!cfg) break;
        if ((cfg->methods & AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX) &&
            cfg->device_type == AV_HWDEVICE_TYPE_VIDEOTOOLBOX) {
            return true;
        }
    }
    return false;
}

static int supportedSWBits(AVPixelFormat fmt, bool isHDR, bool &isFullRange) {
    isFullRange = false;
    switch (fmt) {
        case AV_PIX_FMT_YUV420P:
        case AV_PIX_FMT_YUV422P:
        case AV_PIX_FMT_YUV444P:
            return isHDR ? 0 : 8;
        case AV_PIX_FMT_YUVJ420P:
        case AV_PIX_FMT_YUVJ422P:
        case AV_PIX_FMT_YUVJ444P:
            isFullRange = true;
            return isHDR ? 0 : 8;
        case AV_PIX_FMT_YUV420P10LE:
        case AV_PIX_FMT_YUV422P10LE:
        case AV_PIX_FMT_YUV444P10LE:
            return 10;
        case AV_PIX_FMT_YUV420P12LE:
        case AV_PIX_FMT_YUV444P12LE:
            return isHDR ? 12 : 0;
        default:
            return 0;
    }
}

static bool cvPixelFormatInfo(OSType fmt, bool isHDR, int &bits, int &rightShift, int &log2CW, int &log2CH, bool &isFullRange) {
    isFullRange = false;
    switch (fmt) {
        case kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange:
            if (isHDR) return false;
            bits = 8; rightShift = 0; log2CW = 1; log2CH = 1;
            return true;
        case kCVPixelFormatType_420YpCbCr8BiPlanarFullRange:
            if (isHDR) return false;
            bits = 8; rightShift = 0; log2CW = 1; log2CH = 1; isFullRange = true;
            return true;
        case kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 1;
            return true;
        case kCVPixelFormatType_420YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 1; isFullRange = true;
            return true;
        case kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 0;
            return true;
        case kCVPixelFormatType_422YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 1; log2CH = 0; isFullRange = true;
            return true;
        case kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange:
            bits = 10; rightShift = 6; log2CW = 0; log2CH = 0;
            return true;
        case kCVPixelFormatType_444YpCbCr10BiPlanarFullRange:
            bits = 10; rightShift = 6; log2CW = 0; log2CH = 0; isFullRange = true;
            return true;
        default:
            return false;
    }
}

// MARK: - OpenedFilm Worker (Exclusive Per-Thread Demuxer + HW/SW Decoder)

struct OpenedFilm {
    std::unique_ptr<RemoteIO> remoteIO;
    std::unique_ptr<AVIOContext, AVFree> customIO;
    std::unique_ptr<AVFormatContext, AVFree> fmt;
    std::unique_ptr<AVBufferRef, AVFree> hwDev;
    std::unique_ptr<AVCodecContext, AVFree> dec;
    std::unique_ptr<AVPacket, AVFree> pkt;
    AVStream *video = nullptr;
    const AVCodec *codec = nullptr;
    int videoIndex = -1;
    AbortToken *abort = nullptr;
    std::string label;
    bool isRemote = false;
    bool isHDR = false;
    bool isDolbyProfile5 = false;
    bool usingHW = false;
    bool decodedAnyFrame = false;
    int swThreads = 1;
    int colorSpace = AVCOL_SPC_UNSPECIFIED;
    double start = 0.0;
    double length = 0.0;
    int64_t fileSize = 0;
    double lastDecodedTime = -1e9;
    std::optional<Box> box;

    SampleGrid gridEdge, gridY, gridUV;
    int cachedYW = 0, cachedYH = 0, cachedCW = 0, cachedCH = 0;
    bool gridsDirty = true;

    void setBox(const Box &b) {
        box = b;
        gridsDirty = true;
    }

    void setFetchWindow(int64_t bytes) {
        if (remoteIO) remoteIO->setFetchWindow(bytes);
    }

    void tuneFetchWindow(bool isAroundMode) {
        if (!remoteIO || fileSize <= 0 || length <= 0.0) return;
        const double bytesPerSec = (double)fileSize / length;
        // A TS has no index: every place in it is searched for, and small pieces only make that take more requests.
        const bool searches = fmt && fmt->iformat && std::strcmp(fmt->iformat->name, "mpegts") == 0;
        if (isAroundMode) {
            // About 0.65 s of the ordinary copy at first (320 KB to 1.5 MB). What reaches further is loaded in doubling steps.
            if (searches) remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 2.5), 1024 * 1024, 4 * 1024 * 1024));
            else remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.65), 320 * 1024, 1536 * 1024));
        } else {
            // About one keyframe with its cluster's header at first (256 to 960 KB), and more for the very large ones.
            if (searches) remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.35), 512 * 1024, 2 * 1024 * 1024));
            else remoteIO->setFetchWindow(std::clamp<int64_t>((int64_t)(bytesPerSec * 0.14), 256 * 1024, 960 * 1024));
        }
    }

    bool openDecoder(bool tryHW, std::string &problem) {
        dec.reset();
        hwDev.reset();
        usingHW = false;

        AVCodecContext *rawDec = avcodec_alloc_context3(codec);
        if (!rawDec || avcodec_parameters_to_context(rawDec, video->codecpar) < 0) {
            avcodec_free_context(&rawDec);
            problem = "Couldn’t prepare the video decoder.";
            return false;
        }

        if (tryHW && codecPrefersVideoToolbox(codec, video->codecpar)) {
            AVBufferRef *dev = nullptr;
            if (av_hwdevice_ctx_create(&dev, AV_HWDEVICE_TYPE_VIDEOTOOLBOX, nullptr, nullptr, 0) == 0 && dev) {
                hwDev.reset(dev);
                rawDec->hw_device_ctx = av_buffer_ref(dev);
                rawDec->get_format = pickVideoToolboxFormat;
                rawDec->thread_count = 1;
                usingHW = true;
            }
        }
        if (!usingHW) {
            rawDec->thread_type = FF_THREAD_SLICE;
            rawDec->thread_count = swThreads;
        }

        AVDictionary *codecOpts = nullptr;
        if (!usingHW && video->codecpar->codec_id == AV_CODEC_ID_AV1) {
            av_dict_set(&codecOpts, "max_frame_delay", "1", 0);
        }
        int openRet = 0;
        {
            std::lock_guard<std::mutex> lock(gCodecOpenMu);
            openRet = avcodec_open2(rawDec, codec, &codecOpts);
        }
        av_dict_free(&codecOpts);
        if (openRet < 0) {
            avcodec_free_context(&rawDec);
            if (usingHW) return openDecoder(false, problem);
            problem = "Couldn’t open the video decoder.";
            return false;
        }
        dec.reset(rawDec);
        return true;
    }

    bool open(const FilmSpec &spec, const RemoteMeta &remoteMeta, PPHDRRangeSession *rangeSession,
              double minDuration, int swThreadCount, AbortToken *abortTok,
              std::atomic<bool> *rateLimited, uint32_t workerSeed, bool isPrimary, std::string &problem) {
        abort = abortTok;
        label = spec.label;
        isRemote = !spec.isFileURL;
        swThreads = std::max(1, swThreadCount);

        AVFormatContext *rawFmt = avformat_alloc_context();
        if (!rawFmt) { problem = "Not enough memory to open the film."; return false; }
        rawFmt->interrupt_callback.callback = interruptCheck;
        rawFmt->interrupt_callback.opaque = abortTok;
        // 4 MB probesize handles heavy 4K remux first clusters (FFmpeg stops early once video params are found).
        rawFmt->probesize = 4 << 20;
        rawFmt->max_analyze_duration = 1000000;
        rawFmt->fps_probe_size = 0;

        int ret = 0;
        if (isRemote && remoteMeta.supported && rangeSession != nil) {
            auto rio = std::make_unique<RemoteIO>();
            rio->rangeSession = rangeSession;
            rio->originSpec = spec;
            rio->urlStr = remoteMeta.finalURL;
            rio->urlHost = remoteMeta.finalHost;
            rio->fileSize = remoteMeta.size;
            rio->abort = abortTok;
            rio->rateLimited = rateLimited;
            rio->jitterSeed = workerSeed * 2654435761u + 17u;
            rio->kept = remoteMeta.kept;
            rio->keeps = isPrimary;
            // Going through a table in the middle or at the end of the file, not through pictures.
            rio->setFetchWindow(isPrimary ? 2 * 1024 * 1024 : 512 * 1024);

            constexpr int kBufSize = 256 * 1024;
            uint8_t *avioBuf = (uint8_t *)av_malloc(kBufSize);
            AVIOContext *avio = avio_alloc_context(avioBuf, kBufSize, 0, rio.get(),
                                                   &RemoteIO::readPacket, nullptr, &RemoteIO::seekPos);
            if (!avio) {
                av_free(avioBuf);
                avformat_free_context(rawFmt);
                problem = "Not enough memory to open the network stream.";
                return false;
            }
            avio->seekable = AVIO_SEEKABLE_NORMAL;
            rawFmt->pb = avio;
            rawFmt->flags |= AVFMT_FLAG_CUSTOM_IO;
            remoteIO = std::move(rio);
            customIO.reset(avio);
            fileSize = remoteMeta.size;
            ret = avformat_open_input(&rawFmt, remoteMeta.finalURL.c_str(), nullptr, nullptr);
        } else {
            AVDictionary *opts = nullptr;
            if (isRemote) {
                av_dict_set(&opts, "multiple_requests", "1", 0);
                av_dict_set(&opts, "tcp_nodelay", "1", 0);
                av_dict_set(&opts, "short_seek_size", "262144", 0);
                av_dict_set(&opts, "reconnect", "1", 0);
                av_dict_set(&opts, "reconnect_streamed", "1", 0);
                av_dict_set(&opts, "reconnect_on_network_error", "1", 0);
                av_dict_set(&opts, "reconnect_on_http_error", "429,500,502,503,504", 0);
                av_dict_set(&opts, "reconnect_delay_max", "5", 0);
                av_dict_set(&opts, "rw_timeout", "15000000", 0);
                av_dict_set(&opts, "seekable", "1", 0);
                av_dict_set(&opts, "tls_verify", spec.trustsServer ? "0" : "1", 0);
                if (!spec.caFile.empty()) av_dict_set(&opts, "ca_file", spec.caFile.c_str(), 0);
                if (!spec.userAgent.empty()) av_dict_set(&opts, "user_agent", spec.userAgent.c_str(), 0);
                if (!spec.headersRaw.empty()) av_dict_set(&opts, "headers", spec.headersRaw.c_str(), 0);
            }
            ret = avformat_open_input(&rawFmt, spec.path.c_str(), nullptr, &opts);
            av_dict_free(&opts);
        }

        if (ret < 0) {
            avformat_free_context(rawFmt);
            customIO.reset();
            remoteIO.reset();
            if (abortTok && abortTok->cancelled()) { problem = "Cancelled."; return false; }
            char errBuf[256] = {};
            av_strerror(ret, errBuf, sizeof(errBuf));
            problem = "A file couldn’t be read: " + std::string(errBuf);
            return false;
        }
        fmt.reset(rawFmt);

        // Pre-discard ONLY non-video streams and attached pictures before avformat_find_stream_info
        // so all candidate video tracks remain visible to av_find_best_stream while TrueHD/PGS are skipped.
        bool hasVideoStream = false;
        for (unsigned i = 0; i < fmt->nb_streams; ++i) {
            AVStream *st = fmt->streams[i];
            if (st->codecpar->codec_type == AVMEDIA_TYPE_VIDEO && !(st->disposition & AV_DISPOSITION_ATTACHED_PIC)) {
                hasVideoStream = true;
            }
        }
        if (hasVideoStream) {
            for (unsigned i = 0; i < fmt->nb_streams; ++i) {
                AVStream *st = fmt->streams[i];
                const bool isVid = st->codecpar->codec_type == AVMEDIA_TYPE_VIDEO && !(st->disposition & AV_DISPOSITION_ATTACHED_PIC);
                if (!isVid) st->discard = AVDISCARD_ALL;
            }
        }

        if (avformat_find_stream_info(fmt.get(), nullptr) < 0) {
            problem = label + " couldn’t be inspected.";
            return false;
        }

        videoIndex = av_find_best_stream(fmt.get(), AVMEDIA_TYPE_VIDEO, -1, -1, nullptr, 0);
        if (videoIndex < 0) {
            problem = label + " has no picture.";
            return false;
        }
        video = fmt->streams[videoIndex];
        for (unsigned i = 0; i < fmt->nb_streams; ++i) {
            if ((int)i != videoIndex) fmt->streams[i]->discard = AVDISCARD_ALL;
        }
        if (video->codecpar->width <= 0 || video->codecpar->height <= 0) {
            problem = label + " has no readable video dimensions.";
            return false;
        }

        codec = avcodec_find_decoder(video->codecpar->codec_id);
        if (!codec) {
            problem = label + " uses a video codec that isn’t supported.";
            return false;
        }
        if (!openDecoder(true, problem)) return false;
        pkt.reset(av_packet_alloc());

        const double tb = av_q2d(video->time_base);
        if (video->start_time != AV_NOPTS_VALUE) start = (double)video->start_time * tb;
        else if (fmt->start_time != AV_NOPTS_VALUE) start = (double)fmt->start_time / (double)AV_TIME_BASE;
        else start = 0.0;

        if (fmt->duration != AV_NOPTS_VALUE && fmt->duration > 0) length = (double)fmt->duration / (double)AV_TIME_BASE;
        else if (video->duration != AV_NOPTS_VALUE && video->duration > 0) length = (double)video->duration * tb;
        else length = 0.0;

        if (length < minDuration) {
            problem = label + " is too short, or cut off.";
            return false;
        }
        if (remoteIO) remoteIO->keeps = false;
        tuneFetchWindow(false);

        isHDR = (video->codecpar->color_trc == AVCOL_TRC_SMPTE2084);
        colorSpace = video->codecpar->color_space;

        if (const AVPacketSideData *sd = av_packet_side_data_get(
                video->codecpar->coded_side_data, video->codecpar->nb_coded_side_data, AV_PKT_DATA_DOVI_CONF)) {
            if (sd->size >= sizeof(AVDOVIDecoderConfigurationRecord)) {
                const auto *dovi = reinterpret_cast<const AVDOVIDecoderConfigurationRecord *>(sd->data);
                if (dovi->dv_profile == 5) isDolbyProfile5 = true;
            }
        }

        if (isPrimary && (video->codecpar->color_trc == AVCOL_TRC_UNSPECIFIED || colorSpace == AVCOL_SPC_UNSPECIFIED)) {
            if (FramePtr probe = key(std::min(length * 0.1, 5.0))) {
                if (probe->color_trc == AVCOL_TRC_SMPTE2084) isHDR = true;
                if (colorSpace == AVCOL_SPC_UNSPECIFIED && probe->colorspace != AVCOL_SPC_UNSPECIFIED) {
                    colorSpace = probe->colorspace;
                }
            }
        }
        return true;
    }

    double pictureTime() const {
        const AVRational rate = video->avg_frame_rate.num > 0 ? video->avg_frame_rate : video->r_frame_rate;
        return rate.num > 0 && rate.den > 0 ? av_q2d(av_inv_q(rate)) : 1.0 / 24.0;
    }

    /// Another decoder for the same film, that is given its pictures. It reads nothing by itself.
    std::unique_ptr<OpenedFilm> twin() const {
        auto other = std::make_unique<OpenedFilm>();
        other->abort = abort;
        other->video = video;
        other->codec = codec;
        other->videoIndex = videoIndex;
        other->isHDR = isHDR;
        other->colorSpace = colorSpace;
        other->swThreads = 1;
        other->pkt.reset(av_packet_alloc());
        std::string ignore;
        return other->pkt && other->openDecoder(true, ignore) ? std::move(other) : nullptr;
    }

    bool give(const Coded &one, const uint8_t *bytes, const std::string &strip, double from) {
        av_packet_unref(pkt.get());
        if (av_new_packet(pkt.get(), (int)(strip.size() + (size_t)one.size)) < 0) return false;
        std::memcpy(pkt->data, strip.data(), strip.size());
        std::memcpy(pkt->data + strip.size(), bytes + one.at, (size_t)one.size);
        pkt->pts = std::llround(one.time * 1e6);
        if (one.key) pkt->flags |= AV_PKT_FLAG_KEY;
        // Pictures on the way that nothing else is made from can be left out.
        dec->skip_frame = one.time < from ? AVDISCARD_NONREF : AVDISCARD_DEFAULT;
        return avcodec_send_packet(dec.get(), pkt.get()) >= 0;
    }

    /// Every picture from `from` on, out of coded ones that begin with a keyframe.
    void pictures(const std::vector<Coded> &coded, const uint8_t *bytes, const std::string &strip, double from, const std::function<void(double, const AVFrame *)> &visit) {
        avcodec_flush_buffers(dec.get());
        FramePtr frame(av_frame_alloc());
        for (size_t next = 0; next <= coded.size() && !(abort && abort->cancelled()); ++next) {
            if (next == coded.size()) avcodec_send_packet(dec.get(), nullptr);
            else if (!give(coded[next], bytes, strip, from)) return;
            while (avcodec_receive_frame(dec.get(), frame.get()) == 0) {
                const int64_t pts = frame->best_effort_timestamp != AV_NOPTS_VALUE ? frame->best_effort_timestamp : frame->pts;
                if ((double)pts / 1e6 >= from) visit((double)pts / 1e6, frame.get());
            }
        }
    }

    /// The picture shown at `until`, out of coded ones that begin with a keyframe and end with it.
    FramePtr picture(const std::vector<Coded> &coded, const uint8_t *bytes, const std::string &strip, double until, double close, double &time) {
        for (int turn = 0; turn < 2; ++turn) {
            avcodec_flush_buffers(dec.get());
            FramePtr frame(av_frame_alloc());
            size_t next = 0;
            bool failed = false;
            while (!(abort && abort->cancelled())) {
                const int got = avcodec_receive_frame(dec.get(), frame.get());
                if (got == 0) {
                    const int64_t pts = frame->best_effort_timestamp != AV_NOPTS_VALUE ? frame->best_effort_timestamp : frame->pts;
                    time = (double)pts / 1e6;
                    if (coded.size() > 1 && time < until - close) continue;
                    if (time > until + close) return nullptr;
                    if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                        CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                        int b, sh, cw, ch; bool fr;
                        if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) { failed = true; break; }
                    }
                    decodedAnyFrame = true;
                    return frame;
                }
                if (got != AVERROR(EAGAIN)) { failed = got != AVERROR_EOF || !decodedAnyFrame; break; }
                if (next == coded.size()) { avcodec_send_packet(dec.get(), nullptr); ++next; continue; }
                if (next > coded.size()) break;
                if (!give(coded[next++], bytes, strip, until - close)) { failed = true; break; }
            }
            // What the hardware can't do, software can.
            std::string ignore;
            if (!failed || !usingHW || decodedAnyFrame || !openDecoder(false, ignore)) return nullptr;
        }
        return nullptr;
    }

    double frameTime(const AVFrame *f) const {
        const int64_t pts = (f->best_effort_timestamp != AV_NOPTS_VALUE) ? f->best_effort_timestamp : f->pts;
        if (pts == AV_NOPTS_VALUE) return -1.0;
        return (double)pts * av_q2d(video->time_base) - start;
    }

    double packetTime(const AVPacket *p) const {
        const int64_t pts = (p->pts != AV_NOPTS_VALUE) ? p->pts : p->dts;
        if (pts == AV_NOPTS_VALUE) return -1.0;
        return (double)pts * av_q2d(video->time_base) - start;
    }

    void seek(double at) {
        const double tb = av_q2d(video->time_base);
        const int64_t ts = std::max<int64_t>(0, (int64_t)std::llround((at + start) / tb));
        av_seek_frame(fmt.get(), videoIndex, ts, AVSEEK_FLAG_BACKWARD);
        avcodec_flush_buffers(dec.get());
        lastDecodedTime = -1e9;
    }

    // Decodes a single keyframe at or before `at`. Uses AVDISCARD_NONINTRA (so Open-GOP H.264/HEVC non-IDR
    // I-frames are never silently discarded), drains right after the key packet, caps read-ahead at 64 video packets,
    // and falls back from VideoToolbox to software transparently on unsupported formats or decode errors.
    FramePtr key(double at) {
        for (int hwAttempt = 0; hwAttempt < 2; ++hwAttempt) {
            if (abort && abort->cancelled()) return nullptr;
            seek(at);
            dec->skip_frame = AVDISCARD_NONINTRA;
            FramePtr frame(av_frame_alloc());
            bool eof = false;
            bool sentKey = false;
            bool drainedAfterKey = false;
            bool hwFailed = false;
            int videoPkts = 0;

            while (!(abort && abort->cancelled())) {
                int ret = avcodec_receive_frame(dec.get(), frame.get());
                if (ret == 0) {
                    // Verify VT pixel format is supported; if not, switch cleanly to SW decode.
                    if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                        CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                        int b, sh, cw, ch; bool fr;
                        if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) {
                            hwFailed = true;
                            break;
                        }
                    }
                    decodedAnyFrame = true;
                    lastDecodedTime = frameTime(frame.get());
                    return frame;
                }
                if (ret == AVERROR_EOF) {
                    if (drainedAfterKey && !eof) {
                        avcodec_flush_buffers(dec.get());
                        dec->skip_frame = AVDISCARD_DEFAULT;
                        drainedAfterKey = false;
                        sentKey = false;
                        continue;
                    }
                    break;
                }
                if (ret != AVERROR(EAGAIN)) {
                    if (usingHW && !decodedAnyFrame) hwFailed = true;
                    break;
                }
                if (eof) break;

                if (sentKey && !drainedAfterKey) {
                    avcodec_send_packet(dec.get(), nullptr);
                    drainedAfterKey = true;
                    continue;
                }

                while (!(abort && abort->cancelled())) {
                    av_packet_unref(pkt.get());
                    int r = av_read_frame(fmt.get(), pkt.get());
                    if (r < 0) {
                        avcodec_send_packet(dec.get(), nullptr);
                        eof = true;
                        break;
                    }
                    if (pkt->stream_index != videoIndex) continue;
                    if (++videoPkts > 64) {
                        avcodec_send_packet(dec.get(), nullptr);
                        eof = true;
                        break;
                    }
                    const bool isKeyPkt = (pkt->flags & AV_PKT_FLAG_KEY) != 0;
                    int sret = avcodec_send_packet(dec.get(), pkt.get());
                    if (sret < 0 && usingHW && !decodedAnyFrame) {
                        hwFailed = true;
                        break;
                    }
                    if (isKeyPkt) sentKey = true;
                    break;
                }
                if (hwFailed) break;
            }

            if (hwFailed && hwAttempt == 0) {
                std::string ignore;
                if (openDecoder(false, ignore)) continue;
            }
            return nullptr;
        }
        return nullptr;
    }

    // Decodes frames in [first, last] using AVDISCARD_NONREF during pre-roll (switching at first - 0.75s for 16-B-frame safety)
    // and reports the timestamp of the very first decoded frame after seeking (`outFirstDecodedTime`).
    template <typename Fn>
    void around(double first, double last, double seekTarget, bool allowForwardReuse, double *outFirstDecodedTime, Fn &&fn) {
        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
        if (abort && abort->cancelled()) return;
        const bool reuseForward = allowForwardReuse && lastDecodedTime >= 0.0 &&
                                  lastDecodedTime <= first && (first - lastDecodedTime) < 2.0 &&
                                  dec->skip_frame == AVDISCARD_DEFAULT;
        if (!reuseForward) seek(seekTarget);

        const double switchAt = first - 0.35;
        dec->skip_frame = (lastDecodedTime >= switchAt) ? AVDISCARD_DEFAULT : AVDISCARD_NONREF;

        FramePtr frame(av_frame_alloc());
        bool eof = false;
        bool recordedFirst = false;
        while (!(abort && abort->cancelled())) {
            int ret = avcodec_receive_frame(dec.get(), frame.get());
            if (ret == 0) {
                if (usingHW && (AVPixelFormat)frame->format == AV_PIX_FMT_VIDEOTOOLBOX) {
                    CVPixelBufferRef pb = (CVPixelBufferRef)frame->data[3];
                    int b, sh, cw, ch; bool fr;
                    if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, b, sh, cw, ch, fr)) {
                        std::string ignore;
                        if (openDecoder(false, ignore)) {
                            seek(seekTarget);
                            dec->skip_frame = AVDISCARD_NONREF;
                            eof = false;
                            recordedFirst = false;
                            if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                            continue;
                        }
                        return;
                    }
                }
                decodedAnyFrame = true;
                const double t = frameTime(frame.get());
                if (t < 0.0) continue;
                if (!recordedFirst) {
                    recordedFirst = true;
                    if (outFirstDecodedTime) *outFirstDecodedTime = t;
                }
                lastDecodedTime = t;
                if (t > last) return;
                if (t >= first) {
                    if (!fn(t, frame.get())) return;
                }
                continue;
            }
            if (ret == AVERROR_EOF) {
                lastDecodedTime = -1e9;
                return;
            }
            if (ret != AVERROR(EAGAIN)) {
                if (usingHW && !decodedAnyFrame) {
                    std::string ignore;
                    if (openDecoder(false, ignore)) {
                        seek(seekTarget);
                        dec->skip_frame = AVDISCARD_NONREF;
                        eof = false;
                        recordedFirst = false;
                        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                        continue;
                    }
                }
                return;
            }
            if (eof) {
                lastDecodedTime = -1e9;
                return;
            }

            while (!(abort && abort->cancelled())) {
                av_packet_unref(pkt.get());
                int r = av_read_frame(fmt.get(), pkt.get());
                if (r < 0) {
                    avcodec_send_packet(dec.get(), nullptr);
                    eof = true;
                    break;
                }
                if (pkt->stream_index != videoIndex) continue;
                const double pt = packetTime(pkt.get());
                if (dec->skip_frame == AVDISCARD_NONREF && (pt < 0.0 || pt >= switchAt)) {
                    dec->skip_frame = AVDISCARD_DEFAULT;
                }
                int sret = avcodec_send_packet(dec.get(), pkt.get());
                if (sret < 0 && usingHW && !decodedAnyFrame) {
                    std::string ignore;
                    if (openDecoder(false, ignore)) {
                        seek(seekTarget);
                        dec->skip_frame = AVDISCARD_NONREF;
                        eof = false;
                        recordedFirst = false;
                        if (outFirstDecodedTime) *outFirstDecodedTime = -1.0;
                        break;
                    }
                    return;
                }
                break;
            }
        }
    }

    void ensureGrids(int yW, int yH, int cW, int cH) {
        if (!gridsDirty && yW == cachedYW && yH == cachedYH && cW == cachedCW && cH == cachedCH) return;
        const Box *b = box.has_value() ? &(*box) : nullptr;
        gridEdge = SampleGrid::make(yW, yH, kEdgeW, kEdgeH, nullptr);
        gridY = SampleGrid::make(yW, yH, kW, kH, b);
        gridUV = SampleGrid::make(cW, cH, kW, kH, b);
        cachedYW = yW; cachedYH = yH; cachedCW = cW; cachedCH = cH;
        gridsDirty = false;
    }

    bool lumaInto(const AVFrame *f, bool wholeEdge, std::vector<float> &out, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *yPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 0);
            const int yStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 0);
            downsamplePlaneInto(yPtr, yStride, bits, shift, wholeEdge ? gridEdge : gridY, out);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) rescaleFullRangeLuma(out);
            return true;
        }
        bool fullRange = false;
        const int bits = supportedSWBits(pf, isHDR, fullRange);
        if (!bits) {
            const char *name = av_get_pix_fmt_name(pf);
            problem = std::string("This kind of picture (") + (name ? name : "unknown") + ") isn’t supported.";
            return false;
        }
        const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get(pf);
        const int cW = desc ? AV_CEIL_RSHIFT(f->width, desc->log2_chroma_w) : (f->width / 2);
        const int cH = desc ? AV_CEIL_RSHIFT(f->height, desc->log2_chroma_h) : (f->height / 2);
        ensureGrids(f->width, f->height, cW, cH);
        downsamplePlaneInto(f->data[0], f->linesize[0], bits, 0, wholeEdge ? gridEdge : gridY, out);
        if (fullRange || f->color_range == AVCOL_RANGE_JPEG) rescaleFullRangeLuma(out);
        return true;
    }

    bool chroma128Into(const AVFrame *f, std::vector<float> &us, std::vector<float> &vs, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *uvPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 1);
            const int uvStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 1);
            downsampleBiPlanarUVInto(uvPtr, uvStride, bits, shift, gridUV, us, vs);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
                rescaleFullRangeChroma(us);
                rescaleFullRangeChroma(vs);
            }
            return true;
        }
        bool fullRange = false;
        const int bits = supportedSWBits(pf, isHDR, fullRange);
        if (!bits) {
            const char *name = av_get_pix_fmt_name(pf);
            problem = std::string("This kind of picture (") + (name ? name : "unknown") + ") isn’t supported.";
            return false;
        }
        const AVPixFmtDescriptor *desc = av_pix_fmt_desc_get(pf);
        const int cW = desc ? AV_CEIL_RSHIFT(f->width, desc->log2_chroma_w) : (f->width / 2);
        const int cH = desc ? AV_CEIL_RSHIFT(f->height, desc->log2_chroma_h) : (f->height / 2);
        ensureGrids(f->width, f->height, cW, cH);
        downsamplePlaneInto(f->data[1], f->linesize[1], bits, 0, gridUV, us);
        downsamplePlaneInto(f->data[2], f->linesize[2], bits, 0, gridUV, vs);
        if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
            rescaleFullRangeChroma(us);
            rescaleFullRangeChroma(vs);
        }
        return true;
    }

    // Single-lock fused Y+U+V extraction for VideoToolbox frames (halves IOSurface lock cycles on 4K HDR).
    bool planes128Into(const AVFrame *f, std::vector<float> &ys, std::vector<float> &us, std::vector<float> &vs, std::string &problem) {
        const auto pf = (AVPixelFormat)f->format;
        if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
            CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
            if (!pb || CVPixelBufferGetPlaneCount(pb) < 2) { problem = "Hardware video frame was empty."; return false; }
            int bits = 0, shift = 0, l2w = 1, l2h = 1;
            bool fullRange = false;
            if (!cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), isHDR, bits, shift, l2w, l2h, fullRange)) {
                problem = "This kind of hardware picture isn’t supported.";
                return false;
            }
            if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
                problem = "Couldn’t read hardware video frame.";
                return false;
            }
            const int yW = std::min(f->width, (int)CVPixelBufferGetWidthOfPlane(pb, 0));
            const int yH = std::min(f->height, (int)CVPixelBufferGetHeightOfPlane(pb, 0));
            const int cW = std::min(AV_CEIL_RSHIFT(f->width, l2w), (int)CVPixelBufferGetWidthOfPlane(pb, 1));
            const int cH = std::min(AV_CEIL_RSHIFT(f->height, l2h), (int)CVPixelBufferGetHeightOfPlane(pb, 1));
            ensureGrids(yW, yH, cW, cH);
            const uint8_t *yPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 0);
            const int yStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 0);
            const uint8_t *uvPtr = (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 1);
            const int uvStride = (int)CVPixelBufferGetBytesPerRowOfPlane(pb, 1);
            downsamplePlaneInto(yPtr, yStride, bits, shift, gridY, ys);
            downsampleBiPlanarUVInto(uvPtr, uvStride, bits, shift, gridUV, us, vs);
            CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
            if (fullRange || f->color_range == AVCOL_RANGE_JPEG) {
                rescaleFullRangeLuma(ys);
                rescaleFullRangeChroma(us);
                rescaleFullRangeChroma(vs);
            }
            return true;
        }
        return lumaInto(f, false, ys, problem) && chroma128Into(f, us, vs, problem);
    }
};

} // namespace
