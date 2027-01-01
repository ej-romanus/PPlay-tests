#pragma once
// Single pictures of one ordinary copy, in full size and as the film has them. Only HDRFrames.mm uses this.
#include "HDRFramesMatch.h"

namespace {

/// Copies what was decoded, without changing a value. What isn't 4:2:0 in 8 or 10 bits, or is HDR, says why it can't.
static bool filmPicture(const AVFrame *f, int matrix, FilmPicture &out, std::string &problem) {
    if (f->color_trc == AVCOL_TRC_SMPTE2084 || f->color_trc == AVCOL_TRC_ARIB_STD_B67) {
        problem = "This copy is HDR. The pictures have to come from an ordinary one.";
        return false;
    }
    problem = "This kind of picture isn’t supported.";
    out.matrix = f->colorspace != AVCOL_SPC_UNSPECIFIED ? (int)f->colorspace : matrix;
    const auto pf = (AVPixelFormat)f->format;
    if (pf == AV_PIX_FMT_VIDEOTOOLBOX) {
        CVPixelBufferRef pb = (CVPixelBufferRef)f->data[3];
        int shift = 0, l2w = 0, l2h = 0;
        if (!pb || !cvPixelFormatInfo(CVPixelBufferGetPixelFormatType(pb), false, out.bits, shift, l2w, l2h, out.full) || l2w != 1 || l2h != 1 ||
            CVPixelBufferGetPlaneCount(pb) < 2 || (int)CVPixelBufferGetWidthOfPlane(pb, 0) < f->width || (int)CVPixelBufferGetHeightOfPlane(pb, 0) < f->height ||
            (int)CVPixelBufferGetWidthOfPlane(pb, 1) < (f->width + 1) / 2 || (int)CVPixelBufferGetHeightOfPlane(pb, 1) < (f->height + 1) / 2) return false;
        if (CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess) {
            problem = "Couldn’t read hardware video frame.";
            return false;
        }
        out.full = out.full || f->color_range == AVCOL_RANGE_JPEG;
        const auto copy = out.bits > 8 ? copyPicture<uint16_t> : copyPicture<uint8_t>;
        copy((const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 0), (ptrdiff_t)CVPixelBufferGetBytesPerRowOfPlane(pb, 0),
             (const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(pb, 1), (ptrdiff_t)CVPixelBufferGetBytesPerRowOfPlane(pb, 1),
             nullptr, 0, f->width, f->height, shift, out);
        CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
        return true;
    }
    if (pf != AV_PIX_FMT_YUV420P && pf != AV_PIX_FMT_YUVJ420P && pf != AV_PIX_FMT_YUV420P10LE) return false;
    out.bits = supportedSWBits(pf, false, out.full);
    out.full = out.full || f->color_range == AVCOL_RANGE_JPEG;
    const auto copy = out.bits > 8 ? copyPicture<uint16_t> : copyPicture<uint8_t>;
    copy(f->data[0], f->linesize[0], f->data[1], f->linesize[1], f->data[2], f->linesize[2], f->width, f->height, 0, out);
    return true;
}

/// More than one copy of the film, so that a slow server doesn't make every picture wait for the one before. Few, because each holds a
/// whole picture.
static std::vector<std::unique_ptr<OpenedFilm>> openedForPictures(std::unique_ptr<OpenedFilm> first, const FilmSpec &spec, const RemoteMeta &meta,
                                                                  PPHDRRangeSession *rangeSession, AbortToken &abortTok, std::atomic<bool> &rateLimited,
                                                                  double minimumDuration) {
    const int count = std::min(3, chooseWorkerCount(spec, first->video->codecpar->width, first->video->codecpar->height, true));
    std::vector<std::unique_ptr<OpenedFilm>> films((size_t)std::max(1, count));
    films[0] = std::move(first);
    runParallel(films.size(), [&](size_t idx) {
        if (idx == 0) return;
        if (!spec.isFileURL && !abortTok.waitMilliseconds(60 * (int)idx)) return;
        if (rateLimited.load(std::memory_order_relaxed)) return;
        auto film = std::make_unique<OpenedFilm>();
        std::string ignore;
        if (film->open(spec, meta, rangeSession, minimumDuration, 2, &abortTok, &rateLimited, (uint32_t)(idx + 10), false, ignore)) films[idx] = std::move(film);
    });
    films.erase(std::remove(films.begin(), films.end(), nullptr), films.end());
    return films;
}

struct SavedPictures {
    std::vector<float> times;
    /// Its size, bits and colours, without the picture.
    FilmPicture like;
    std::string problem;
    bool diskFailed = false;
};

/// Writes `wanted` pictures, spread evenly over the film, each as soon as it is there. They are numbered in the order they come in.
static SavedPictures savePictures(std::vector<std::unique_ptr<OpenedFilm>> &films, int wanted, NPZFile &file, AbortToken &abortTok, ProgressGate &gate) {
    SavedPictures saved;
    std::set<long long> seen;
    std::mutex mu;              // for the file and the two above
    std::atomic<int> next{0}, done{0}, count{0};

    // Whether this place has its picture.
    auto take = [&](OpenedFilm &film, double at) -> bool {
        FramePtr frame = film.key(at);
        if (!frame || (frame->flags & AV_FRAME_FLAG_CORRUPT)) return false;
        const double time = film.frameTime(frame.get());
        {
            // Two places can have the same key frame before them.
            std::lock_guard<std::mutex> lock(mu);
            if (!seen.insert(std::llround(time * 1000.0)).second) return false;
        }
        FilmPicture picture;
        std::string why;
        if (!filmPicture(frame.get(), film.colorSpace, picture, why)) {
            std::lock_guard<std::mutex> lock(mu);
            if (saved.problem.empty()) saved.problem = why;
            abortTok.triggerStageAbort();
            return false;
        }
        frame.reset();
        if (picture.light < kNearBlack) return false;
        const auto y = NPZFile::pack(std::move(picture.y), zlibDeflateRaw), c = NPZFile::pack(std::move(picture.c), zlibDeflateRaw);
        std::lock_guard<std::mutex> lock(mu);
        if (abortTok.cancelled()) return false;
        if (saved.times.empty()) saved.like = std::move(picture);
        else if (picture.bits != saved.like.bits) return false;
        char number[16];
        std::snprintf(number, sizeof(number), "%02d.npy", (int)saved.times.size());
        if (!file.add(std::string("y") + number, y) || !file.add(std::string("c") + number, c)) {
            saved.diskFailed = true;
            abortTok.triggerStageAbort();
            return false;
        }
        saved.times.push_back((float)time);
        count.store((int)saved.times.size());
        return true;
    };

    runParallel(films.size(), [&](size_t idx) {
        for (int place; (place = next.fetch_add(1)) < wanted && !abortTok.cancelled();) {
            // The middle of its part of the film, or where that is black or can't be read, another moment of the same part.
            for (const double aside : {0.0, 0.25, -0.25, 0.4, -0.4}) {
                bool found = false;
                @autoreleasepool {
                    found = take(*films[idx], films[idx]->length * (0.03 + 0.94 * (place + 0.5 + aside) / wanted));
                }
                if (found || abortTok.cancelled()) break;
            }
            const int tried = done.fetch_add(1) + 1;
            gate.emit(PPHDRFrameStageIndexingOrdinary, (double)tried / (double)wanted, count.load(), true);
        }
    });
    return saved;
}

} // namespace
