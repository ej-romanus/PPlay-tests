// What kind of file it is, what is in it, and where its keyframes are.
#import "SMPVRemuxParts.h"
#import "SMPVDecoders.h"
#include "AV1Colours.h"

// What the video itself says about its colours. The file's own label is often missing and sometimes wrong,
// and Apple's player refuses HDR it wasn't told about.
static void readColour(mkv::Track &t) {
    const auto *c=(const uint8_t *)t.priv.data();
    const size_t n=t.priv.size();
    if (t.codec=="V_AV1" && !t.packed) {
        const av1::Colours said=av1::colours(c,n);
        if (said.transfer==2 || !said.transfer) return;
        t.transfer=said.transfer; t.range=said.full ? 2 : 1;
        if (said.primaries!=2) t.primaries=said.primaries;
        if (said.matrix!=2) t.matrix=said.matrix;
        return;
    }
    const bool hevc=t.codec=="V_MPEGH/ISO/HEVC";
    if (t.packed || t.dolbyProfile()==5 || (!hevc && t.codec!="V_MPEG4/ISO/AVC") || n<(hevc ? 23 : 7)) return;
    std::vector<const uint8_t *> sets;
    std::vector<size_t> sizes;
    size_t at=hevc ? 23 : 5;
    auto take=[&](int count,bool wanted) {
        while (count-- && at+2<=n) {
            const size_t size=c[at]<<8|c[at+1];
            if ((at+=2)+size>n) { at=n; return; }
            if (wanted && size) { sets.push_back(c+at); sizes.push_back(size); }
            at+=size;
        }
    };
    if (hevc) for (int i=0;i<c[22] && at+3<=n;i++) {
        const int kind=c[at]&63, count=c[at+1]<<8|c[at+2];
        at+=3;
        take(count,kind>=32 && kind<=34);
    } else for (int i=0;i<2 && at<n;i++) {
        const int count=c[at++]&(i ? 255 : 31);
        take(count,true);
    }
    CMFormatDescriptionRef said=NULL;
    if (sets.empty() || (hevc ? CMVideoFormatDescriptionCreateFromHEVCParameterSets(NULL,sets.size(),sets.data(),sizes.data(),(c[21]&3)+1,NULL,&said)
                              : CMVideoFormatDescriptionCreateFromH264ParameterSets(NULL,sets.size(),sets.data(),sizes.data(),(c[4]&3)+1,&said)) || !said) return;
    auto value=[&](CFStringRef key) { return (CFStringRef)CMFormatDescriptionGetExtension(said,key); };
    CFStringRef transfer=value(kCMFormatDescriptionExtension_TransferFunction), primaries=value(kCMFormatDescriptionExtension_ColorPrimaries),
        matrix=value(kCMFormatDescriptionExtension_YCbCrMatrix);
    const int code=transfer ? CVTransferFunctionGetIntegerCodePointForString(transfer) : 2;
    // HLG made for older screens calls itself ordinary video. Then the label is right.
    if (code!=2 && (t.transfer!=18 || code==16)) {
        t.transfer=(unsigned)code;
        if (primaries) t.primaries=(unsigned)CVColorPrimariesGetIntegerCodePointForString(primaries);
        if (matrix) t.matrix=(unsigned)CVYCbCrMatrixGetIntegerCodePointForString(matrix);
        CFTypeRef full=CMFormatDescriptionGetExtension(said,kCMFormatDescriptionExtension_FullRangeVideo);
        t.range=full && CFEqual(full,kCFBooleanTrue) ? 2 : 1;
    }
    CFRelease(said);
}

@implementation SMPVRemux (Reading)

// Reads one element at an absolute offset. Returns its payload, or the start of it when it is too large and cut is on.
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset { return [self element:wanted at:offset cut:NO]; }
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset cut:(BOOL)cut {
    for (auto &part : _recalled.parts) if (part.id==wanted && part.at==offset) return [NSData dataWithBytes:part.data.data() length:part.data.size()];
    NSData *found=[self fetch:wanted at:offset cut:cut];
    if (found && !cut && !_remembered) _learned.parts.push_back({wanted,offset,std::string((const char *)found.bytes,found.length)});
    return found;
}
- (NSData *)fetch:(uint32_t)wanted at:(uint64_t)offset cut:(BOOL)cut {
    // It can be the last thing in the file, and more than there is would count as a failure. An index usually is close to that, and
    // then one request brings all of it. A server can take half a second to answer each.
    const uint64_t left=_end>offset ? _end-offset : 65536;
    __block NSData *whole=nil;
    void (^look)(NSData *)=^(NSData *data) {
        mkv::Cursor c((const uint8_t *)data.bytes,data.length);
        mkv::Cursor::Element e;
        if (!whole && c.header(e) && e.id==wanted && !e.unknown && e.size<=data.length-e.data) whole=[data subdataWithRange:NSMakeRange(e.data,(NSUInteger)e.size)];
    };
    NSData *head=[_reader read:offset count:left<=(8<<20) ? left : 65536 arrived:look while:^BOOL{ return !whole; }];
    if (whole) return whole;
    if (!head) return nil;
    mkv::Cursor c((const uint8_t *)head.bytes,head.length);
    mkv::Cursor::Element e;
    if (!c.header(e) || e.id!=wanted || e.unknown || (e.size>(64u<<20) && !cut)) return nil;
    e.size=MIN(e.size,(uint64_t)64<<20);
    if (e.size<=head.length-e.data) return [head subdataWithRange:NSMakeRange(e.data,(NSUInteger)e.size)];
    NSData *rest=[_reader read:offset+head.length count:e.size-(head.length-e.data) while:nil];
    if (!rest) return nil;
    NSMutableData *all=[NSMutableData dataWithData:[head subdataWithRange:NSMakeRange(e.data,head.length-e.data)]];
    [all appendData:rest];
    return all.length>=e.size ? all : nil;
}

// Leaves dolbyProfile set for an MP4. AVPlayer opens those itself.
- (void)inspectMP4:(NSData *)head {
    mp4::Header h=mp4::locate((const uint8_t *)head.bytes,head.length);
    // Many files keep their header at the end, after the video.
    for (int hop=0;hop<4 && h.file && !h.found && h.at<_reader.length;hop++) {
        NSData *next=[_reader read:h.at count:262144 while:nil];
        if (next.length<8) return;
        const auto *p=(const uint8_t *)next.bytes;
        if (!memcmp(p+4,"moov",4)) { _moov=h.at; [self learnMP4:p size:next.length]; return; }
        uint64_t size=mp4::u32(p);
        if (size==1 && next.length>=16) size=(uint64_t)mp4::u32(p+8)<<32 | mp4::u32(p+12);
        if (size<8 || size>_reader.length) return;
        h.at+=size;
    }
    if (!h.found) return;
    _moov=h.at;
    [self learnMP4:(const uint8_t *)head.bytes+h.at size:head.length-(size_t)h.at];
}

// The film of a track whose label can be missing. Apple's player then goes by what the pictures say, so an HDR one is shown as HDR.
static playback::Film labelled(const uint8_t *p,size_t n) {
    mp4::Told told;
    playback::Film film=mp4::film(p,n,&told);
    using Codec=playback::Film::Codec;
    if (told.labelled || !told.setup || film.dolby==5 || !film.known()) return film;
    mkv::Track t;
    t.codec=film.codec==Codec::HEVC ? "V_MPEGH/ISO/HEVC" : film.codec==Codec::H264 ? "V_MPEG4/ISO/AVC" : "V_AV1";
    t.priv=mkv::bytes(told.setup,told.size);
    readColour(t);
    film.light=mp4::light(t.transfer);
    return film;
}

// p is the start of its header.
- (void)learnMP4:(const uint8_t *)p size:(size_t)n {
    _film=labelled(p,n);
    self.dolbyProfile=mp4::dolbyProfile(p,n);
    if (_film.known() || mp4::u32(p)<=n) return;
    // Hours of sound stored first take up more than was read.
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    [self tracksOfMP4:^BOOL(const uint8_t *track,size_t size) {
        const playback::Film film=labelled(track,size);
        if (!film.known()) return YES;
        self->_film=film;
        self.dolbyProfile=film.dolby;
        return NO;
    } while:^BOOL{ return !self->_closed && CFAbsoluteTimeGetCurrent()-began<3; }];
}

// Hands over the start of every track in the header, which says what it is, until look answers NO.
- (void)tracksOfMP4:(BOOL (^)(const uint8_t *p,size_t n))look while:(BOOL (^)(void))wanted {
    NSData *box=_moov ? [_reader read:_moov count:16 while:wanted] : nil;
    if (box.length<16) return;
    const uint64_t end=_moov+mp4::u32((const uint8_t *)box.bytes);
    uint64_t at=_moov+8;
    for (int hop=0;hop<12 && at+16<=end && wanted();hop++) {
        box=[_reader read:at count:MIN((uint64_t)32768,end-at) while:wanted];
        const auto *p=(const uint8_t *)box.bytes;
        size_t from=0;
        // Small boxes come several at a time.
        while (box.length-from>=16) {
            const uint64_t size=mp4::u32(p+from);
            if (size<8) return;
            const bool cut=size>box.length-from;
            if (cut && from) break;
            if (!memcmp(p+from+4,"trak",4) && !look(p+from,(size_t)MIN(size,(uint64_t)(box.length-from)))) return;
            from+=(size_t)size;
            if (cut) break;
        }
        if (!from) return;
        at+=from;
    }
}

- (void)lookForForeignTracks:(void (^)(BOOL))completion {
    dispatch_async(_work,^{
        __block BOOL found=NO;
        const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
        if (!self.matroska) @autoreleasepool {
            [self tracksOfMP4:^BOOL(const uint8_t *p,size_t n) { return !(found=mp4::foreign(p,n)); }
                        while:^BOOL{ return !self->_closed && CFAbsoluteTimeGetCurrent()-began<5; }];
        }
        dispatch_async(dispatch_get_main_queue(),^{ completion(found); });
    });
}

// Whether there is Atmos or DTS:X, by the first packets of each sound. Without an answer in time there is none.
- (void)listenForHeight {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    BOOL (^wanted)(void)=^BOOL{ return !self->_closed && CFAbsoluteTimeGetCurrent()-began<3; };
    if (!self.matroska) {
        [self tracksOfMP4:^BOOL(const uint8_t *p,size_t n) { return !(self->_film.raised|=mp4::raised(p,n)); } while:wanted];
        return;
    }
    std::vector<bool> open(_sounds.size());
    std::vector<int> heard(_sounds.size());
    size_t left=0;
    for (size_t i=0;i<_sounds.size();i++) { open[i]=!_sounds[i].packed && (_sounds[i].codec=="A_EAC3" || sound::Height::possible(_sounds[i])); left+=open[i]; }
    if (!left) return;
    // Fonts and the index can come before the film itself.
    uint64_t at=_media;
    for (int hop=0;!_source;hop++) {
        NSData *head=hop<8 ? [_reader read:at count:32 while:wanted] : nil;
        mkv::Cursor c((const uint8_t *)head.bytes,head.length);
        mkv::Cursor::Element e;
        if (!head || !c.header(e)) return;
        if (e.id==0x1F43B675) break;
        if (e.unknown || e.size>_end-at) return;
        at+=e.data+e.size;
    }
    auto look=[&](NSData *data) {
        const auto *p=(const uint8_t *)data.bytes;
        uint64_t need=0;
        mkv::walk(p,data.length,need,[&](const mkv::Block &b) {
            for (size_t i=0;i<self->_sounds.size();i++) if (open[i] && self->_sounds[i].number==b.track && b.complete) for (auto &f : b.frames) {
                mkv::Track t=self->_sounds[i];
                const mkv::Bytes packet=t.strip+mkv::bytes(p+f.first,f.second);
                const auto *d=(const uint8_t *)packet.data();
                bool found=false;
                if (t.codec=="A_TRUEHD") {
                    // Only a packet that a decoder can start with says it.
                    if (packet.size()<22 || memcmp(d+4,"\xF8\x72\x6F\xBA",4)) continue;
                    found=!(d[8]>>4) && d[20]>>4==4 && d[21]&0x80;
                } else if (sound::Height::isDTS(t)) {
                    found=dts::raised(d,packet.size()) && sound::Height::accepted();
                    if (!found && ++heard[i]<4) continue;
                } else found=mkv::prepareAudio(t,d,packet.size()) && t.channelLabel.find("JOC")!=std::string::npos;
                open[i]=false; left--;
                if (found && !t.commentary) self->_film.raised=true;
                break;
            }
            return left>0;
        });
        return left==0;
    };
    __block BOOL done=NO;
    void (^arrived)(NSData *)=^(NSData *data) { done=done || look(data); };
    BOOL (^more)(void)=^BOOL{ return !done && wanted(); };
    if (_source && [self findPieces]) return;
    NSData *whole=_source ? [self clusters:0 arrived:arrived while:more peeks:YES] : [_reader read:at count:MIN((uint64_t)3<<20,_end-at) arrived:arrived while:more];
    if (!done && whole) look(whole);
}

// Fetches parts of the file for FilmSource.
- (std::unique_ptr<film::Bytes>)bytes {
    SMPVRangeReader *reader=_reader;
    return std::make_unique<film::Bytes>(reader.length,[reader](uint64_t at,uint64_t count,const std::function<void(const uint8_t *,size_t)> &give,const film::Wanted &wanted) {
        @autoreleasepool {
            __block size_t given=0;
            const auto *pass=&give; const auto *go=&wanted;
            void (^more)(NSData *)=^(NSData *data) {
                if (data.length<=given) return;
                (*pass)((const uint8_t *)data.bytes+given,data.length-given);
                given=data.length;
            };
            NSData *whole=[reader read:at count:count arrived:more while:^BOOL{ return (*go)(); }];
            if (whole) more(whole);
            return whole!=nil;
        }
    });
}

- (void)forget {
    _video=_marks=mkv::Track();
    _second=mkv::Track();
    _aheadText.clear();
    _sounds.clear(); _lines.clear(); _captions.clear(); _captionOptions.clear(); _pieces.clear();
    _strip.clear();
    self.convertsDolby=NO;
    _film=playback::Film();
}

// Everything but an MKV, MP4s that AVPlayer can't play as they are, and MKVs that our own reading can't cope with.
- (NSString *)readSource {
    [self forget];
    if (!_reader.length) return @"This server doesn’t say how long the film is";
    // FFmpeg reads several megabytes to find all the tracks.
    if (self.warms) [_reader keep:0 count:12<<20];
    std::string problem;
    _source=film::Source::open([self bytes],[self]{ return !self->_closed; },problem);
    if (!_source) return _reader.failure ?: @(problem.c_str());
    if (self.near>=10) [_reader forget:0];   // it goes on somewhere else
    self.matroska=YES;
    _end=_reader.length;
    return [self learnSource];
}

// What isn't one file: DASH, RTMP and RTSP, and streams without an end.
- (BOOL)comesInParts {
    NSString *scheme=_url.scheme.lowercaseString;
    return ![@[@"http",@"https",@"file"] containsObject:scheme] || [_url.pathExtension.lowercaseString isEqual:@"mpd"];
}
- (NSString *)readParts:(BOOL)list {
    film::Address address;
    address.url=_url.absoluteString.UTF8String;
    address.trusts=self.trusts;
    if (NSString *file=[NSBundle.mainBundle pathForResource:@"cacert" ofType:@"pem" inDirectory:@"mpv"]) address.authorities=file.fileSystemRepresentation;
    SMPVRangeReader *reader=_reader;
    if ([@[@"http",@"https",@"file"] containsObject:_url.scheme.lowercaseString]) {
        PPParts *parts=[[PPParts alloc] initWithURL:_url headers:_headers];
        [_condition lock];
        _parts=parts;
        if (_closed) [parts close];
        [_condition unlock];
        parts.trusts=self.trusts;
        parts.onData=^{ reader.heard=CFAbsoluteTimeGetCurrent(); };
        address.list=list;
        address.open=[parts,list](const std::string &url,int64_t from,int64_t to)->std::unique_ptr<film::Input> {
            NSURL *there=[NSURL URLWithString:@(url.c_str()) ?: @""];
            // The list says where the parts are. It isn't to be believed when it points into this device.
            if (![@[@"http",@"https"] containsObject:there.scheme.lowercaseString ?: @""]) return nullptr;
            return [parts open:there from:from to:to endless:!list];
        };
    }
    std::string problem;
    [self forget];
    _reader.failure=nil;
    _source=film::Source::open(address,[self]{ return !self->_closed; },problem);
    if (!_source) return @(problem.c_str());
    reader.heard=CFAbsoluteTimeGetCurrent();
    _end=0;
    return [self learnSource];
}

- (NSString *)learnSource {
    self.matroska=YES;
    self.live=_source->live;
    _segment=_media=0;
    _scale=film::Source::kScale; _duration=_source->duration;
    for (auto &t : _source->tracks) [self learnTrack:t];
    [self learnAhead];
    return [self settleTracks];
}

- (void)learnAhead {
    if (_source->whole.empty()) return;
    SMPVLines *all=[SMPVLines new];
    all->packets.resize(_lines.size());
    all->durations.resize(_lines.size());
    for (auto &one : _source->whole) {
        size_t i=0;
        while (i<_lines.size() && _lines[i].number!=_source->tracks[one.track].number) i++;
        if (i==_lines.size()) continue;
        std::vector<lines::Line> read;
        lines::Reader(_lines[i].codec).read((const uint8_t *)one.data.data(),one.data.size(),llround(one.start*_scale/1e6),llround(one.length*_scale/1e6),read);
        for (auto &line : read) {
            all->packets[i].push_back({all->data.size(),line.text.size(),llround(line.start*1e6/_scale)});
            all->durations[i].push_back(line.length);
            all->data+=line.text;
            const double from=line.start/1e3, to=(line.start+line.length)/1e3;
            mkv::Cues text, quiet;
            [self add:_lines[i] line:line.text from:from lasting:to-from to:text quiet:quiet];
            const Offered::Line said{from,to,text.text,quiet.text};
            if (_captionOptions[i]>=0 && !said.text.empty()) _aheadText[(size_t)_captionOptions[i]].push_back(said);
        }
    }
    [_condition lock];
    _ahead=all;
    [_condition unlock];
}

// DASH's list, whatever its address ends with.
- (BOOL)isList:(NSData *)head {
    const std::string start((const char *)head.bytes,MIN((size_t)head.length,(size_t)2048));
    const size_t first=start.find_first_not_of("\xEF\xBB\xBF \t\r\n");
    return first!=std::string::npos && start[first]=='<' && start.find("<MPD")!=std::string::npos;
}

static NSURL *Places(void) { return [[NSFileManager.defaultManager URLsForDirectory:NSCachesDirectory inDomains:NSUserDomainMask].firstObject URLByAppendingPathComponent:@"Places"]; }
// Where this film's pieces are kept for the next time.
- (NSURL *)placesFile {
    const std::string name=places::name(_url.absoluteString.UTF8String);
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(name.data(),(CC_LONG)name.size(),hash);
    NSMutableString *file=[NSMutableString string];
    for (int i=0;i<16;i++) [file appendFormat:@"%02x",hash[i]];
    return [[Places() URLByAppendingPathComponent:file] URLByAppendingPathExtension:@"places"];
}
- (NSURL *)startFile { return [[[self placesFile] URLByDeletingPathExtension] URLByAppendingPathExtension:@"start"]; }

// Fetches what plays first. The piece after that is only asked for on its own if it isn't part of this, see makeAhead:.
- (void)warm:(uint64_t)from count:(uint64_t)count {
    // The place can be in what is on its way already, and then that goes on.
    if (from<_warmFrom || from>=_warmTo) { _warmFrom=from; _warmTo=from+count; }
    [_reader keep:from count:count];
}

// The start of the file as it was the last time, if it still is the same. That shows once the first of what will play has been
// fetched, which has to be waited for in any case. The start and the index don't have to be then.
- (NSData *)recallStart {
    if (!self.warms || _url.isFileURL) return nil;
    NSData *kept=[NSData dataWithContentsOfURL:[self startFile]];
    places::Start start;
    if (!kept || !places::read(std::string((const char *)kept.bytes,kept.length),start)) return nil;
    uint64_t from=0, size=start.length;
    if (self.near>=1) {
        NSData *spots=[NSData dataWithContentsOfURL:[self placesFile]];
        if (!places::find(std::string((const char *)spots.bytes,spots.length),self.near,from,size)) return nil;
    }
    [self warm:from count:MIN(MIN(size,start.length-MIN(from,start.length)),kWarmBytes)];
    NSData *first=[_reader read:from count:1 while:nil];
    if (!first || _reader.length!=start.length || _reader.playlist) {
        if (first) [NSFileManager.defaultManager removeItemAtURL:[self startFile] error:nil];
        [_reader forget:from];
        _warmFrom=_warmTo=0;
        return nil;
    }
    _recalled=std::move(start);
    return [NSData dataWithBytes:_recalled.head.data() length:_recalled.head.size()];
}
- (void)keepStart {
    _remembered=YES;
    if (_source || _url.isFileURL || !_reader.length) return;
    const bool again=_recalled.length!=0;
    places::Start &start=again ? _recalled : _learned;
    start.length=_reader.length;
    const std::string all=places::write(start);
    _learned={};
    if (all.empty()) return;
    // The date says when it was last of use.
    NSData *data=[NSData dataWithBytes:all.data() length:all.size()];
    NSURL *file=[self startFile];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        [NSFileManager.defaultManager createDirectoryAtURL:Places() withIntermediateDirectories:YES attributes:nil error:nil];
        [data writeToURL:file options:NSDataWritingAtomic error:nil];
    });
}
- (void)keepPlaces {
    if (_source || _url.isFileURL) return;
    std::vector<places::Spot> spots;
    for (size_t i=0;i<_pieces.size();i++) {
        uint64_t from=0, size=0;
        // Those without a place of their own in the index would have to be looked for.
        if (!_pieces[i].loose && [self find:i from:from size:size while:nil]) spots.push_back({_pieces[i].start,from,from+size});
    }
    const std::string all=places::write(spots);
    NSData *data=[NSData dataWithBytes:all.data() length:all.size()];
    NSURL *file=[self placesFile];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        NSFileManager *files=NSFileManager.defaultManager;
        [files createDirectoryAtURL:Places() withIntermediateDirectories:YES attributes:nil error:nil];
        [data writeToURL:file options:NSDataWritingAtomic error:nil];
        // For the last hundred films, usually well below a hundred kilobytes each
        NSArray<NSURL *> *all=[files contentsOfDirectoryAtURL:Places() includingPropertiesForKeys:@[NSURLContentModificationDateKey] options:0 error:nil];
        if (all.count<=200) return;
        NSDate *(^when)(NSURL *)=^NSDate *(NSURL *one) {
            NSDate *date=nil;
            [one getResourceValue:&date forKey:NSURLContentModificationDateKey error:nil];
            return date ?: NSDate.distantPast;
        };
        all=[all sortedArrayUsingComparator:^NSComparisonResult(NSURL *a,NSURL *b) { return [when(a) compare:when(b)]; }];
        for (NSURL *old in [all subarrayWithRange:NSMakeRange(0,all.count-160)]) [files removeItemAtURL:old error:nil];
    });
}

- (NSString *)readTracks {
    if ([self comesInParts]) return [self readParts:YES];
    NSData *head=[self recallStart];
    if (!head && _reader.failure) return _reader.failure;
    // What plays from the start comes right after that, so it goes on arriving while the index is fetched.
    if (head) {}
    else if (self.warms && self.near<1) [self warm:0 count:kWarmBytes];
    else if (self.warms) {
        uint64_t from=0, size=0;
        if (NSData *kept=[NSData dataWithContentsOfURL:[self placesFile]]; places::find(std::string((const char *)kept.bytes,kept.length),self.near,from,size))
            [_reader expect:from count:MIN(size,kWarmBytes)];
        // An MP4 is read from its start by readSource, whatever plays first. Without this the first part of that would be asked for twice.
        else if (self.repacks) [_reader keep:0 count:12<<20];
    }
    // A torrent's end comes from somebody else than its start, and would only hold that up.
    _reader.wantsEnd=!head && self.warms && ![_url.host isEqual:@"127.0.0.1"];
    if (!head) head=[_reader read:0 count:262144 while:nil];
    if (_reader.list) return [self readParts:YES];
    if (!head && !_reader.playlist && _reader.endless) return [self readParts:NO];
    if (_reader.playlist || (head.length>7 && !memcmp(head.bytes,"#EXTM3U",7))) { _film.playlist=true; return @"This is a playlist"; }
    if (!head) return _reader.failure ?: @"The stream could not be opened";
    if (head.length<=262144 && [self isList:head]) return [self readParts:YES];
    mkv::Cursor c((const uint8_t *)head.bytes,head.length);
    mkv::Cursor::Element e;
    if (!c.header(e) || e.id!=0x1A45DFA3 || e.size>head.length-c.at) {
        if (!self.repacks && !self.trusts) {
            [self inspectMP4:head];
            if (_film.known() && [self decodes]) {
                [_reader forget:0];
                [_reader forgetEnd];
                [_reader expect:0 count:0];
                [_reader leave:UINT64_MAX];
                return @"AVPlayer opens this itself";
            }
        }
        return [self readSource];
    }
    c.at+=(size_t)e.size;
    if (!c.header(e) || e.id!=0x18538067) return @"Apple can’t open this file type";
    self.matroska=YES;
    _segment=e.data;
    // Some servers don't say how long the file is. Then the film's own word has to do.
    const uint64_t whole=_reader.length ?: UINT64_MAX;
    _end=e.unknown ? _reader.length : MIN(whole,e.data+e.size);

    std::map<uint32_t,uint64_t> index;
    __block NSData *info=nil,*tracks=nil,*cues=nil,*chapters=nil;
    auto seekHead=[&](const uint8_t *p,size_t n) {
        mkv::Cursor(p,n).children([&](uint32_t id,const uint8_t *q,size_t m) {
            if (id!=0x4DBB) return;
            uint32_t target=0; uint64_t position=0;
            mkv::Cursor(q,m).children([&](uint32_t id,const uint8_t *r,size_t k) {
                if (id==0x53AB) target=(uint32_t)mkv::number(r,k);
                if (id==0x53AC) position=mkv::number(r,k);
            });
            if (!index.count(target)) index[target]=self->_segment+position;
        });
    };
    _media=_segment;
    while (c.at<c.n) {
        _media=c.at;
        if (!c.header(e)) break;
        if (e.id==0x1941A469) _attached=_media;
        if (e.id==0x1F43B675 || e.unknown || e.size>c.n-c.at) break;
        NSData *body=[head subdataWithRange:NSMakeRange(c.at,(NSUInteger)e.size)];
        if (e.id==0x114D9B74) seekHead((const uint8_t *)body.bytes,body.length);
        if (e.id==0x1549A966) info=body;
        if (e.id==0x1654AE6B) tracks=body;
        if (e.id==0x1C53BB6B) cues=body;
        if (e.id==0x1043A770) chapters=body;
        c.at+=(size_t)e.size;
    }
    if (!_recalled.length) _learned.head.assign((const char *)head.bytes,(size_t)MIN(_media+64,(uint64_t)head.length));
    // Some files chain to a second table at the end.
    if (index.count(0x114D9B74) && !index.count(0x1C53BB6B)) {
        NSData *more=[self element:0x114D9B74 at:index[0x114D9B74]];
        seekHead((const uint8_t *)more.bytes,more.length);
    }
    if (!_attached && index.count(0x1941A469)) _attached=index[0x1941A469];
    if (!info && index.count(0x1549A966)) info=[self element:0x1549A966 at:index[0x1549A966]];
    if (!tracks && index.count(0x1654AE6B)) tracks=[self element:0x1654AE6B at:index[0x1654AE6B]];
    if (!info || !tracks) return _reader.failure ?: @"This MKV’s track list could not be read";

    double length=0;
    mkv::Cursor((const uint8_t *)info.bytes,info.length).children([&](uint32_t id,const uint8_t *p,size_t n) {
        if (id==0x2AD7B1 && mkv::number(p,n)) self->_scale=(double)mkv::number(p,n);
        if (id==0x4489) length=mkv::real(p,n);
    });
    _duration=length*_scale/1e9;
    // It was never finished, so there is no index either.
    if (!isfinite(_duration) || _duration<=0 || _duration>1e6) return [self readSource];

    mkv::Cursor((const uint8_t *)tracks.bytes,tracks.length).children([&](uint32_t id,const uint8_t *p,size_t n) { if (id==0xAE) [self learnTrack:mkv::parseTrack(p,n)]; });
    _cues=cues;
    _cuesAt=index.count(0x1C53BB6B) ? index[0x1C53BB6B] : 0;
    _chapters=chapters;
    _chaptersAt=index.count(0x1043A770) ? index[0x1043A770] : 0;
    // FFmpeg knows more ways to compress what is in there.
    if (_video.packed || (!_sounds.empty() && std::all_of(_sounds.begin(),_sounds.end(),[](auto &t) { return t.packed; }))) return [self readSource];
    return [self settleTracks];
}

- (void)learnTrack:(const mkv::Track &)track {
    mkv::Track t=track;
    if (t.codec=="S_ASS" || t.codec=="S_SSA") t.codec="S_TEXT/"+t.codec.substr(2);      // as old programs wrote them
    if (t.codec=="S_TEXT/WEBVTT") { t.codec="D_WEBVTT/SUBTITLES"; t.bare=true; }
    mkv::learnStyles(t);
    if (t.type==1 && _video.number && !_second.number && dolby::belongs(t,_video)) _second=t;
    // The film's poster can be its first picture.
    auto still=[](const mkv::Track &one) { return one.codec=="V_MJPEG" || one.codec=="V_PNG"; };
    if (t.type==1 && (!_video.number || (still(_video) && !still(t)))) _video=t;
    if (t.type==2) _sounds.push_back(t);
    if (t.type==17) {
        _lines.push_back(t);
        // Pictures are read as text, when somebody asks for them.
        BOOL text=mkv::textSubtitle(t) || ((!t.packed || t.deflated) && [PictureWords reads:@(t.codec.c_str()) in:@(t.language.c_str())]);
        _captionOptions.push_back(text ? (int)_captions.size() : -1);
        if (text) _captions.push_back(t);
    }
}

// Whether this device has a decoder for the pictures.
- (BOOL)decodes {
    using Codec=playback::Film::Codec;
    return playback::appleDecodes(_film,{.av1=_film.codec==Codec::AV1 && SMPVHasAV1(_video), .deepH264=_film.codec==Codec::H264 && _film.bits==10 && SMPVHasDeepH264()});
}

// The part of the last film that says how its tracks sound, if this is that film. With a sample it becomes this one's.
- (NSData *)heardBefore:(NSData *)sample {
    static NSString *film=nil;
    static NSData *heard=nil;
    if (_url.isFileURL || !_reader.length) return nil;
    NSString *name=[NSString stringWithFormat:@"%@ %llu %zu",[self startFile].lastPathComponent,_reader.length,_sounds.size()];
    @synchronized(SMPVRemux.class) {
        if (sample) { film=name; heard=sample; }
        return [film isEqualToString:name] ? heard : nil;
    }
}

// Once all tracks are there.
- (NSString *)settleTracks {
    const bool found=_video.number!=0;
    auto named=[](const std::vector<mkv::Track> &tracks) {
        NSMutableArray<PPRemuxTrack *> *all=[NSMutableArray array];
        for (auto &t : tracks) [all addObject:[[PPRemuxTrack alloc] initWithName:@(t.name.c_str()) ?: @"" language:@((t.tag.empty() ? t.language : t.tag).c_str()) ?: @"" codec:@(t.codec.c_str()) ?: @""
            usual:t.usual forced:t.forced commentary:t.commentary deaf:t.deaf described:t.described original:t.original channels:t.type==2 ? t.channels : 0]];
        return all;
    };
    self.audioTracks=named(_sounds);
    self.subtitleTracks=named(_lines);
    readColour(_video);
    _marks=_video;
    if (found) {
        using Codec=playback::Film::Codec;
        _film.codec=_video.codec=="V_MPEGH/ISO/HEVC" ? Codec::HEVC : _video.codec=="V_MPEG4/ISO/AVC" ? Codec::H264 : _video.codec=="V_AV1" ? Codec::AV1 : Codec::Other;
        _film.width=(int)_video.width; _film.height=(int)_video.height; _film.interlaced=_video.interlaced; _film.matroska=true;
        mp4::readSetup(_film,(const uint8_t *)_video.priv.data(),_video.priv.size());
        _film.light=mp4::light(_video.transfer);
        // Nothing with 24 pictures a second is stored in halves that differ, and FFmpeg looked for itself.
        if (_source || _video.whole || _video.defaultDuration>40500000) _film.halves=false;
    }
    // Apple's player shows both halves at once. Stored again, those that differ are repaired and the rest stays as it is.
    if (found && (self.redraws || _film.halves || ![self decodes])) _film.redrawn=_drawsAgain=film::Redraw::possible(_marks);
    if (_drawsAgain) return nil;
    if (found && dolby::describeAs8(_video)) {
        self.convertsDolby=YES;
        _nalLength=((uint8_t)_video.priv[21]&3)+1;
        _strip.swap(_video.strip);              // converted frames are already whole
    }
    if (!found || !mkv::prepareVideo(_video)) return @"Apple can’t play this MKV’s video format";
    self.dolbyProfile=_film.dolby=_video.dolbyProfile();
    return nil;
}

- (NSString *)findPieces {
    NSString *problem=[self findKeyframes];
    if (!problem || _source || _closed || _reader.failure) return problem;
    // Cut evenly it can still be played, if everything in it is what it was before.
    const size_t sounds=_sounds.size(), lines=_lines.size();
    const playback::Film film=_film;
    const BOOL worked=![self readSource] && _sounds.size()==sounds && _lines.size()==lines && _film.codec==film.codec && ![self findKeyframes];
    if (!worked) return problem;
    _film.raised=film.raised;
    return nil;
}

- (NSString *)findKeyframes {
    if (_source) {
        if (!_pieces.empty()) return nil;
        const std::string problem=_source->index(self.near,[self]{ return !self->_closed; });
        if (!problem.empty()) return _reader.failure ?: @(problem.c_str());
        for (auto &p : _source->pieces) _pieces.push_back({p.start,p.length,mkv::Cue{},false});
        for (auto &t : _source->tracks) for (auto &s : _sounds) if (s.number==t.number) s.priv=t.priv;
        return nil;
    }
    if (!_cues && _cuesAt) _cues=[self element:0x1C53BB6B at:_cuesAt];
    NSData *cues=_cues;
    _cues=nil;
    if (!cues && _reader.failure) return _reader.failure;
    // A playlist entry starts at a keyframe. Very short gaps are joined.
    std::vector<mkv::Cue> points=mkv::parseCues((const uint8_t *)cues.bytes,cues.length,_video.number);
    _keys.clear();
    if (points.empty() || points[0].time*_scale/1e9>1) {
        // The film has to start somewhere.
        mkv::Cue cue{};
        if (![self firstKeyframe:cue]) return _reader.failure ?: @"This MKV has no usable seek index";
        points.insert(points.begin(),cue);
    }
    // Some indexes list every picture, and then nobody knows which of them can start a piece. That is looked up when a piece is wanted.
    const bool vague=points.size()>50 && points.size()>5*(points.back().time-points.front().time)*_scale/1e9;
    for (auto &cue : points) {
        double at=cue.time*_scale/1e9;
        if (at>=_duration || _segment+cue.cluster>=_end) continue;
        _keys.push_back((int64_t)cue.time);
        if (_pieces.empty() ? at>1 : at-_pieces.back().start<2.5) continue;
        if (!_pieces.empty() && cue.cluster<_pieces.back().cue.cluster) continue;
        _pieces.push_back({at,0,cue,vague && !_pieces.empty()});
    }
    if (_pieces.empty()) return @"This MKV has no usable seek index";
    // The film starts with its sound then, and its first picture is there from the start on.
    if (_pieces[0].start>.1) _pieces[0].start=0;
    [self cutGaps];
    return nil;
}

- (NSString *)readIndex {
    NSString *problem=[self findPieces];
    if (problem) return problem;
    [self keepPlaces];
    [self keepStart];
    size_t sampled=0;
    if (self.warms) {
        while (!self.live && sampled+1<_pieces.size() && _pieces[sampled+1].start<=self.near) sampled++;
    }

    // Dolby audio is described by its first frame. Read on only until each sound has been heard from, and
    // where the film will start if that is known, since that has to be fetched anyway.
    uint64_t first=0, size=0;
    if (!_source) {
        if (![self find:sampled from:first size:size while:^BOOL{ return !self->_closed; }]) return _reader.failure ?: @"The stream could not be read";
    }
    __block NSData *enough=nil;
    bool tall=false;
    for (auto &t : _sounds) tall|=sound::Height::possible(t);
    auto heard=[&](NSData *data) {
        std::vector<int> packets(_sounds.size());
        int pictures=0;
        uint64_t need=0;
        mkv::walk((const uint8_t *)data.bytes,data.length,need,[&](const mkv::Block &b) {
            if (!b.complete) return true;
            pictures+=b.track==self->_video.number;
            for (size_t i=0;i<self->_sounds.size();i++) if (self->_sounds[i].number==b.track) packets[i]+=tall ? (int)b.frames.size() : 1;
            return true;
        });
        // Where the sounds overhead are is said a little after the start, and a decoder can start about ten times a second.
        for (size_t i=0;i<packets.size();i++) if (packets[i]<(sound::Height::possible(self->_sounds[i]) ? sound::Height::of(self->_sounds[i])->start : 4)) return false;
        // The other half of the first picture comes before the second one.
        return pictures>=(self->_video.defaultDuration ? 1 : 48)+(self->_second.number ? 1 : 0);
    };
    const uint64_t most=(uint64_t)(tall ? 6 : 3)<<20;
    // The bytes are only there during the call, and `copy` would keep the same ones.
    void (^listen)(NSData *)=^(NSData *data) { if (!enough && (heard(data) || (self->_source && data.length>=most))) enough=[NSData dataWithBytes:data.bytes length:data.length]; };
    BOOL (^more)(void)=^BOOL{ return !enough; };
    NSData *had=nil;                         // some of it came while it was looked for
    if (!_source) {
        [_condition lock];
        if (_restAt==first) had=_rest;
        [_condition unlock];
        if (self.warms && size>had.length) [self warm:first+had.length count:MIN(size-had.length,kWarmBytes)];
        // A film that is opened again after its server hung was listened to a moment ago, and megabytes can take long then.
        enough=[self heardBefore:nil];
        if (had && !enough) listen(had);
    }
    NSData *sample=enough ? enough : _source ? [self clusters:sampled arrived:listen while:more peeks:YES] : [_reader read:first count:MIN(most,_end-first) arrived:listen while:more];
    if (!sample) sample=enough;
    if (!sample) return _reader.failure ?: @"The stream could not be read";
    if (!_source) [self heardBefore:sample];
    auto &sounds=_sounds;
    std::vector<bool> ready(sounds.size());
    std::vector<sound::Probe> probes(sounds.size());
    std::vector<sound::HeightProbe> heights(sounds.size());
    bool converts=true, checked=!self.convertsDolby;
    std::vector<int64_t> ticks;
    uint64_t need=0;
    const auto *bytes=(const uint8_t *)sample.bytes;
    // Of the first picture. Its metadata can be in the second layer's track.
    mkv::Bytes opening; int64_t opensAt=INT64_MIN;
    auto check=[&] {
        checked=true;
        mkv::Bytes last,out;
        converts=dolby::convertFrame(opening,self->_nalLength,last,out) && !last.empty();
    };
    mkv::walk(bytes,sample.length,need,[&](const mkv::Block &b) {
        if (!checked && b.track==self->_video.number && !b.frames.empty()) {
            if (opening.empty()) { opening=self->_strip+mkv::bytes(bytes+b.frames[0].first,b.frames[0].second); opensAt=b.tick; }
            if (!self->_second.number) check();
        }
        if (!checked && self->_second.number==b.track && b.tick==opensAt && !b.frames.empty()) {
            dolby::join(opening,self->_nalLength,self->_second.strip+mkv::bytes(bytes+b.frames[0].first,b.frames[0].second),dolby::lengthSize(self->_second));
            check();
        }
        if (!self->_video.defaultDuration && b.track==self->_video.number) ticks.push_back(b.tick);
        bool missing=!checked || (!self->_video.defaultDuration && ticks.size()<48);
        for (size_t i=0;i<sounds.size();i++) {
            if (!ready[i] && sounds[i].number==b.track && !b.frames.empty()) {
                mkv::Bytes frame=sounds[i].strip+mkv::bytes(bytes+b.frames[0].first,b.frames[0].second);
                if (sounds[i].firstTick<0) sounds[i].firstTick=b.tick;
                ready[i]=true;
                if (!mkv::prepareAudio(sounds[i],(const uint8_t *)frame.data(),frame.size())) {
                    sounds[i].entry.clear();
                    // Apple has no decoder for it, but mpv's library may.
                    for (auto &f : b.frames) {
                        if (!sound::Probe::possible(sounds[i])) break;
                        const int found=probes[i].feed(sounds[i],sounds[i].strip+mkv::bytes(bytes+f.first,f.second));
                        ready[i]=found!=0;
                        if (found) break;
                    }
                }
            }
            if (!heights[i].found && sounds[i].number==b.track && b.complete) for (auto &f : b.frames) heights[i].feed(sounds[i],sounds[i].strip+mkv::bytes(bytes+f.first,f.second));
            missing|=!ready[i] || (!heights[i].found && sound::Height::possible(sounds[i]));
        }
        return missing;
    });
    if (!_video.defaultDuration) _video.defaultDuration=mkv::frameDuration(ticks,_scale);
    if (!_marks.defaultDuration) _marks.defaultDuration=_video.defaultDuration;
    // Where the index leaves out long stretches it can't vouch for them.
    if (!_source && std::none_of(_pieces.begin(),_pieces.end(),[](const Piece &p) { return p.loose; })) _video.grid=mkv::gridOf(_keys,_video.defaultDuration,_scale);
    _marks.grid=_video.grid;
    _keys={};
    for (size_t i=0;i<sounds.size();i++) if (!ready[i] && !mkv::prepareAudio(sounds[i],nullptr,0)) sound::Probe::guess(sounds[i]);
    for (size_t i=0;i<sounds.size();i++) if (heights[i].found>0 && sounds[i].converted && sounds[i].timescale==48000) mkv::describeHeight(sounds[i],48000);
    if (_second.number && (!converts || !checked)) {
        // Without what the second track says, the first is still a whole HDR10 film.
        _second=mkv::Track();
        self.convertsDolby=NO;
        _strip.swap(_video.strip);
        _video.dolby.clear();
        self.dolbyProfile=_film.dolby=0;
        if (!mkv::prepareVideo(_video)) return @"Apple can’t play this film’s video format";
        converts=true;
    }
    if (!converts) return @"This file’s Dolby Vision could not be converted";
    if (_drawsAgain) {
        _redraw=film::Redraw::plan(_video,_scale);
        if (!_redraw) return @"This device can’t store the film’s pictures again";
        _video=_redraw->track;
    }
    [self readShapes:sample];
    return nil;
}

// How each sound is stored once options are on. Decoding a little of it says more than the file does.
- (void)readShapes:(NSData *)sample {
    _shapes.assign(_sounds.size(),{});
    std::vector<sound::Probe> probes(_sounds.size());
    std::vector<int> tries(_sounds.size());
    for (size_t i=0;i<_sounds.size();i++) { _shapes[i]=_sounds[i]; _shapes[i].entry.clear(); }
    auto finish=[&](mkv::Track &t,int rate,int channels) { if (!sound::Probe::describe(t,rate,channels,24)) t.entry.clear(); };
    uint64_t need=0;
    const auto *bytes=(const uint8_t *)sample.bytes;
    mkv::walk(bytes,sample.length,need,[&](const mkv::Block &b) {
        bool missing=false;
        for (size_t i=0;i<self->_sounds.size();i++) {
            const mkv::Track &t=self->_sounds[i];
            if (t.entry.empty() || !self->_shapes[i].entry.empty() || tries[i]>8) continue;
            if (t.converted) { finish(self->_shapes[i],(int)t.timescale,(int)(t.raised ? t.flat : t.outChannels)); continue; }
            if (t.number==b.track && b.complete) for (auto &f : b.frames) {
                mkv::Track heard=t;
                const int found=probes[i].feed(heard,t.strip+mkv::bytes(bytes+f.first,f.second));
                if (found>0) finish(self->_shapes[i],(int)heard.timescale,(int)heard.outChannels);
                if (found || ++tries[i]>8) { tries[i]=99; break; }
            }
            missing|=tries[i]<=8;
        }
        return missing;
    });
    for (size_t i=0;i<_sounds.size();i++) if (!_sounds[i].entry.empty() && _shapes[i].entry.empty()) {
        mkv::Track said=_sounds[i];
        said.entry.clear();
        sound::Probe::guess(said);
        if (!said.entry.empty()) finish(_shapes[i],(int)said.timescale,(int)said.outChannels);
    }
}

// The film has to start somewhere, also when nothing lists it.
- (BOOL)firstKeyframe:(mkv::Cue &)found {
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    BOOL (^wanted)(void)=^BOOL{ return !self->_closed && CFAbsoluteTimeGetCurrent()-began<8; };
    const double limit=1e9/_scale;
    NSMutableData *held=[NSMutableData data];
    uint64_t at=_media;
    while (at<_end) {
        const mkv::Glance g=mkv::glance((const uint8_t *)held.bytes,held.length,_marks,true);
        if (g.kind==mkv::Glance::More) {
            const uint64_t count=MIN(MAX(g.need,MAX(held.length*2,128ull<<10)),_end-at);
            if (count<=held.length || g.need>kLargestLook) return NO;
            NSData *more=[_reader read:at+held.length count:count-held.length while:wanted];
            if (!more) return NO;
            [held appendData:more];
            continue;
        }
        if (g.kind==mkv::Glance::Broken || g.tick>limit) return NO;
        if (g.kind==mkv::Glance::Key) { found={(uint64_t)MAX(0,g.tick),at-_segment,g.relative}; return YES; }
        if (!g.next) return NO;
        if (g.next<held.length) [held replaceBytesInRange:NSMakeRange(0,(NSUInteger)g.next) withBytes:NULL length:0];
        else held.length=0;
        at+=g.next;
    }
    return NO;
}

// An index can leave out long stretches, or be missing, and after the last picture there can be minutes with only sound. AVPlayer
// can't have such a stretch as one piece. What is in it isn't looked up here: that would mean reading all of it, with somebody
// waiting for the film to start. So it is cut evenly, and each piece is found when it is wanted.
- (void)cutGaps {
    auto measure=[&] {
        for (size_t i=0;i<_pieces.size();i++) _pieces[i].length=(i+1<_pieces.size() ? _pieces[i+1].start : _duration)-_pieces[i].start;
    };
    auto span=[&](size_t i) { return (i+1<_pieces.size() ? _pieces[i+1].cue.cluster : _end-_segment)-_pieces[i].cue.cluster; };
    auto whole=[&](size_t i) { return _pieces[i].length<=kLongestPiece && span(i)<=kLargestPiece; };
    measure();
    // Long enough for each to have a keyframe, going by the rest of the film.
    double longest=0, sum=0;
    int firm=0;
    for (size_t i=0;i<_pieces.size();i++) if (whole(i)) { longest=MAX(longest,_pieces[i].length); sum+=_pieces[i].length; firm++; }
    _apart=firm ? MIN(MAX(sum/firm,2),10) : 2;
    const double each=longest>0 ? MIN(MAX(longest*1.2,4),kLongestLoose) : kLongestLoose;
    std::vector<Piece> all;
    std::map<int64_t,uint64_t> places;
    for (size_t i=0;i<_pieces.size();i++) {
        const Piece &piece=_pieces[i];
        all.push_back(piece);
        places[(int64_t)piece.cue.time]=piece.cue.cluster;
        if (whole(i)) continue;
        const int count=(int)ceil(MAX(piece.length/each,span(i)/(double)(kLargestPiece/4)));
        for (const double start : mkv::cuts(piece.start,piece.start+piece.length,piece.length/count,self.warms ? self.near : 0))
            all.push_back({start,0,{(uint64_t)llround(start*1e9/_scale),0,0},true});
    }
    _pieces.swap(all);
    measure();
    [_condition lock];
    _places.swap(places);
    [_condition unlock];
}

// About where in the segment a time is, between the two clusters around it that are known. Called with the lock held.
- (uint64_t)guess:(int64_t)tick after:(std::pair<int64_t,uint64_t> *)after before:(std::pair<int64_t,uint64_t> *)before {
    std::pair<int64_t,uint64_t> from{0,_media-_segment}, to{llround(_duration*1e9/_scale),_end-_segment};
    const auto next=_places.upper_bound(tick);
    if (next!=_places.end()) to=*next;
    if (next!=_places.begin()) from=*std::prev(next);
    if (after) *after=from;
    if (before) *before=to;
    if (to.second<=from.second) return from.second;
    return from.second+(uint64_t)((double)(to.second-from.second)*std::clamp((double)(tick-from.first)/(double)MAX(1,to.first-from.first),0.,1.));
}

// Finds a cluster that starts before a time, and not long before. Going by how much film there is in how much of the file, that takes
// two or three looks. NO when nobody wants it any more, or nothing comes in.
- (BOOL)clusterBefore:(int64_t)tick into:(uint64_t &)found while:(BOOL (^)(void))wanted {
    const auto near=(int64_t)(3e9/_scale);
    std::pair<int64_t,uint64_t> after, before;
    [_condition lock];
    [self guess:tick after:&after before:&before];
    uint64_t from=[self guess:tick-near/2 after:nullptr before:nullptr];
    [_condition unlock];
    uint64_t stop=before.second, back=1<<20; // a cluster from stop on is too late
    bool late=false;
    for (int look=0;look<12 && tick-after.first>near && stop>after.second+(1<<20);look++) {
        from=MIN(MAX(from,after.second+4),stop-1);
        __block size_t place=SIZE_MAX, looked=0;
        __block int64_t time=0;
        const int64_t least=after.first, most=before.first;
        void (^search)(NSData *)=^(NSData *data) {
            if (place!=SIZE_MAX) return;
            const size_t at=mkv::findCluster((const uint8_t *)data.bytes+looked,data.length-looked,least,most,&time);
            if (at!=SIZE_MAX) place=looked+at;
            else looked=data.length>256 ? data.length-256 : 0;       // its time may still be to come
        };
        NSData *all=[_reader read:_segment+from count:MIN(stop-from,(uint64_t)16<<20) arrived:search while:^BOOL{ return place==SIZE_MAX && wanted(); }];
        if (all) search(all);
        else if (place==SIZE_MAX) return NO;
        if (place!=SIZE_MAX) {
            [_condition lock];
            _places[time]=from+place;
            [_condition unlock];
        }
        if (place==SIZE_MAX || time>tick) {
            stop=from; late=true;
            from-=MIN(from,back);
            back*=3;
            continue;
        }
        after={time,from+place};
        if (late && stop-after.second<=(4<<20)) break;
        [_condition lock];
        from=late ? after.second+(stop-after.second)/2 : [self guess:tick after:nullptr before:nullptr];
        [_condition unlock];
    }
    found=after.second;
    return YES;
}

// H.264 that every television with a screen of 1920 x 1080 knows, as it is.
- (BOOL)isSimple {
    const auto *c=(const uint8_t *)_marks.priv.data();
    const double rate=_marks.defaultDuration ? 1e9/_marks.defaultDuration : 24;
    return _film.codec==playback::Film::Codec::H264 && _marks.priv.size()>=7 && (c[1]==66 || c[1]==77 || c[1]==100) && c[3]<=42 && _film.bits==8 && _film.subsampled &&
        !_drawsAgain && _marks.width<=1920 && _marks.height<=1088 && rate<61 && _marks.transfer!=16 && _marks.transfer!=18;
}

// The picture that a receiver gets which couldn't play the film as it is.
- (NSString *)choosePicture {
    if (self.receiver<2) return nil;
    if (self.receiver==3 && ![self isSimple] && self.canSimplify) {
        _redraw=film::Redraw::plan(_marks,_scale,film::Redraw::Goal::Simple);
        if (!_redraw) return @"This device can’t store the film’s pictures again";
        _video=_redraw->track;
        _drawsAgain=YES;
        self.convertsDolby=NO;
        return nil;
    }
    if (_drawsAgain) {
        if (const auto less=film::Redraw::plan(_marks,_scale,film::Redraw::Goal::Far)) { _redraw=less; _video=less->track; }
        return nil;
    }
    // Under most Dolby Vision lies a whole HDR10 or HLG film. Its label is all that has to go.
    const int base=_video.dolbyBase();
    if (_video.dolbyProfile()!=8 || !base) return nil;
    _video.dolby.clear();
    if (base!=2 && _video.transfer==2) { _video.primaries=_video.matrix=9; _video.transfer=base==4 ? 18 : 16; }
    return mkv::prepareVideo(_video) ? nil : @"Apple can’t play this film’s video format";
}

// Dolby is only described by its own frames, and what isn't heard at the start of the film would be stored again, without its Atmos. So the
// sound that will play is looked for further on, as far as is fetched ahead anyway. It has to begin in the piece that the film starts with:
// one that is stored again has silence until then, and a player could wait for ever for the sound of a piece that has none.
- (void)listenFurther:(size_t)index {
    const mkv::Track &known=_sounds[index];
    if (_source || known.packed || known.firstTick>=0 || !known.converted || (known.codec!="A_EAC3" && known.codec!="A_AC3")) return;
    size_t here=0;
    while (here+1<_pieces.size() && _pieces[here+1].start<=self.near) here++;
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    const double stop=(_pieces[here].start+_pieces[here].length)*1e9/_scale;
    mkv::Track found=known;
    bool heard=false, over=false;
    const bool *done=&over;                  // a block would work on a copy
    auto hear=[&](NSData *data) {
        if (over) return;
        const auto *p=(const uint8_t *)data.bytes;
        uint64_t need=0;
        mkv::walk(p,data.length,need,[&](const mkv::Block &b) {
            if (b.track!=found.number || !b.complete || b.frames.empty()) return true;
            const mkv::Bytes frame=found.strip+mkv::bytes(p+b.frames[0].first,b.frames[0].second);
            over=true;
            heard=b.tick<stop && mkv::prepareAudio(found,(const uint8_t *)frame.data(),frame.size());
            found.firstTick=b.tick;
            return false;
        });
    };
    BOOL (^more)(void)=^BOOL{ return !*done && !self->_closed && CFAbsoluteTimeGetCurrent()-began<1.5; };
    uint64_t from=0, size=0;
    if (![self find:here from:from size:size while:more]) return;
    if (NSData *all=[_reader read:from count:MIN(MIN(size,(uint64_t)12<<20),_end-from) arrived:^(NSData *data){ hear(data); } while:more]) hear(all);
    if (!heard) return;
    found.converted=false; found.outChannels=found.outBits=0;
    _sounds[index]=found;
}

- (NSString *)chooseAudio:(NSInteger)audioIndex {
    if (audioIndex>=0 && audioIndex<(NSInteger)_sounds.size()) [self listenFurther:(size_t)audioIndex];
    const auto &sounds=_sounds;
    std::string language=audioIndex>=0 && audioIndex<(NSInteger)sounds.size() ? sounds[audioIndex].language : "";
    std::vector<size_t> kept;
    for (size_t i=0;i<sounds.size();i++) {
        if (sounds[i].entry.empty()) continue;
        // Keep the playing track. If Apple cannot decode it, take the same language.
        bool same=(NSInteger)i==audioIndex;
        bool commentary=sounds[i].commentary || [@(sounds[i].name.c_str()) ?: @"" rangeOfString:@"comment" options:NSCaseInsensitiveSearch].length;
        if (same || (_chosen<0 && !commentary && !language.empty() && sounds[i].language==language)) _chosen=(int)_audio.size();
        _audio.push_back(sounds[i]);
        mkv::Track &t=_audio.back();
        if (t.raised && self.flat) sound::Probe::describe(t,(int)t.timescale,(int)t.flat,24);
        if (t.raised) self.raised=YES;
        kept.push_back(i);
    }
    if (_chosen<0 && !_audio.empty() && language.empty()) _chosen=0;
    if (!sounds.empty() && _chosen<0) return @"Apple can’t play this MKV’s audio format";
    [_condition lock];
    _own=_audio.size();
    // A receiver may refuse the film for naming FLAC, so it only hears of sound options if there are some.
    _offersSlots=!self.receiver || (self.receiver==1 && (_look.any() || _late));
    _wide.assign(_own,0);
    for (size_t i=0;i<_own;i++) {
        const mkv::Track &full=_shapes[kept[i]];
        if (full.entry.empty()) continue;
        _wide[i]=full.outChannels;
        if (!_offersSlots) continue;
        mkv::Track two=full;
        const bool both=full.outChannels>2 && sound::Probe::describe(two,(int)full.timescale,2,24);
        for (int pair=0;pair<(both ? 2 : 1);pair++) for (int turn=0;turn<2;turn++) {
            _audio.push_back(pair ? two : full);
            _slots.push_back({i,pair!=0});
            _slots.back().look.stereo=pair!=0;       // for whoever asks for it before it is filled
        }
    }
    if (self.receiver) [self offerLess:kept];
    // The film can open with the options that are already on.
    const size_t first=_chosen<0 ? 0 : [self versionOf:(size_t)_chosen];
    // Not every receiver takes the picture and a sound in the same piece.
    _travels=!self.receiver && _chosen>=0 && first==(size_t)_chosen && !_audio[first].converted;
    if (_chosen>=0) _chosen=(int)first;
    [_condition unlock];
    [self writeMaster];
    return nil;
}

// The groups of sounds for a receiver: the film's own, then without what only Apple's newest players know, then AAC in stereo, which all of them do. Nothing
// is converted before somebody asks. Called with the lock held.
- (void)offerLess:(const std::vector<size_t> &)kept {
    const size_t count=_audio.size();
    std::vector<size_t> own(count), flat(count), small(count);
    for (size_t i=0;i<count;i++) {
        own[i]=flat[i]=small[i]=i;
        const Slot *slot=i<_own ? nullptr : &_slots[i-_own];
        const mkv::Track &full=_shapes[kept[slot ? slot->source : i]];
        if (full.entry.empty()) continue;            // it can only go out as it is
        if (_audio[i].raised) {
            Slot less{i,false};
            less.fixed=true;
            flat[i]=_audio.size();
            _audio.push_back(full); _slots.push_back(less);
            slot=nullptr;
        }
        // Without options, what is AAC in stereo stays as it is.
        const bool changes=self.receiver>1 && (_look.any() || _late);
        const mkv::Track &now=_audio[i];
        if (!slot && !changes && !now.converted && now.codecString=="mp4a.40.2" && now.channels<=2 && (now.timescale==48000 || now.timescale==44100)) continue;
        mkv::Track two=full;
        if (!sound::Probe::describeSmall(two)) continue;
        Slot less{slot ? slot->source : i,full.outChannels>2};
        less.fixed=true;
        if (slot) { less.with=i-_own; less.look=slot->look; }
        if (changes) { less.look=_look; less.delay=_late; }
        less.look.stereo=less.pair;
        small[i]=_audio.size();
        _audio.push_back(two); _slots.push_back(less);
    }
    if (self.receiver>1) { _groups={small}; return; }
    _groups={own};
    if (flat!=own) _groups.push_back(flat);
    if (small!=own) _groups.push_back(small);
}
@end
