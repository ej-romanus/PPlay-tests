// Subtitles, chapters and fonts.
#import "SMPVRemuxParts.h"

@implementation SMPVRemux (Words)

- (BOOL)sendCaptions:(size_t)track of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give {
    if (track>=_captions.size()) {
        NSData *lines=[self captionsOf:_offered[track-_captions.size()] at:index];
        return give([self captionHead]) && give(lines);
    }
    __block NSData *found=nil;
    return [self with:index picture:NO do:^BOOL(SMPVPiece *piece) {
        while (!piece->ended) if (![self pause:wanted]) return NO;
        found=piece->failed ? nil : piece->captions[track];
        return found!=nil;
    }] && give([self captionHead]) && (mkv::textSubtitle(_captions[track]) ? give(found) : [self readWords:track of:index to:give]);
}

/// The one that reads a track of pictures. Under _condition.
- (PictureWords *)wordsOf:(size_t)track {
    PictureWords *words=_words[@(track)];
    if (words) return words;
    const mkv::Track &from=_captions[track];
    words=[[PictureWords alloc] initWithCodec:@(from.codec.c_str()) setup:[NSData dataWithBytes:from.priv.data() length:from.priv.size()] language:@(from.language.c_str()) ?: @""];
    _words[@(track)]=words;
    return words;
}
/// Before the small window or a television wants the lines. Not at once, because the film starts now.
- (void)prepareWords {
    __weak SMPVRemux *weakSelf=self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,8*NSEC_PER_SEC),dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        SMPVRemux *me=weakSelf;
        if (!me || me->_closed) return;
        [me->_condition lock];
        const auto first=std::find_if(me->_captions.begin(),me->_captions.end(),[](const mkv::Track &t) { return !mkv::textSubtitle(t); });
        PictureWords *words=first==me->_captions.end() ? nil : [me wordsOf:(size_t)(first-me->_captions.begin())];
        [me->_condition unlock];
        [words prepare:nil];
    });
}

/// Pictures as text. Each line goes out as soon as it has been read.
- (BOOL)readWords:(size_t)track of:(size_t)index to:(BOOL (^)(NSData *))give {
    const size_t line=(size_t)(std::find(_captionOptions.begin(),_captionOptions.end(),(int)track)-_captionOptions.begin());
    std::vector<PicturePacket> packets;
    [_condition lock];
    PictureWords *words=[self wordsOf:track];
    // What still shows from the piece before counts too.
    for (size_t each=index ? index-1 : 0;each<=index;each++) if (SMPVLines *lines=_said[@(each)]) for (size_t i=0;i<lines->packets[line].size();i++) {
        const auto &one=lines->packets[line][i];
        if (one.size) packets.push_back({[NSData dataWithBytes:lines->data.data()+one.at length:one.size],llround(one.tick*_scale/1e6),lines->durations[line][i]});
    }
    [_condition unlock];
    static const mkv::Track plain=[]{ mkv::Track t; t.codec="S_TEXT/UTF8"; return t; }();
    const int64_t begins=llround(_pieces[index].start*1000), ends=llround((_pieces[index].start+_pieces[index].length)*1000);
    return [words read:packets from:begins to:ends give:^BOOL(NSString *text,int64_t start,int64_t length) {
        if (length<=0) return YES;
        const std::string cue=mkv::cue(plain,text.UTF8String ?: "",start/1e3,length/1e3);
        return give([NSData dataWithBytes:cue.data() length:cue.size()]);
    }];
}

// What a piece of subtitles starts with. For a delay, the clock of its lines starts at another moment of the film.
- (NSData *)captionHead {
    const double delay=self.captionDelay;
    const std::string head="WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:"+std::to_string(llround(MAX(0,delay)*90000))+",LOCAL:"+mkv::clock(-delay)+"\n\n";
    return [NSData dataWithBytes:head.data() length:head.size()];
}

// The lines of a subtitle file that show during a piece.
- (NSData *)captionsOf:(Offered &)offered at:(size_t)index {
    std::string text;
    const double delay=self.captionDelay, rate=self.captionRate, from=_pieces[index].start-delay, to=index+1==_pieces.size() ? INFINITY : _pieces[index+1].start-delay;
    static const mkv::Track styled=[]{ mkv::Track t; t.codec="S_TEXT/ASS"; return t; }();
    @synchronized(self) {
        if (NSURL *lent=self.lent; offered.spare && lent!=offered.file) {
            offered.file=lent;
            offered.read=false; offered.tried=-1e9; offered.lines.clear();
        }
        // One that didn't come may come later, but every piece would wait for it.
        if (offered.file && !offered.read && CFAbsoluteTimeGetCurrent()-offered.tried>5) {
            NSData *data=[self contentsOf:offered.file];
            offered.read=data!=nil;
            offered.tried=CFAbsoluteTimeGetCurrent();
            const auto &m=MediaBridge::get();
            // With its styles, because those say which lines belong at the top.
            smpv_subs *subs=data.length ? m.subs_file((const uint8_t *)data.bytes,(int64_t)data.length,offered.file.lastPathComponent.UTF8String,0,NULL,"") : NULL;
            if (subs) {
                m.subs_each(subs,&offered.lines,[](void *to,const char *line,int64_t start,int64_t length) {
                    const double from=start/1e3, lasts=length>0 ? length/1e3 : 3;
                    ((std::vector<Offered::Line> *)to)->push_back({from,from+lasts,std::string("0,0,,,0,0,0,,")+line});
                });
                m.subs_close(subs);
            }
        }
        // One that goes on into the next piece is in both, and AVPlayer knows it again.
        for (auto &line : offered.lines) if (line.from*rate<to && line.to*rate>from) text+=mkv::cue(styled,line.text,line.from*rate,(line.to-line.from)*rate);
    }
    return [NSData dataWithBytes:text.data() length:text.size()];
}
- (NSData *)contentsOf:(NSURL *)file {
    if (file.isFileURL) return [NSData dataWithContentsOfURL:file];
    __block NSData *found=nil;
    dispatch_semaphore_t done=dispatch_semaphore_create(0);
    [[NSURLSession.sharedSession dataTaskWithURL:file completionHandler:^(NSData *data,NSURLResponse *response,NSError *error) {
        NSHTTPURLResponse *http=[response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)response : nil;
        if (!error && http.statusCode<400) found=data;
        dispatch_semaphore_signal(done);
    }] resume];
    dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,8*(int64_t)NSEC_PER_SEC));      // AVPlayer waits ten
    return found;
}

- (void)keep:(SMPVLines *)lines for:(size_t)index {
    [_condition lock];
    // One that is fetched again has less in it at first.
    SMPVLines *before=_said[@(index)];
    if (!_closed && (!before || before->data.size()<=lines->data.size())) _said[@(index)]=lines;
    NSUInteger total=0;
    for (SMPVLines *each in _said.allValues) total+=each->data.size();
    while (total>kLineBytes && _said.count>1) {
        NSNumber *far=nil;
        for (NSNumber *key in _said) if (!far || llabs(key.longLongValue-(long long)_latest)>llabs(far.longLongValue-(long long)_latest)) far=key;
        total-=_said[far]->data.size();
        [_said removeObjectForKey:far];
    }
    [_condition unlock];
}

- (NSString *)subtitleCodec:(NSInteger)index setup:(NSData **)setup {
    if (index<0 || index>=(NSInteger)_lines.size()) return nil;
    const mkv::Track &t=_lines[(size_t)index];
    if (t.packed && !t.deflated) return nil;
    if (mkv::boxedSubtitle(t)) { if (setup) *setup=nil; return @"S_TEXT/UTF8"; }     // as they were read
    if (setup) *setup=[NSData dataWithBytes:t.priv.data() length:t.priv.size()];
    return @(t.codec.c_str());
}

- (void)subtitlesFor:(NSInteger)index except:(NSMutableDictionary<NSNumber *,NSNumber *> *)seen add:(void (^)(NSData *,int64_t,int64_t))add {
    if (index<0 || index>=(NSInteger)_lines.size()) return;
    [_condition lock];
    NSMutableDictionary<NSNumber *,SMPVLines *> *said=[_said mutableCopy];
    if (_ahead) said[@-1]=_ahead;
    [_condition unlock];
    for (NSNumber *key in [said.allKeys sortedArrayUsingSelector:@selector(compare:)]) {
        SMPVLines *lines=said[key];
        const auto &packets=lines->packets[(size_t)index];
        const size_t given=seen[key].unsignedLongValue;
        if (packets.size()<=given) continue;
        seen[key]=@(packets.size());
        for (size_t i=given;i<packets.size();i++)
            add([NSData dataWithBytes:lines->data.data()+packets[i].at length:packets[i].size],llround(packets[i].tick*_scale/1e6),lines->durations[(size_t)index][i]);
    }
}

- (void)loadChapters:(void (^)(NSArray<PPRemuxChapter *> *))completion {
    dispatch_async(_work,^{
        NSMutableArray<PPRemuxChapter *> *all=[NSMutableArray array];
        NSData *data=self->_chapters;
        if (!data && self->_chaptersAt && !self->_closed) data=[self element:0x1043A770 at:self->_chaptersAt];
        self->_chapters=nil;
        for (auto &each : self->_source ? self->_source->chapters : mkv::parseChapters((const uint8_t *)data.bytes,data.length))
            [all addObject:[[PPRemuxChapter alloc] initWithTitle:@(each.name.c_str()) ?: @"" start:each.start/1e9]];
        dispatch_async(dispatch_get_main_queue(),^{ completion(all); });
    });
}

- (void)loadFonts:(void (^)(NSDictionary<NSString *,NSData *> *))completion {
    dispatch_async(_work,^{
        NSMutableDictionary *fonts=[NSMutableDictionary dictionary];
        NSData *attached=self->_attached && !self->_closed ? [self element:0x1941A469 at:self->_attached cut:YES] : nil;
        mkv::Cursor((const uint8_t *)attached.bytes,attached.length).children([&](uint32_t id,const uint8_t *p,size_t n) {
            if (id!=0x61A7) return;
            mkv::Bytes name,type; const uint8_t *data=nullptr; size_t size=0;
            mkv::Cursor(p,n).children([&](uint32_t id,const uint8_t *q,size_t m) {
                if (id==0x466E) name=mkv::bytes(q,m);
                if (id==0x4660) type=mkv::bytes(q,m);
                if (id==0x465C) { data=q; size=m; }
            });
            NSString *file=@(name.c_str()) ?: @"font";
            // Writers give fonts all sorts of types.
            const bool font=type.find("font")!=mkv::Bytes::npos || type.find("truetype")!=mkv::Bytes::npos || type.find("opentype")!=mkv::Bytes::npos ||
                [@[@"ttf",@"otf",@"ttc",@"otc"] containsObject:file.pathExtension.lowercaseString];
            if (data && size && font) fonts[file]=[NSData dataWithBytes:data length:size];
        });
        dispatch_async(dispatch_get_main_queue(),^{ completion(fonts); });
    });
}
@end
