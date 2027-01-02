#pragma once
// Where the second picture layer of a Dolby Vision film waits, from when it arrives until it is drawn. A minute of it can
// have 100 MB, so it goes into files that nobody else sees and that are gone when this is.
#include <fcntl.h>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <sys/mman.h>
#include <unistd.h>
#include "DolbyLayers.h"

namespace dolby {
class Store {
public:
    class Bytes {
        mkv::Bytes _own;
        void *_file=MAP_FAILED; size_t _size;
    public:
        Bytes(mkv::Bytes &&d,const std::string &folder) : _size(d.size()) {
            std::string name=folder+"/second.XXXXXX";
            const int file=_size ? mkstemp(&name[0]) : -1;
            if (file>=0) {
                unlink(name.c_str());
                size_t done=0;
                for (ssize_t n;done<_size && (n=write(file,d.data()+done,_size-done))>0;) done+=(size_t)n;
                if (done==_size) _file=mmap(nullptr,_size,PROT_READ,MAP_PRIVATE,file,0);
                ::close(file);
            }
            if (_file==MAP_FAILED) _own=std::move(d);
        }
        Bytes(const Bytes &)=delete;
        ~Bytes() { if (_file!=MAP_FAILED) munmap(_file,_size); }
        bool filed() const { return _file!=MAP_FAILED; }
        const uint8_t *data() const { return filed() ? (const uint8_t *)_file : (const uint8_t *)_own.data(); }
    };
    // As they are in the file, which is the order they are decoded in. Without a recipe the first layer stays as it is.
    struct Picture {
        size_t at=0, size=0;
        double seconds=0;
        std::shared_ptr<const Recipe> recipe;
        std::shared_ptr<const Bytes> bytes;
        const uint8_t *data() const { return bytes->data()+at; }
    };
    enum class Here { No, Yes, Over };          // not yet or not any more, there, or the piece has no more

    explicit Store(std::string folder,size_t files=400u<<20,size_t memory=48u<<20) : _folder(std::move(folder)), _files(files), _memory(memory) {}

    // Adds what a frame of the film has of the second layer to d. said is the recipe of the frame before.
    static Picture take(const mkv::Bytes &frame,unsigned lengthSize,double seconds,mkv::Bytes &d,std::shared_ptr<const Recipe> &said) {
        Picture p; mkv::Bytes metadata; Recipe recipe;
        p.at=d.size(); p.seconds=seconds;
        const Read read=splitFrame((const uint8_t *)frame.data(),frame.size(),lengthSize,d,metadata) && !metadata.empty()
            ? readRecipe((const uint8_t *)metadata.data(),metadata.size(),recipe) : Read::Bad;
        if (read==Read::New) said=std::make_shared<const Recipe>(std::move(recipe));
        if (read==Read::Bad) said=nullptr;
        p.size=d.size()-p.at; p.recipe=said;
        return p;
    }
    // Pictures of a piece from the one with this number on. A piece can come more than once, and then only what is new counts.
    void add(size_t piece,size_t first,std::vector<Picture> pictures,mkv::Bytes &&d,bool last,size_t near) {
        size_t known;
        { std::lock_guard<std::mutex> hold(_lock); known=_kept[piece].pictures.size(); }
        if (known<first || (known>=first+pictures.size() && !last)) return;
        const size_t size=d.size();
        auto bytes=std::make_shared<const Bytes>(std::move(d),_folder);
        std::lock_guard<std::mutex> hold(_lock);
        Kept &kept=_kept[piece];
        known=kept.pictures.size();
        if (known<first+pictures.size()) {
            (bytes->filed() ? kept.filed : kept.held)+=size;
            for (size_t i=known-first;i<pictures.size();i++) {
                pictures[i].bytes=bytes;
                _adds=_adds || (pictures[i].recipe && pictures[i].recipe->adds);
                kept.pictures.push_back(std::move(pictures[i]));
            }
        }
        kept.whole=kept.whole || last;
        while (_kept.size()>1) {
            size_t filed=0, held=0;
            for (auto &one : _kept) { filed+=one.second.filed; held+=one.second.held; }
            if (filed<=_files && held<=_memory) break;
            // What is behind goes before what is still to come.
            auto cost=[&](size_t i) { return i<near ? 3*(near-i) : i-near; };
            auto far=_kept.begin();
            for (auto i=_kept.begin();i!=_kept.end();++i) if (cost(i->first)>cost(far->first)) far=i;
            _kept.erase(far);
        }
    }
    Here get(size_t piece,size_t number,Picture &out) const {
        std::lock_guard<std::mutex> hold(_lock);
        const auto found=_kept.find(piece);
        if (found==_kept.end()) return Here::No;
        if (number<found->second.pictures.size()) { out=found->second.pictures[number]; return Here::Yes; }
        return found->second.whole ? Here::Over : Here::No;
    }
    // The film has a second layer with a picture in it, as far as it came in.
    bool adds() const { std::lock_guard<std::mutex> hold(_lock); return _adds; }
    void clear() { std::lock_guard<std::mutex> hold(_lock); _kept.clear(); }
private:
    struct Kept { std::vector<Picture> pictures; size_t filed=0, held=0; bool whole=false; };
    mutable std::mutex _lock;
    std::string _folder;
    size_t _files, _memory;
    std::map<size_t,Kept> _kept;
    bool _adds=false;
};
}
