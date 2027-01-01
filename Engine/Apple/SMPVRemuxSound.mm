// Sound options, listening for voices, and sound that is stored again for Apple’s player.
#import "SMPVRemuxParts.h"

@implementation SMPVRemux (Sound)

#pragma mark - Sound options

- (void)setSound:(shape::Look)look delay:(double)seconds {
    [_condition lock];
    _look=look; _late=fabs(seconds)<.001 ? 0 : seconds;
    [_condition unlock];
}

// Which version of a track has the options as they are now. Called with the lock held.
- (size_t)versionOf:(size_t)source {
    const unsigned channels=[self channelsOf:source];
    shape::Look look=_look;
    const bool pair=look.stereo && channels>2;
    look.stereo=pair;
    if ((!look.any() && !_late) || !_offersSlots) return source;
    size_t best=SIZE_MAX;
    for (size_t i=0;i<_slots.size();i++) {
        Slot &s=_slots[i];
        if (s.fixed || s.source!=source || s.pair!=pair) continue;
        if (s.filled && s.look==look && s.delay==_late) { s.used=++_uses; return _own+i; }
        if (best==SIZE_MAX || s.used<_slots[best].used) best=i;
    }
    if (best==SIZE_MAX) return source;
    Slot &s=_slots[best];
    const size_t track=_own+best;
    s.look=look; s.delay=_late; s.filled=true; s.turn++; s.used=++_uses;
    [self empty:track];
    for (size_t i=0;i<_slots.size();i++) if (Slot &less=_slots[i]; less.with==best) {
        less.look=look; less.look.stereo=less.pair; less.delay=_late; less.turn++;
        [self empty:_own+i];
    }
    return track;
}

// Forgets what was converted of a version that now stands for something else.
- (void)empty:(size_t)track {
    for (NSDictionary<NSNumber *,SMPVPiece *> *pieces in @[_cache,_making]) for (SMPVPiece *piece in pieces.allValues) {
        piece->bytes-=piece->converted[track].length;
        piece->converted[track]=nil; piece->joined[track]=false;
    }
    for (auto i=_tails.begin();i!=_tails.end();) if (i->first.first==track) i=_tails.erase(i); else ++i;
}

- (unsigned)channelsOf:(size_t)source { return source<_wide.size() ? _wide[source] : 0; }

- (NSInteger)ownIndex:(NSInteger)index {
    if (index<0 || index>=(NSInteger)_sounds.size() || _sounds[(size_t)index].entry.empty()) return -1;
    NSInteger option=0;
    for (NSInteger i=0;i<index;i++) option+=!_sounds[(size_t)i].entry.empty();
    return option;
}

- (BOOL)hasHeight:(NSInteger)index {
    const NSInteger own=[self ownIndex:index];
    return own>=0 && own<(NSInteger)_own && (_audio[(size_t)own].raised || _audio[(size_t)own].channelLabel.find("JOC")!=std::string::npos);
}
- (BOOL)canShape:(NSInteger)index { return index>=0 && index<(NSInteger)_shapes.size() && !_shapes[(size_t)index].entry.empty(); }

#pragma mark - Listening for voices

- (void)hear:(NSInteger)index into:(ear::Memory &)memory {
    const NSInteger own=[self canShape:index] ? [self ownIndex:index] : -1;
    if (own<0 || own>=(NSInteger)_own) return;
    // Nobody says anything overhead.
    mkv::Track track=_sounds[(size_t)index];
    track.raised=false;
    const int rate=(int)_shapes[(size_t)index].timescale, channels=(int)_shapes[(size_t)index].outChannels;
    // The network remembers what was before, so one ear hears a whole track, and one at a time.
    std::lock_guard<std::mutex> alone(_hearing);
    if (!_ear || _earOf!=own) { _ear=std::make_unique<ear::Ear>(rate,shape::places(channels)); _earOf=own; }
    while (!_closed) @autoreleasepool {
        SMPVPiece *next=nil;
        size_t place=0;
        [_condition lock];
        for (NSNumber *key in _cache) {
            const size_t at=key.unsignedLongValue;
            if ((next && at>place) || _heard.count({(size_t)own,at})) continue;
            next=_cache[key]; place=at;
        }
        if (next) _heard.insert({(size_t)own,place});
        [_condition unlock];
        if (!next) return;
        // Nothing is added to the sound of a piece in the cache.
        const auto &sound=next->sound[(size_t)own];
        sound::Source source(track,rate,channels,false);
        if (!source.ok()) return;
        double follows=-1;
        for (auto &packet : next->packets[(size_t)own]) {
            const int32_t *samples=nullptr;
            const int got=source.decode(track.strip+mkv::bytes((const uint8_t *)sound.data()+packet.at,packet.size),&samples);
            if (got<=0) continue;
            // The file rounds its times to milliseconds.
            const double said=(packet.tick*_scale-(double)track.delay)/1e9, lasts=(double)got/rate;
            const double at=follows>=0 && (packet.follows || fabs(said-follows)<.02) ? follows : said;
            _ear->hear(samples,(size_t)got,at,lasts,memory,2147483648.);
            follows=at+lasts;
        }
    }
}

// The usual audio track is stored with the video. A converted one isn't, so that only what is heard gets converted.
- (BOOL)soundTravels { return _travels; }

- (BOOL)copies:(size_t)track { return !_audio[track].converted; }

- (BOOL)sendSound:(size_t)track of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give {
    if (!_audio[track].converted) return [self send:1+track of:index while:wanted to:give];
    return [self with:index picture:NO do:^BOOL(SMPVPiece *piece) {
        const std::pair<size_t,size_t> here{track,index}, ahead{track,index ? index-1 : SIZE_MAX};
        // A player that breaks both off can ask for this one first, and for the one before a moment later.
        if (index && self->_broken.erase(ahead) && !self->_tails.count(ahead)) {
            NSDate *soon=[NSDate dateWithTimeIntervalSinceNow:.1];
            while (!self->_closed && !self->_converting.count(ahead) && !self->_tails.count(ahead) && [self->_condition waitUntilDate:soon]) {}
        }
        // The end of the piece before joins on to this one, so let it finish.
        while (self->_converting.count(here) || (index && (self->_making[@(index-1)] || self->_converting.count(ahead))))
            if (![self pause:wanted]) return NO;
        auto found=self->_tails.find(ahead);
        std::shared_ptr<sound::Tail> before=found==self->_tails.end() ? nullptr : found->second;
        NSData *done=piece->converted[track];
        if (done && (piece->joined[track] || !before)) {
            [self->_condition unlock];
            const BOOL gone=give(done);
            [self->_condition lock];
            return gone;
        }
        self->_converting[here]=1;
        self->_broken.erase(here);
        [self->_condition broadcast];
        const mkv::Track &t=self->_audio[track];
        auto after=std::make_shared<sound::Tail>();
        auto *whole=new mkv::Bytes;
        const Slot *slot=track<self->_own ? nullptr : &self->_slots[track-self->_own];
        const size_t source=slot ? slot->source : track;
        const unsigned turn=slot ? slot->turn : 0;
        std::shared_ptr<const shape::Shaper> known;
        sound::Voice voice;
        if (slot) {
            known=self->_known[source];
            voice={slot->look,slot->delay,(int)[self channelsOf:source],known.get()};
        }
        BOOL worked=[self convert:t of:piece track:source as:slot ? &voice : nullptr at:index after:before.get() into:*whole tail:*after while:wanted to:give];
        self->_converting.erase(here);
        if (slot && worked && after->shaper && slot->look.level) self->_known[source]=after->shaper;
        // The options changed meanwhile, and this version now stands for others.
        if (slot && slot->turn!=turn) { delete whole; whole=nullptr; worked=NO; }
        if (worked && !self->_closed) {
            done=[[NSData alloc] initWithBytesNoCopy:whole->size() ? &(*whole)[0] : nullptr length:whole->size() deallocator:^(void *,NSUInteger){ delete whole; }];
            piece->bytes+=done.length-(piece->converted[track] ? piece->converted[track].length : 0);
            piece->converted[track]=done;
            piece->joined[track]=before || !index;
            self->_tails[here]=after;
            // Pieces are asked for in order. The ones far away can start afresh.
            while (self->_tails.size()>24) {
                auto far=self->_tails.begin();
                for (auto i=self->_tails.begin();i!=self->_tails.end();++i)
                    if (llabs((long long)i->first.second-(long long)index)>llabs((long long)far->first.second-(long long)index)) far=i;
                self->_tails.erase(far);
            }
        } else {
            delete whole;
            self->_broken.insert(here);
        }
        [self->_condition broadcast];
        return worked;
    }];
}

// Called with the lock held, which it lets go of while it works.
- (BOOL)convert:(const mkv::Track &)t of:(SMPVPiece *)piece track:(size_t)track as:(const sound::Voice *)voice at:(size_t)index after:(const sound::Tail *)before into:(mkv::Bytes &)whole
           tail:(sound::Tail &)tail while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give {
    std::unique_ptr<sound::Converter> converter;
    sound::Converted out;
    std::vector<sound::Packet> packets;
    uint32_t sequence=(uint32_t)index<<10;
    size_t used=0;
    for (bool done=false;!done;) {
        while (used==piece->packets[track].size() && !piece->ended) if (![self pause:wanted]) return NO;
        if (piece->failed) return NO;
        done=piece->ended;
        packets.assign(piece->packets[track].begin()+(long)used,piece->packets[track].end());
        used+=packets.size();
        mkv::Bytes bytes;
        if (!packets.empty()) {
            const size_t start=packets[0].at;
            bytes=piece->sound[track].substr(start);
            for (auto &p : packets) p.at-=start;
        }
        [_condition unlock];
        _voicing++;
        if (!converter) converter=std::make_unique<sound::Converter>(t,_scale,_pieces[index].start,before,voice);
        bool worked=converter->ok() && converter->feed((const uint8_t *)bytes.data(),packets.data(),packets.size(),out);
        if (worked && done) worked=converter->finish(_pieces[index].start+_pieces[index].length,index+1==_pieces.size(),out,tail);
        _voicing--;
        // Silence would be worse than handing the film to mpv.
        if (done && used>20 && !out.decoded) worked=false;
        // An empty part ends the sound for some readers, so there is one only when there is nothing else.
        if (worked && (out.frames.empty() ? done && whole.empty() : done || out.decoded)) {
            mkv::Bytes part=mkv::fragment(++sequence,(const uint8_t *)out.data.data(),_scale,{{&t,&out.frames}});
            whole+=part;
            worked=give([NSData dataWithBytesNoCopy:&part[0] length:part.size() freeWhenDone:NO]);
            out.frames.clear(); out.data.clear();
        }
        [_condition lock];
        if (!worked) return NO;
    }
    return YES;
}
@end
