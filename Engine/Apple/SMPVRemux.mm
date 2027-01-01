#import "SMPVRemuxParts.h"

@implementation SMPVPiece @end
@implementation SMPVLines @end

@implementation SMPVRemux

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if ((self=[super init])) {
        _url=url; _headers=[headers copy];
        _reader=[[SMPVRangeReader alloc] initWithURL:url headers:headers];
        _work=dispatch_queue_create("remux.open",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INITIATED,0));
        _captionRate=1; _chosen=-1; _closed=false; _scale=1e6; _early=SIZE_MAX; _answers=0;
        _condition=[NSCondition new];
        _cache=[NSMutableDictionary dictionary];
        _recent=[NSMutableArray array];
        _making=[NSMutableDictionary dictionary];
        _makers=dispatch_queue_create("remux.pieces",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_CONCURRENT,QOS_CLASS_USER_INITIATED,0));
        _clients=[NSMutableIndexSet indexSet];
        _said=[NSMutableDictionary dictionary];
        _words=[NSMutableDictionary dictionary];
    }
    return self;
}

- (BOOL)trusts { return _reader.trusts; }
- (void)setTrusts:(BOOL)trusts { _reader.trusts=trusts; }

- (void)inspectOnQueue {
    if (_inspected) return;
    _inspected=YES;
    @autoreleasepool { _problem=[self readTracks]; }
    self.canSimplify=!_problem && ([self isSimple] || film::Redraw::simplifies(_marks));
    self.interrupted=_reader.failure!=nil;
}

- (void)indexOnQueue {
    [self inspectOnQueue];
    if (_indexed || _problem) return;
    _indexed=YES;
    @autoreleasepool { _problem=[self readIndex]; }
    [_reader forgetEnd];
}

- (void)inspectFor:(BOOL (^)(const playback::Film &))wants completion:(void (^)(BOOL))completion {
    dispatch_async(_work,^{
        [self inspectOnQueue];
        BOOL wanted=wants(self->_film);
        playback::Film raised=self->_film;
        raised.raised=true;
        // Looking takes a moment, so only where it decides something.
        if (self->_film.known() && !wanted && wants(raised)) {
            if (self->_recalled.listened) self->_film.raised=self->_recalled.raised;
            else @autoreleasepool { [self listenForHeight]; }
            self->_learned.listened=true; self->_learned.raised=self->_film.raised;
            wanted=self->_film.raised;
        }
        dispatch_async(dispatch_get_main_queue(),^{ completion(wanted); });
        if (self.matroska && wanted) [self indexOnQueue];
    });
}
- (playback::Film)film { return _film; }
- (double)framesPerSecond { return _video.defaultDuration ? 1e9/_video.defaultDuration : 0; }
- (double)megabits { return _duration>60 ? _reader.length*8/_duration/1e6 : 0; }
- (double)givenMegabits { const auto redraw=_redraw; return MAX(self.megabits,redraw ? redraw->megabits : 0); }

- (void)openAudio:(NSInteger)audioIndex startAt:(double)seconds completion:(void (^)(NSURL *,NSString *))completion {
    dispatch_async(_work,^{
        [self indexOnQueue];
        self->_start=seconds;
        NSString *reason=self->_problem ?: [self choosePicture] ?: [self chooseAudio:audioIndex] ?: [self listen];
        if (!reason && self.live && self.receiver) [self gatherLive];
        self->_reader.waits=YES;             // now the viewer decides what is worth waiting for
        NSURL *playlist=reason ? nil : [NSURL URLWithString:[NSString stringWithFormat:@"http://127.0.0.1:%d/%s/master.m3u8",self->_port,self->_token.c_str()]];
        self.interrupted=self->_reader.failure!=nil;
        if (reason) [self close];
        else [self prepareWords];
        dispatch_async(dispatch_get_main_queue(),^{ completion(playlist,reason); });
    });
}

- (void)close {
    if (_closed.exchange(true)) return;
    [_reader close];
    if (self.live) _source->stop();
    [_condition lock];
    [_parts close];
    [_cache removeAllObjects];
    [_said removeAllObjects];
    if (_layer) _layer->clear();
    _tails.clear();
    _ends.clear();
    // Wake connections that are idle between requests.
    [_clients enumerateIndexesUsingBlock:^(NSUInteger fd,BOOL *stop){ shutdown((int)fd,SHUT_RDWR); }];
    [_condition broadcast];
    [_condition unlock];
}

- (BOOL)arriving { return _voicing.load()>0 || CFAbsoluteTimeGetCurrent()-MAX(_reader.heard,_drew.load())<5; }
- (BOOL)asking { return _reader.asking; }
- (BOOL)repeats { return _reader.repeats; }
- (double)silent { return _reader.silent; }
- (void)renew:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers { [_reader renew:url headers:headers]; }
- (void)explain:(void (^)(NSString *))done { [_reader explain:done]; }
- (NSString *)account { return [_reader account]; }
- (BOOL)answered { return _reader.heard>0; }
- (int)hung { return _reader.passed; }
- (double)answer { return _reader.answer; }
- (BOOL)cutOff { return (_reader.lost>_reader.heard && !_reader.asking) || (self.live && _source->there().lost); }


- (BOOL)offersSound {
    [_condition lock];
    const BOOL offers=!self.receiver || _offersSlots;
    [_condition unlock];
    return offers;
}
- (NSInteger)audioOptionForIndex:(NSInteger)index {
    const NSInteger own=[self ownIndex:index];
    if (own<0) return -1;
    [_condition lock];
    const NSInteger option=(size_t)own<_own ? (NSInteger)[self versionOf:(size_t)own] : own;
    [_condition unlock];
    return option;
}
- (NSInteger)subtitleOptionForIndex:(NSInteger)index {
    if (self.receiver>1) return -1;          // their lists have none
    const NSInteger own=(NSInteger)_captionOptions.size();
    if (index>=own) return index-own<(NSInteger)_offered.size() ? (NSInteger)_captions.size()+index-own : -1;
    return index>=0 ? _captionOptions[(size_t)index] : -1;
}
- (void)offer:(NSURL *)file name:(NSString *)name language:(NSString *)language {
    _offered.push_back({file,name.UTF8String ?: "",language.length ? language.UTF8String : "und"});
}
- (void)offerSpare {
    _offered.push_back({nil,"Added","und"});
    _offered.back().spare=true;
}

@end
