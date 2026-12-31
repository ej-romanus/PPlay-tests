// Makes the pieces of the film as they are asked for, and keeps a few.
#import "SMPVRemuxParts.h"

static mkv::Bytes inflated(const mkv::Bytes &packed) {
    z_stream z{};
    if (inflateInit(&z)!=Z_OK) return {};
    z.next_in=(Bytef *)packed.data(); z.avail_in=(uInt)packed.size();
    mkv::Bytes whole;
    Bytef part[16384];
    int result;
    do {
        z.next_out=part; z.avail_out=sizeof part;
        result=inflate(&z,Z_NO_FLUSH);
        whole.append((const char *)part,sizeof part-z.avail_out);
    } while (result==Z_OK && whole.size()<(16u<<20));       // a damaged one could go on for ever
    inflateEnd(&z);
    return result==Z_STREAM_END ? whole : mkv::Bytes{};
}

@implementation SMPVRemux (Pieces)

// A piece that FilmSource reads, as the part of an MKV it would be.
- (NSData *)clusters:(size_t)index arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted peeks:(BOOL)peeks {
    mkv::Bytes all;
    const bool worked=_source->read(index,all,[&] {
        @autoreleasepool { arrived([NSData dataWithBytesNoCopy:&all[0] length:all.size() freeWhenDone:NO]); }
    },[&]{ return !self->_closed && wanted(); },peeks);
    return worked ? Wrapped(std::move(all)) : nil;
}

// From which cluster on to read a loose piece. NO when that can't be found out.
- (BOOL)edge:(size_t)index into:(uint64_t &)found while:(BOOL (^)(void))wanted {
    [_condition lock];
    const auto known=_edges.find(index);
    const bool settled=known!=_edges.end();
    if (settled) found=known->second;
    [_condition unlock];
    if (settled) return YES;
    const auto second=(int64_t)(1e9/_scale);
    size_t firm=index;
    while (_pieces[firm].loose) firm--;
    const auto start=(int64_t)_pieces[index].cue.time, before=(int64_t)_pieces[firm].cue.time;
    for (int64_t back=MIN((int64_t)(_apart*(double)second),start-before);;back=MIN(back*3,start-before)) {
        uint64_t from=0;
        if (![self clusterBefore:start-back into:from while:wanted]) return NO;
        bool there=false, keyed=false, pictures=false;
        size_t looked=0, place=0;
        NSData *rest=nil;
        const bool *done=&there;             // a block would work on copies of these
        auto look=[&](NSData *data) {
            if (there || data.length<looked+(looked ? 256<<10 : 0)) return;
            looked=data.length;
            const auto *p=(const uint8_t *)data.bytes;
            size_t key=SIZE_MAX, sound=SIZE_MAX;
            uint64_t need=0;
            mkv::walk(p,data.length,need,[&](const mkv::Block &b) {
                if (b.track==self->_video.number) {
                    if (b.tick>start) there=true;
                    else { pictures=true; if (b.key || mkv::startable(self->_marks,p+b.at,b.left,b.complete)==1) key=b.at; }
                } else if (b.tick>=start && b.tick<start+second) sound=MIN(sound,b.at);
                // There are no pictures any more.
                if (b.tick>start+3*second) there=true;
                return !there;
            });
            if (!there) return;
            keyed=key!=SIZE_MAX;
            place=mkv::clusterOf(p,data.length,MIN(key,sound));
            if (key==SIZE_MAX && sound==SIZE_MAX) place=0;
            [self notePlaces:data from:from];
            // The piece itself is read next.
            if (data.length-place<=kLargestRest) rest=[NSData dataWithBytes:p+place length:data.length-place];
        };
        NSData *all=[_reader read:_segment+from count:MIN(kLargestLook,_end-_segment-from)
                             arrived:^(NSData *data){ look(data); } while:^BOOL{ return !*done && wanted(); }];
        if (all) { looked=0; look(all); }
        else if (!there) return NO;
        found=from+place;
        [_condition lock];
        _rest=rest;
        _restAt=_segment+found;
        [_condition unlock];
        if (keyed || !pictures || back>=start-before) break;
    }
    [_condition lock];
    _edges[index]=found;
    [_condition unlock];
    return YES;
}

// Pictures from before a piece, for one that has none of its own: a keyframe, and those up to the last one if they aren't too large.
- (std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>>)stillFor:(size_t)index while:(BOOL (^)(void))wanted {
    const auto start=(int64_t)llround(_pieces[index].start*1e9/_scale), ticks=(int64_t)(1e9/_scale);
    // One that isn't loose has pictures, unless they are damaged.
    size_t firm=_source ? 0 : index && !_pieces[index].loose ? index-1 : index;
    while (_pieces[firm].loose) firm--;
    [_condition lock];
    auto still=_still;
    [_condition unlock];
    if (still && still->front().second<=start && (_source || still->front().second>=(int64_t)_pieces[firm].cue.time)) return still;
    std::vector<mkv::Frame> found;
    bool enough=false;
    size_t looked=0;
    auto look=[&](NSData *data) {
        if (enough || data.length<looked+(looked ? 1<<20 : 0)) return;
        looked=data.length;
        const auto *p=(const uint8_t *)data.bytes;
        uint64_t need=0;
        found.clear();
        mkv::walk(p,data.length,need,[&](const mkv::Block &b) {
            if (b.track!=self->_video.number) enough=!found.empty() && b.tick>found.back().tick+5*ticks;
            else if (b.complete && !b.frames.empty()) {
                const bool key=b.key || mkv::startable(self->_marks,p+b.at,b.left,true)==1;
                enough=!found.empty() && b.tick>start;
                if (key && !enough) found.clear();
                if (!enough && (key || !found.empty())) found.push_back({b.frames[0].first,b.frames[0].second,b.tick,key});
                enough=enough || (self->_source && !found.empty());
            }
            return !enough;
        });
    };
    const bool *done=&enough;                // a block would work on a copy
    void (^arrived)(NSData *)=^(NSData *data){ look(data); };
    __block NSData *latest=nil;
    BOOL (^more)(void)=^BOOL{ return !*done && wanted(); };
    void (^keep)(NSData *)=^(NSData *data){ latest=data; arrived(data); };
    const uint64_t at=_segment+_pieces[firm].cue.cluster;
    NSData *all=_source ? [self clusters:firm arrived:keep while:more peeks:YES] : [_reader read:at count:MIN(kLargestEnd,_end-at) arrived:keep while:more];
    if (all) { latest=all; looked=0; look(all); }
    return found.empty() || !latest ? nullptr : [self still:found of:(const uint8_t *)latest.bytes];
}
- (std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>>)still:(const std::vector<mkv::Frame> &)pictures of:(const uint8_t *)source {
    size_t first=pictures.size(), size=0;
    while (first && !pictures[first-1].key) size+=pictures[--first].size;
    if (!first--) return nullptr;
    size+=pictures[first].size;
    auto still=std::make_shared<std::vector<std::pair<mkv::Bytes,int64_t>>>();
    for (size_t i=first;i<(size<=kLargestStill ? pictures.size() : first+1);i++) still->push_back({mkv::bytes(source+pictures[i].at,pictures[i].size),pictures[i].tick});
    return still;
}

// Where in the file a piece is, and how much of it to read. Only a guess when the next one is loose. NO when it can't be found.
- (BOOL)find:(size_t)index from:(uint64_t &)from size:(uint64_t &)size while:(BOOL (^)(void))wanted {
    const Piece &piece=_pieces[index];
    uint64_t cluster=piece.cue.cluster;
    if (piece.loose && ![self edge:index into:cluster while:wanted]) return NO;
    from=_segment+cluster;
    uint64_t to=_end;
    if (index+1<_pieces.size()) {
        const Piece &next=_pieces[index+1];
        if (next.loose) {
            [_condition lock];
            to=_segment+[self guess:(int64_t)next.cue.time after:nullptr before:nullptr];
            [_condition unlock];
            to=MIN(MAX(to,from)+(1<<20),from+kLargestPiece);
        } else to=_segment+next.cue.cluster+next.cue.relative+8192;
        to=MIN(to,_end);
    }
    size=to>from ? to-from : 0;
    return YES;
}

// Pictures at the start of a piece can be stored as changes to those at the end of the one before it. These are that end, or
// nothing when it isn't needed or isn't there, and then those few pictures are left out.
- (std::vector<std::pair<mkv::Bytes,int64_t>>)endBefore:(size_t)index leaning:(const std::vector<mkv::Frame> &)pictures {
    bool leans=film::Redraw::undated(_marks);
    for (size_t i=1;i<pictures.size() && i<16;i++) leans|=pictures[i].tick<pictures[0].tick;
    if (!index || !leans) return {};
    [_condition lock];
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    while (!_closed && !_ends.count(index-1) && _making[@(index-1)] && CFAbsoluteTimeGetCurrent()-began<5) [_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
    const auto found=_ends.find(index-1);
    const auto end=found==_ends.end() ? nullptr : found->second;
    [_condition unlock];
    return end ? *end : std::vector<std::pair<mkv::Bytes,int64_t>>();
}
- (void)keepEnd:(const std::vector<mkv::Frame> &)pictures of:(NSData *)data for:(size_t)index {
    size_t first=pictures.size(), size=0;
    while (first && !pictures[first-1].key) size+=pictures[--first].size;
    if (!first || size>kLargestEnd) return;
    const auto *p=(const uint8_t *)data.bytes;
    auto end=std::make_shared<std::vector<std::pair<mkv::Bytes,int64_t>>>();
    for (size_t i=first-1;i<pictures.size();i++) end->push_back({mkv::bytes(p+pictures[i].at,pictures[i].size),pictures[i].tick});
    [_condition lock];
    _ends[index]=end;
    while (_ends.size()>3) _ends.erase(_ends.begin()->first==index ? std::prev(_ends.end()) : _ends.begin());
    [_condition broadcast];
    [_condition unlock];
}

// Whoever plays on wants the next loose piece, and that starts in what has just been read.
- (void)notePlaces:(NSData *)data from:(uint64_t)from {
    mkv::Cursor c((const uint8_t *)data.bytes,data.length);
    [_condition lock];
    while (c.at<c.n) {
        const size_t start=c.at;
        mkv::Cursor::Element e;
        if (!c.header(e) || e.unknown) break;
        if (e.id==0x1F43B675) {
            int64_t time=0;
            if (mkv::findCluster(c.p+start,MIN(c.n-start,(size_t)256),0,INT64_MAX,&time)==0) _places[time]=from+start;
        }
        if (e.size>c.n-e.data) break;
        c.at=e.data+(size_t)e.size;
    }
    [_condition unlock];
}

// Reads on from a place until over is set, which look does, or the file ends. It starts with as much as there probably is. Without
// over it reads just that much. had is the start of it, if that is there already.
- (NSData *)readOpen:(uint64_t)from had:(NSData *)had guess:(uint64_t)size until:(const BOOL *)over look:(void (^)(NSData *))look while:(BOOL (^)(void))wanted {
    NSMutableData *held=had ? [had mutableCopy] : [NSMutableData data];
    if (had) look(held);
    while (over ? !*over && held.length<=kLargestPiece : held.length<size) {
        const NSUInteger before=held.length;
        if (from+before>=_end) break;
        void (^take)(NSData *)=^(NSData *part) {
            const NSUInteger had=held.length-before;
            if (part.length>had) [held appendBytes:(const char *)part.bytes+had length:part.length-had];
            look(held);
        };
        NSData *part=[_reader read:from+before count:MIN(before<size ? size-before : (uint64_t)4<<20,_end-from-before) arrived:take while:^BOOL{ return !(over && *over) && wanted(); }];
        if (part) take(part);
        else if (!over || !*over) return nil;
    }
    [_reader forget:from+had.length];        // what was fetched ahead and lies behind the end
    if (over) [self notePlaces:held from:from-_segment];
    return held.length<=kLargestPiece ? held : nil;
}

// Fills a piece and gives out its parts as the file arrives, so that a player needn't wait for all of it.
- (BOOL)fill:(SMPVPiece *)built at:(size_t)index while:(BOOL (^)(void))wanted {
    const Piece &piece=_pieces[index];
    bool last=index+1==_pieces.size();
    uint64_t from=0, size=0;
    if (!_source && (![self find:index from:from size:size while:wanted] || !size || size>kLargestPiece)) return NO;
    if (!_source) {
        [_condition lock];
        const uint64_t next=from+(piece.loose && _restAt==from ? _rest.length : 0);
        [_condition unlock];
        [_reader leave:next];
    }
    const bool open=!last && _pieces[index+1].loose;           // nobody knows yet where in the file it ends
    const auto ticks=(int64_t)(1e9/_scale);   // a second
    std::vector<mkv::Frame> video;
    std::vector<std::vector<mkv::Frame>> audio(_own);
    std::map<int64_t,std::pair<size_t,size_t>> others;          // of the second layer's track, by tick
    struct Line { size_t at,size; int64_t tick,length; };       // in ticks, or 0 when it isn't said
    std::vector<std::vector<Line>> said(_lines.size());
    // When its sound starts and ends, and its pictures. FilmSource gives exactly what belongs to a piece.
    const auto starts=(int64_t)llround(piece.start*1e9/_scale), ends=(int64_t)llround((piece.start+piece.length)*1e9/_scale);
    int64_t opens=_source ? INT64_MIN : (int64_t)piece.cue.time;
    const int64_t closes=last || _source || open ? INT64_MAX : (int64_t)_pieces[index+1].cue.time;
    // Pictures outside of these are only there for others to lean on.
    const bool cut=_source && _source->cut;
    int64_t first=piece.loose || (cut && index) ? starts : INT64_MIN;
    const int64_t behind=open || (cut && !last) ? ends : INT64_MAX;
    uint64_t need=0;
    BOOL over=NO;                            // everything that belongs to an open piece is there
    size_t follows=SIZE_MAX;                 // where the next piece starts, if that is loose
    // Finds out which keyframe a loose piece starts from, and when an open one is over.
    auto settle=[&](NSData *data) {
        const auto *p=(const uint8_t *)data.bytes;
        std::vector<int64_t> keys;
        std::vector<size_t> places;
        std::vector<bool> heard(self->_own);
        int64_t now=INT64_MIN, reached=INT64_MIN;
        size_t sound=SIZE_MAX;
        uint64_t unused=0;
        mkv::walk(p,data.length,unused,[&](const mkv::Block &b) {
            now=MAX(now,b.tick);
            if (b.track==self->_video.number) {
                reached=MAX(reached,b.tick);
                if (b.key || mkv::startable(self->_marks,p+b.at,b.left,b.complete)==1) { keys.push_back(b.tick); places.push_back(b.at); }
            } else if (b.tick>=ends) for (size_t i=0;i<self->_own;i++) if (self->_audio[i].number==b.track) { heard[i]=true; sound=MIN(sound,b.at); }
            return true;
        });
        // Then there are no pictures any more.
        const bool rests=now>MAX(reached,starts)+5*ticks || from+data.length>=_end;
        if (piece.loose) {
            opens=INT64_MAX;
            for (const int64_t key : keys) if (key<=starts || opens==INT64_MAX) opens=key;
            // Another one could still come before it starts.
            if (opens<starts && reached<=starts && !rests) opens=INT64_MAX;
        }
        if (!open) return;
        // A picture can be stored up to 16 pictures after one that is shown later, and sound a little after the picture it belongs to.
        // One that has stopped isn't waited for.
        over=(reached>ends+ticks || (rests && now>ends)) && (now>ends+3*ticks || std::find(heard.begin(),heard.end(),false)==heard.end());
        if (!over) return;
        // Without pictures there it needs no keyframe either.
        if (reached>ends-5*ticks) for (size_t i=0,key=SIZE_MAX;i<keys.size();i++) if (keys[i]<=ends) { key=places[i]; if (i+1==keys.size() || keys[i+1]>ends) sound=MIN(sound,key); }
        if (sound!=SIZE_MAX) follows=mkv::clusterOf(p,data.length,sound);
    };
    bool mends=false;                        // some of it is damaged
    auto scan=[&](NSData *data) {
        video.clear();
        for (auto &a : audio) a.clear();
        for (auto &t : said) t.clear();
        others.clear();
        if (piece.loose || open) settle(data);
        // The first piece also keeps anything stored ahead of its keyframe. FilmSource gives nothing that belongs elsewhere.
        bool started=index==0 || self->_source;
        need=0;
        const auto *p=(const uint8_t *)data.bytes;
        const mkv::Parse result=mkv::walk(p,data.length,need,[&](const mkv::Block &b) {
            bool picture=b.track==self->_video.number;
            const bool key=picture && (b.key || mkv::startable(self->_marks,p+b.at,b.left,b.complete)==1);
            if (key) {
                if (b.tick>=closes) return false;
                else if (b.tick>=opens) started=true;
            }
            // Next to a loose piece the time decides whose sound it is. Elsewhere the place in the file does.
            const bool layer=self->_second.number && self->_second.number==b.track;
            // Those that come before the keyframe lean on what isn't there.
            if (picture && piece.loose && b.tick<opens) return true;
            if (!b.complete || (picture ? !started : piece.loose ? !layer && b.tick<starts : !started)) return true;
            if (!picture && !layer && open && b.tick>=ends) return true;
            if (picture) {
                for (auto &f : b.frames) video.push_back({f.first,f.second,b.tick,key});
                return true;
            }
            if (self->_second.number && self->_second.number==b.track) {
                for (auto &f : b.frames) others[b.tick]=f;
                return true;
            }
            for (size_t i=0;i<self->_own;i++) if (self->_audio[i].number==b.track) {
                double step=self->_audio[i].frameSamples*1e9/self->_audio[i].timescale/self->_scale;
                for (size_t k=0;k<b.frames.size();k++)
                    audio[i].push_back({b.frames[k].first,b.frames[k].second,self->_audio[i].converted ? b.tick : b.tick+llround(k*step),!k});
                return true;
            }
            for (size_t i=0;i<self->_lines.size();i++) if (self->_lines[i].number==b.track)
                for (auto &f : b.frames) said[i].push_back({f.first,f.second,b.tick,b.duration>0 ? (int64_t)b.duration : 0});
            return true;
        },mends);
        // None of its own leans on what comes after them.
        while (!video.empty() && video.back().tick>=behind) video.pop_back();
        return result;
    };
    // What the piece says so far, for drawing over the picture. That shows long before all of it is here.
    size_t kept=0;
    std::vector<std::string> text(_captions.size());
    // The subtitles of MP4s start from where the piece before left off, and from the same place each time.
    std::vector<lines::Reader> readers;
    const int64_t begins=llround(piece.start*1000);
    [_condition lock];
    for (size_t i=0;i<_lines.size();i++) {
        const auto known=_read.find({i,index});
        lines::Reader reader=known==_read.end() ? lines::Reader(_lines[i].codec) : known->second;
        if (reader.goesOn()) { _read.insert({{i,index},reader}); reader.begin(begins); }
        readers.push_back(std::move(reader));
    }
    [_condition unlock];
    auto publish=[&](NSData *data,bool whole) {
        size_t count=0;
        for (auto &t : said) count+=t.size();
        if (count==kept && !whole) return;
        kept=count;
        const auto *p=(const uint8_t *)data.bytes;
        SMPVLines *lines=[SMPVLines new];
        lines->packets.resize(_lines.size());
        lines->durations.resize(_lines.size());
        for (size_t i=0;i<_lines.size();i++) if (mkv::boxedSubtitle(_lines[i])) {
            const mkv::Track &track=_lines[i];
            const int option=_captionOptions[i];
            lines::Reader reader=readers[i];
            std::vector<lines::Line> read;
            for (auto &one : said[i]) reader.read(p+one.at,one.size,llround(one.tick*_scale/1e6),llround(one.length*_scale/1e6),read);
            if (whole) {
                const int64_t ends=llround((piece.start+piece.length)*1000);
                reader.end(ends,read);
                [_condition lock];
                if (reader.goesOn()) _read.insert({{i,index+1},reader});
                [_condition unlock];
            }
            for (auto &one : read) {
                if (whole && option>=0) text[(size_t)option]+=mkv::cue(track,one.text,one.start/1e3,one.length>0 ? one.length/1e3 : 3);
                lines->packets[i].push_back({lines->data.size(),one.text.size(),llround(one.start*1e6/_scale)});
                lines->durations[i].push_back(one.length>0 ? one.length : -1);
                lines->data+=one.text;
            }
        } else for (auto &one : said[i]) {
            const mkv::Track &track=_lines[i];
            const int option=_captionOptions[i];
            mkv::Bytes line=mkv::bytes(p+one.at,one.size);
            if (track.deflated) line=inflated(line); else line.insert(0,track.strip);
            // A place stays taken, since those who read on count from here.
            if (whole && option>=0 && !line.empty() && mkv::textSubtitle(track)) text[(size_t)option]+=mkv::cue(track,line,one.tick*_scale/1e9,one.length ? one.length*_scale/1e9 : 3);
            lines->packets[i].push_back({lines->data.size(),line.size(),one.tick});
            lines->durations[i].push_back(one.length ? llround(one.length*_scale/1e6) : -1);
            lines->data+=line;
        }
        // One that goes on into the next piece is in both, and AVPlayer knows it again.
        if (whole) for (auto &[option,all] : _aheadText) for (auto &line : all)
            if (line.from<piece.start+piece.length && line.to>piece.start) text[option]+=line.text;
        [self keep:lines for:index];
    };
    // What has been given out: pictures, and packets of each sound.
    size_t done=0, layered=0;                // the second counts those that are in _layer
    std::unique_ptr<film::Redraw::Run> drawing=_redraw ? _redraw->run() : nullptr;
    if (_redraw && !drawing) return NO;
    bool stuck=false;                        // it can't be redrawn, or nobody wants it any more
    std::vector<size_t> heard(_own);
    int64_t shown=0;
    uint32_t sequence=(uint32_t)index<<10;
    mkv::Bytes dolby;
    const auto second=self.convertsDolby ? _layer : nullptr;
    int64_t lasts=INT64_MIN;                 // how long the last picture stays, if none follows for a while
    std::shared_ptr<const dolby::Recipe> recipe;
    auto give=[&](NSData *data,size_t until,bool rest) {
        const auto *source=(const uint8_t *)data.bytes;
        std::vector<mkv::Frame> pictures(video.begin()+(long)done,video.begin()+(long)until);
        if (!done && !pictures.empty()) pictures.front().key=true;
        mkv::Bytes converted;
        if (drawing) {
            if (!done && first==INT64_MIN) for (auto &f : [self endBefore:index leaning:pictures]) drawing->recall((const uint8_t *)f.first.data(),f.first.size(),f.second);
            int64_t early=INT64_MIN;         // what is on when the piece starts
            for (auto &f : video) if (f.tick<first) early=MAX(early,f.tick);
            std::vector<mkv::Frame> redrawn;
            for (size_t i=0;i<pictures.size() && !stuck;i++) {
                const int64_t tick=pictures[i].tick;
                stuck=!drawing->feed(source+pictures[i].at,pictures[i].size,tick,converted,redrawn,tick==early || (tick>=first && tick<behind)) || (i%8==7 && !wanted());
            }
            if (rest && !stuck) stuck=!drawing->finish(converted,redrawn);
            if (stuck) return;
            pictures.swap(redrawn);
        }
        for (auto &f : pictures) shown=MAX(shown,f.tick);
        if (self.convertsDolby) {
            size_t total=0;
            for (auto &f : pictures) total+=f.size+64;
            converted.reserve(total);
            std::vector<dolby::Store::Picture> added;
            mkv::Bytes layer;
            for (auto &f : pictures) {
                mkv::Bytes frame=_strip+mkv::bytes(source+f.at,f.size);
                if (const auto other=others.find(f.tick);other!=others.end())
                    dolby::join(frame,_nalLength,_second.strip+mkv::bytes(source+other->second.first,other->second.second),dolby::lengthSize(_second));
                f.at=converted.size();
                if (!dolby::convertFrame(frame,_nalLength,dolby,converted)) converted+=frame;
                f.size=converted.size()-f.at;
                if (second && f.tick>=first && f.tick<behind) added.push_back(dolby::Store::take(frame,_nalLength,f.tick*_scale/1e9,layer,recipe));
            }
            if (second) {
                const size_t count=added.size();
                second->add(index,layered,std::move(added),std::move(layer),rest,[self pieceAt:self.near]);
                layered+=count;
            }
        }
        mkv::fit(video,pictures,_video.timescale*_scale/1e9,first,behind);
        std::vector<std::vector<mkv::Frame>> sounds(_own);
        for (size_t i=0;i<_own;i++)
            while (heard[i]<audio[i].size() && (rest || audio[i][heard[i]].tick<=shown)) sounds[i].push_back(audio[i][heard[i]++]);
        // A 4K part can be large. Hand the buffer over instead of copying it.
        auto pack=[&](const std::vector<mkv::Samples> &tracks) { return Wrapped(mkv::fragment(++sequence,source,_scale,tracks)); };
        std::vector<NSData *> parts(1+_own);
        std::vector<mkv::Samples> both{{&_video,&pictures,self.convertsDolby || drawing ? (const uint8_t *)converted.data() : nullptr,rest ? lasts : INT64_MIN}};
        if ([self soundTravels]) both.push_back({&_audio[(size_t)_chosen],&sounds[(size_t)_chosen]});
        if (!pictures.empty() || !both.back().frames->empty() || (rest && built->lanes[0].empty())) parts[0]=pack(both);
        for (size_t i=0;i<_own;i++)
            if (!_audio[i].converted && (!sounds[i].empty() || (rest && built->lanes[1+i].empty()))) parts[1+i]=pack({{&_audio[i],&sounds[i]}});
        done=until;
        [_condition lock];
        for (size_t i=0;i<parts.size();i++) if (parts[i]) { built->lanes[i].push_back(parts[i]); built->bytes+=parts[i].length; }
        for (size_t i=0;i<_own;i++) if (_audio[i].converted || [self channelsOf:i]) for (auto &f : sounds[i]) {
            built->packets[i].push_back({built->sound[i].size(),f.size,f.tick,!f.key});
            built->sound[i].append((const char *)source+f.at,f.size);
            built->bytes+=f.size;
        }
        [_condition broadcast];
        [_condition unlock];
        if (drawing) _drew=CFAbsoluteTimeGetCurrent();
    };
    // A piece can be ten seconds long, and AVPlayer gives up on one that nothing comes from. So what takes time to store again
    // goes out half a second at a time.
    auto hand=[&](NSData *data,size_t until,bool rest) {
        while (drawing && !stuck && until-done>12) give(data,done+12,false);
        if (!stuck) give(data,until,rest);
    };
    const double step=_video.defaultDuration/_scale;
    uint64_t looked=0;
    // A block would work on copies of all this.
    auto look=[&](NSData *data) {
        if (stuck || data.length<looked+(128<<10)) return;
        looked=data.length;
        if (scan(data)==mkv::Parse::Broken) return;
        // The first few tell whether the ones before them are needed.
        size_t until=drawing ? (video.size()<8 ? 0 : video.size()) : mkv::complete(video,done,shown,step,8);
        // The other half of a picture comes right after it.
        while (_second.number && until>done && !others.count(video[until-1].tick)) until--;
        // All that come too early have to be there, to know which is the last of them.
        if (first>INT64_MIN && std::count_if(video.begin(),video.begin()+(long)until,[&](auto &f) { return f.tick>=first; })<(drawing ? 17 : 1)) return;
        if (until<=done) return;
        hand(data,until,false);
        publish(data,false);
    };
    void (^arrived)(NSData *)=^(NSData *data){ look(data); };
    NSData *had=nil;
    [_condition lock];
    if (piece.loose && _restAt==from) { had=_rest; _rest=nil; }
    [_condition unlock];
    NSData *data=_source ? [self clusters:index arrived:arrived while:wanted peeks:NO] :
        open || had ? [self readOpen:from had:had guess:size until:open ? &over : nullptr look:arrived while:wanted] : [_reader read:from count:size arrived:arrived while:wanted];
    if (!data && _source) return NO;
    if (!data) {
        [_reader forget:from+had.length];    // or the first piece would go on loading for nobody
        return NO;
    }
    for (int pass=0;;pass++) {
        const mkv::Parse result=scan(data);
        if (over || result==mkv::Parse::Stopped || result==mkv::Parse::Done) break;
        // What is damaged is left out, as other players do it. The picture stays until the film goes on.
        if (result==mkv::Parse::Broken && !mends) { mends=true; continue; }
        // The final piece can end in a file that was cut short.
        if ((last || open) && from+data.length>=_end) break;
        if (result==mkv::Parse::Broken || pass==4 || need<=data.length || need>kLargestPiece) return NO;
        NSData *more=[_reader read:from+data.length count:MIN(need-data.length,_end-from-data.length) while:wanted];
        if (!more) return NO;
        NSMutableData *longer=[data mutableCopy];
        [longer appendData:more];
        data=longer;
    }
    // Where nothing lists the keyframes, a piece can be without one. The one before goes on until the next.
    if (stuck || (video.empty() && !piece.loose && !mends && (!_source || _source->exact))) return NO;
    if (open && follows!=SIZE_MAX) {
        [_condition lock];
        _edges[index+1]=from-_segment+follows;
        _restAt=from+follows;
        _rest=data.length-follows<=kLargestRest ? [data subdataWithRange:NSMakeRange(follows,data.length-follows)] : nil;
        [_condition unlock];
    }
    // AVPlayer waits for ever where there are no pictures, as in the minutes of sound that some films end with. So the last one stays
    // until there is another, and a piece without any repeats one from before it.
    int64_t seen=INT64_MIN;
    for (auto &f : video) if (f.tick<behind) seen=MAX(seen,f.tick);
    const int64_t free=seen>INT64_MIN ? MAX(starts,seen+MAX(1,llround(step))) : starts;
    if (video.empty() || ends-free>ticks/2) lasts=MAX(ends,free+1);
    if (video.empty()) {
        const auto still=[self stillFor:index while:wanted];
        if (!still) return NO;
        NSMutableData *longer=[data mutableCopy];
        for (auto &f : *still) {
            video.push_back({longer.length,f.first.size(),f.second,video.empty()});
            [longer appendBytes:f.first.data() length:f.first.size()];
        }
        data=longer;
        first=free;
    } else if (_source ? !cut && !_source->exact : piece.loose || open) {
        std::vector<mkv::Frame> own;
        for (auto &f : video) if (f.tick<behind) own.push_back(f);
        const auto still=[self still:own of:(const uint8_t *)data.bytes];
        [_condition lock];
        if (still) _still=still;
        [_condition unlock];
    }
    // AVPlayer goes by where the first picture of a piece is. If the damage took the keyframe, that is later than the playlist says, and
    // then all of the film can come that much too late or too early, for as long as it is open. So the piece starts with the picture before it.
    if (mends && !_source && !piece.loose && index && !done && !video.empty() && first==INT64_MIN) {
        int64_t begins=INT64_MAX;
        for (auto &f : video) begins=MIN(begins,f.tick);
        const auto still=begins-starts>MAX(ticks/50,llround(step*1.5)) ? [self stillFor:index while:wanted] : nullptr;
        if (still) {
            NSMutableData *longer=[data mutableCopy];
            std::vector<mkv::Frame> whole;
            for (auto &f : *still) {
                whole.push_back({longer.length,f.first.size(),f.second,whole.empty()});
                [longer appendBytes:f.first.data() length:f.first.size()];
            }
            whole.insert(whole.end(),video.begin(),video.end());
            video.swap(whole);
            data=longer;
            first=starts;
        }
    }
    publish(data,true);
    if (drawing && !open && !cut) [self keepEnd:video of:data for:index];
    hand(data,video.size(),true);
    if (stuck) return NO;
    NSMutableArray *captions=[NSMutableArray array];
    [_condition lock];
    for (auto &t : text) { built->bytes+=t.size(); [captions addObject:Wrapped(std::move(t))]; }
    built->captions=captions;
    [_condition unlock];
    return YES;
}

// Called with the lock held, after a piece came in. Pictures go first: another sound or the small window's subtitles
// are asked for from here to where the film has been loaded, and shouldn't cost all of that again.
- (void)makeRoom {
    NSUInteger total=0, blind=0;
    // They stay for a few minutes of film at most, or there would be no room for pictures.
    for (NSNumber *key in _recent.reverseObjectEnumerator.allObjects) {
        SMPVPiece *piece=_cache[key];
        if (!piece->blind || (blind+=piece->bytes)<kCacheBytes/4) continue;
        [_cache removeObjectForKey:key];
        [_recent removeObject:key];
    }
    for (SMPVPiece *p in _cache.allValues) total+=p->bytes;
    for (size_t i=0;total>kCacheBytes && i+1<_recent.count;i++) {
        SMPVPiece *piece=_cache[_recent[i]];
        if (piece->blind || _waiting.count(_recent[i].unsignedLongValue)) continue;
        NSUInteger picture=0;
        for (NSData *part : piece->lanes[0]) picture+=part.length;
        piece->lanes[0].clear();
        piece->blind=YES;
        piece->bytes-=picture; total-=picture;
    }
    // The newest alone can be that large. Those without pictures have their own limit, so they stay.
    for (NSUInteger i=0;total>kCacheBytes && i+1<_recent.count;) {
        SMPVPiece *piece=_cache[_recent[i]];
        if (piece->blind) { i++; continue; }
        total-=piece->bytes;
        [_cache removeObjectForKey:_recent[i]];
        [_recent removeObjectAtIndex:i];
    }
}

// Called with the lock held. The picture and other sounds ask for the same piece. Download it once.
- (SMPVPiece *)claim:(size_t)index picture:(BOOL)picture {
    NSNumber *key=@(index);
    SMPVPiece *ready=_cache[key];
    if (ready && !(ready->blind && picture)) { [_recent removeObject:key]; [_recent addObject:key]; return ready; }
    if (SMPVPiece *coming=_making[key]) return coming;
    SMPVPiece *piece=[SMPVPiece new];
    piece->lanes.resize(1+_own);
    piece->packets.resize(_own); piece->sound.resize(_own);
    piece->converted.resize(_audio.size()); piece->joined.resize(_audio.size());
    _making[key]=piece;
    dispatch_async(_makers,^{
        BOOL worked=NO;
        @autoreleasepool {
            worked=[self fill:piece at:index while:^{
                [self->_condition lock];
                // AVPlayer drops a piece that takes longer to arrive than to play, then
                // asks again. Finish the download unless it has moved on, so that works.
                const BOOL asked=!self->_closed && (self->_waiting.count(index) || self->_latest==index);
                // Whoever comes back for it from here on needs a new one.
                if (!asked && self->_making[key]==piece) [self->_making removeObjectForKey:key];
                [self->_condition unlock];
                return asked;
            }];
        }
        [self->_condition lock];
        if (self->_making[key]==piece) [self->_making removeObjectForKey:key];
        piece->ended=YES; piece->failed=!worked;
        if (worked && !self->_closed) {
            self->_cache[key]=piece;
            [self->_recent removeObject:key];
            [self->_recent addObject:key];
            [self makeRoom];
        }
        [self->_condition broadcast];
        [self->_condition unlock];
    });
    return piece;
}

// Waits a moment with the lock held. NO when the connection is no longer interested.
- (BOOL)pause:(BOOL (^)(void))wanted {
    [_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.2]];
    [_condition unlock];
    const BOOL keep=wanted();
    [_condition lock];
    return keep && !_closed;
}

// Runs with the piece claimed, and the lock held.
- (BOOL)with:(size_t)index picture:(BOOL)picture do:(BOOL (^)(SMPVPiece *))work {
    [_condition lock];
    _waiting[index]++;
    _latest=index;
    const BOOL worked=!_closed && work([self claim:index picture:picture]);
    if (!--_waiting[index]) _waiting.erase(index);
    [_condition unlock];
    return worked;
}

- (BOOL)send:(size_t)lane of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give {
    return [self with:index picture:!lane do:^BOOL(SMPVPiece *piece) {
        for (size_t sent=0;;) {
            if (sent<piece->lanes[lane].size()) {
                NSData *part=piece->lanes[lane][sent++];
                [self->_condition unlock];
                const BOOL gone=give(part);
                [self->_condition lock];
                if (!gone) return NO;
            } else if (piece->ended) return !piece->failed;
            else if (![self pause:wanted]) return NO;
        }
    }];
}

#pragma mark - Dolby Vision's second layer

- (void)keepSecondLayer { if (!_layer) _layer=std::make_shared<dolby::Store>(NSTemporaryDirectory().fileSystemRepresentation); }
- (std::shared_ptr<dolby::Store>)secondLayer { return _layer && _layer->adds() ? _layer : nullptr; }
- (size_t)pieceAt:(double)seconds {
    size_t i=0;
    while (i+1<_pieces.size() && _pieces[i+1].start<=seconds) i++;
    return i;
}
@end
