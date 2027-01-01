#import "SMPVRangeReader.h"
#include <algorithm>
#include <fcntl.h>
#include <unistd.h>

@class SMPVRangeLine;
@interface SMPVRangeJob : NSObject {
@public
    NSMutableData *data;
    uint64_t offset, count;
    NSInteger status;
    double pause;               // seconds that the server asks us to stay away
    NSURL *url;
    int turn;                                // which of the addresses led there
    BOOL done, unsupported;
    uint64_t total;                          // what a server says that only hands out all of it
    CFTimeInterval heard, began;             // when something last came, and the first of it
    // Some requests hang, and the same one is answered at once on another connection. So one that stays silent gets others beside
    // it, and the first to bring something goes on alone. See push:.
    NSMutableArray<SMPVRangeLine *> *lines;
    CFTimeInterval pushed;                   // when the last of them was sent
    int extra;                               // how many were sent beside it since something came
    BOOL crowded;                            // the server wants fewer of them
}
@end
@implementation SMPVRangeJob @end

/// One request for a job, on one of the connections.
@interface SMPVRangeLine : NSObject {
@public
    SMPVRangeJob *job;
    NSURLSession *session;
    NSURLSessionDataTask *task;
    uint64_t at;                             // the first byte that it brings
    CFTimeInterval sent;
    NSURL *from, *url;                       // where it was sent, and where its answer came from, once that is right
    BOOL fresh;                              // it has a session of its own
    BOOL whole;                              // it has brought all that it was asked for
    int turn;                                // which of the addresses it was sent to, see renew:
}
@end
@implementation SMPVRangeLine @end

@interface SMPVRangeReader ()
@property(atomic,readwrite) uint64_t length;
@property(atomic,readwrite) CFTimeInterval lost;
@property(atomic,readwrite) int passed;
@property(atomic,readwrite) double answer;
@property(atomic,readwrite) BOOL playlist, list, endless, crowded;
@end

@implementation SMPVRangeReader {
    NSURL *_url, *_direct;
    NSDictionary<NSString *,NSString *> *_headers;
    NSURL *_before;                         // the address before renew:, until the new one has shown that it leads to the same file
    NSDictionary<NSString *,NSString *> *_headersBefore;
    int _turn;                              // counts the addresses
    BOOL _here;                             // the file is on this device
    NSURLSession *_session;                 // for what is asked next
    NSMutableArray<NSURLSession *> *_sessions;       // all that aren't over
    NSURLSessionConfiguration *_how;
    NSCondition *_condition;
    NSMutableDictionary<NSNumber *,SMPVRangeLine *> *_lines;
    SMPVRangeJob *_kept, *_end;             // what is fetched ahead, and the end of the file
    uint64_t _soon, _soonCount;             // what is expected to be read, until it is asked for
    BOOL _closed;
    double _patience;           // seconds without data before a request counts as lost
    double _usual;              // how long an answer takes where the film is, going by the last ones, or 0
    double _slack;              // grows when asking twice turned out to be for nothing
    // For a server that only hands out all of it
    NSURLSessionDataTask *_whole;
    int _disk;                  // the file it goes to, which nobody else can see
    uint64_t _come;             // how much of it is there
    NSCountedSet<NSString *> *_ends;        // how far requests had come that ended without an answer, or with a refusal. See explain:
    // For account
    int _readers;               // how many wait for something
    CFTimeInterval _since;      // when somebody began to wait
    double _longest;            // the longest that nothing came while somebody waited
    int _again;                 // how many requests were sent once more
    uint64_t _bytes[30];        // what came in each of the last seconds
    long _second;               // the newest of them
}

// These belong to the connection, or would change which bytes come back.
static BOOL carriesHeader(NSString *name) {
    return ![@[@"range",@"host",@"connection",@"content-length",@"accept-encoding",@"if-range"] containsObject:name.lowercaseString];
}
static BOOL privateHeader(NSString *name) {
    return [@[@"authorization",@"cookie",@"proxy-authorization"] containsObject:name.lowercaseString];
}
// How many seconds without data a request may take. PPlay's own torrent server gets all the time it wants.
static double patienceWith(NSURL *url) { return [url.host isEqual:@"127.0.0.1"] ? 3600 : 25; }
static BOOL sameOrigin(NSURL *a,NSURL *b) {
    return a.host && [a.host caseInsensitiveCompare:b.host ?: @""]==NSOrderedSame && [a.scheme isEqual:b.scheme] && (a.port==b.port || [a.port isEqual:b.port]);
}

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if (!(self=[super init])) return nil;
    _url=url;
    _headers=[headers copy];
    _condition=[NSCondition new];
    _lines=[NSMutableDictionary dictionary];
    _sessions=[NSMutableArray array];
    _slack=1;
    _disk=-1;
    _here=url.isFileURL;
    if (_here) {
        NSNumber *size=nil;
        [url getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
        self.length=size.unsignedLongLongValue;
    } else {
        NSURLSessionConfiguration *cfg=NSURLSessionConfiguration.ephemeralSessionConfiguration;
        cfg.URLCache=nil;
        cfg.requestCachePolicy=NSURLRequestReloadIgnoringLocalCacheData;
        // PPlay's own torrent server says nothing until somebody sends the piece, and hangs up when it can't go on.
        _patience=patienceWith(url);
        cfg.timeoutIntervalForRequest=_patience>1000 ? _patience : 20;
        cfg.HTTPMaximumConnectionsPerHost=8;
        _how=cfg;
        _session=[self connect];
    }
    return self;
}

// Debrid links redirect. Reuse the final address, and go back if it expires.
- (NSMutableURLRequest *)request { return [self requestTo:_direct ?: _url]; }
- (NSMutableURLRequest *)requestTo:(NSURL *)place {
    NSMutableURLRequest *request=[NSMutableURLRequest requestWithURL:place];
    for (NSString *name in _headers)
        if (carriesHeader(name) && (!privateHeader(name) || sameOrigin(request.URL,_url)))
            [request setValue:_headers[name] forHTTPHeaderField:name];
    return request;
}
- (NSURLSession *)connect {
    NSURLSession *session=[NSURLSession sessionWithConfiguration:_how delegate:self delegateQueue:nil];
    [_sessions addObject:session];
    return session;
}
// Two sessions can give their tasks the same number.
static NSNumber *numberOf(NSURLSessionTask *task) { return @((uintptr_t)(__bridge void *)task); }

// The next four are called with the lock held.
- (void)start:(SMPVRangeJob *)job { [self start:job from:_direct ?: _url]; }
- (void)start:(SMPVRangeJob *)job from:(NSURL *)place {
    job->data=[NSMutableData data];
    job->heard=job->began=CFAbsoluteTimeGetCurrent();
    [self send:job from:place on:_session];
}
- (SMPVRangeLine *)send:(SMPVRangeJob *)job from:(NSURL *)place on:(NSURLSession *)session {
    SMPVRangeLine *line=[SMPVRangeLine new];
    line->job=job;
    line->session=session;
    line->from=place;
    line->turn=_turn;
    line->at=job->offset+job->data.length;
    line->sent=job->pushed=CFAbsoluteTimeGetCurrent();
    NSMutableURLRequest *request=[self requestTo:place];
    [request setValue:[NSString stringWithFormat:@"bytes=%llu-%llu",line->at,job->offset+job->count-1] forHTTPHeaderField:@"Range"];
    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    line->task=[session dataTaskWithRequest:request];
    if (!job->lines) job->lines=[NSMutableArray array];
    [job->lines addObject:line];
    _lines[numberOf(line->task)]=line;
    [line->task resume];
    return line;
}
- (void)end:(SMPVRangeLine *)line {
    SMPVRangeJob *job=line->job;
    [job->lines removeObjectIdenticalTo:line];
    [_lines removeObjectForKey:numberOf(line->task)];
    // To cancel one that has brought everything would close a connection that the next one can use.
    if (!line->whole) [line->task cancel];
    if (line->fresh) [line->session finishTasksAndInvalidate];
}
- (void)endAll:(SMPVRangeJob *)job {
    for (SMPVRangeLine *line in job->lines.copy) [self end:line];
}

// Whether the job is one to ask for again at all, and how long nothing may come before that. Called with the lock held.
- (BOOL)canPush:(SMPVRangeJob *)job { return _patience<1000 && !_closed && !job->done && !job->crowded && job->count && job->data.length<job->count; }
- (double)calm:(SMPVRangeJob *)job { return job->status ? 2 : _usual>0 ? MIN(MAX(_usual*2.5+.3,.8)*_slack,2) : .7; }
// Sends the request once more, on a connection of its own, if nothing has come for longer than usual. Whoever waits for the job calls this
// now and then, with the lock held.
- (void)push:(SMPVRangeJob *)job {
    static const double later[]={0,2,3,4};
    if (![self canPush:job] || CFAbsoluteTimeGetCurrent()-MAX(job->heard,job->pushed)<(job->extra ? later[MIN(job->extra,3)] : [self calm:job])) return;
    // The first is still the one to come if the server is only slow, and the latest if it isn't.
    if (job->lines.count>2) [self end:job->lines[1]];
    job->extra++;
    _again++;
    // A link that has led somewhere can have run out. So the second one goes back to where it began.
    SMPVRangeLine *line=[self send:job from:job->extra%2 ? _direct ?: _url : _url on:[self connect]];
    line->fresh=YES;
}
// Something came for the job. The others that ask for the same aren't needed any more.
- (void)wins:(SMPVRangeLine *)line {
    SMPVRangeJob *job=line->job;
    if (job->extra) {
        if (line->fresh) {
            self.passed++;
            _slack=MAX(1,_slack*.8);
            // The other connection hangs, so nothing more is asked there. What still comes on it may go on.
            [_session finishTasksAndInvalidate];
            _session=line->session;
            line->fresh=NO;
            if (line->url && line->turn==_turn) _direct=line->url;
        } else if (!job->data.length) _slack=MIN(3,_slack*1.5);
        for (SMPVRangeLine *other in job->lines.copy) if (other!=line) [self end:other];
        job->extra=0;
    }
    if (line->url) { job->url=line->url; job->turn=line->turn; }
}

// Which part that is fetched ahead has a place, or will have it sooner than another request. Called with the lock held.
- (SMPVRangeJob *)ahead:(uint64_t)offset {
    // Some servers only send the end once the start is through. So that one doesn't count before it comes.
    if (_end && offset>=_end->offset && offset-_end->offset<_end->data.length) return _end;
    if (!_kept || offset<_kept->offset || offset>=_kept->offset+_kept->count) return nil;
    const uint64_t have=_kept->data.length;
    const double pace=have/MAX(.05,CFAbsoluteTimeGetCurrent()-_kept->began);
    return offset<=_kept->offset+have+MAX(256<<10,(uint64_t)MIN(pace*.4,8<<20)) ? _kept : nil;
}
// Called with the lock held.
- (void)drop:(SMPVRangeJob *)job {
    if (!job) return;
    if (job==_kept) _kept=nil;
    if (job==_end) _end=nil;
    [self endAll:job];
    // Someone else can be waiting for it, who then asks for just what they want.
    job->done=YES;
    [_condition broadcast];
}
- (void)forgetEnd {
    [_condition lock];
    self.wantsEnd=NO;
    [self drop:_end];
    [_condition unlock];
}
// Asks for the end of a file that is there. length is 0 when nobody has said it yet. Called with the lock held.
- (void)fetchEnd:(NSURL *)place length:(uint64_t)length {
    if (_closed || !self.wantsEnd) return;
    self.wantsEnd=NO;
    if (length && length<(8<<20)) return;        // all of that is here soon
    const uint64_t count=1<<20;
    NSMutableURLRequest *request=[self requestTo:place];
    [request setValue:length ? [NSString stringWithFormat:@"bytes=%llu-%llu",length-count,length-1] : [NSString stringWithFormat:@"bytes=-%llu",count] forHTTPHeaderField:@"Range"];
    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    _end=[SMPVRangeJob new];
    _end->offset=length ? length-count : UINT64_MAX;     // until the server says where that is
    _end->count=length ? count : 0;
    _end->data=[NSMutableData data];
    _end->heard=_end->began=CFAbsoluteTimeGetCurrent();
    SMPVRangeLine *line=[SMPVRangeLine new];
    line->job=_end;
    // The start would hold it up on the same one, or hang it as well.
    line->session=[self connect];
    line->fresh=YES;
    line->task=[line->session dataTaskWithRequest:request];
    line->sent=_end->began;
    _end->lines=[NSMutableArray arrayWithObject:line];
    _lines[numberOf(line->task)]=line;
    [line->task resume];
}
- (void)expect:(uint64_t)offset count:(uint64_t)count {
    [_condition lock];
    _soon=offset; _soonCount=_here ? 0 : count;
    [_condition unlock];
}
// Asks for it from where the film is. length is 0 when nobody has said it yet. Called with the lock held.
- (void)fetchExpected:(NSURL *)place length:(uint64_t)length {
    const uint64_t count=length ? MIN(_soonCount,length>_soon ? length-_soon : 0) : _soonCount;
    if (_closed || _kept || !count) return;
    _soonCount=0;
    _kept=[SMPVRangeJob new];
    _kept->offset=_soon; _kept->count=count;
    [self start:_kept from:place];
}
- (void)keep:(uint64_t)offset count:(uint64_t)count {
    if (_here || !count) return;
    [_condition lock];
    _soonCount=0;
    if (!_closed && ![self ahead:offset]) {
        [self drop:_kept];
        _kept=[SMPVRangeJob new];
        _kept->offset=offset; _kept->count=count;
        [self start:_kept];
    }
    [_condition unlock];
}

// Starts to fetch all of the file. Called with the lock held.
- (BOOL)fetchWhole:(uint64_t)length {
    if (_whole) return YES;
    NSString *folder=NSTemporaryDirectory();
    const uint64_t room=[[NSFileManager.defaultManager attributesOfFileSystemForPath:folder error:nil][NSFileSystemFreeSize] unsignedLongLongValue];
    if (!length || length>room/2) return NO;
    NSString *path=[folder stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
    _disk=open(path.fileSystemRepresentation,O_RDWR|O_CREAT|O_EXCL,0600);
    if (_disk<0) return NO;
    unlink(path.fileSystemRepresentation);   // so that nothing is left of it, whatever happens
    self.length=length;
    NSMutableURLRequest *request=[self request];
    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    _whole=[_session dataTaskWithRequest:request];
    [_whole resume];
    _straight=YES;
    return YES;
}
- (NSData *)wait:(uint64_t)offset count:(uint64_t)count arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted {
    // The answer that starts it says how long the file is, after the caller has asked.
    if (self.length) {
        if (offset>=self.length) return nil;
        count=MIN(count,self.length-offset);
    }
    NSMutableData *result=[NSMutableData dataWithCapacity:(NSUInteger)count];
    CFTimeInterval heard=CFAbsoluteTimeGetCurrent();
    uint64_t before=0;
    while (true) {
        [_condition lock];
        const uint64_t come=_come;
        const BOOL closed=_closed;
        const uint64_t from=offset+result.length;
        const uint64_t have=come>from ? MIN(come-from,MIN(count-result.length,(uint64_t)1<<20)) : 0;
        if (have && !closed) {
            const NSUInteger old=result.length;
            result.length+=(NSUInteger)have;
            if (pread(_disk,(char *)result.mutableBytes+old,(size_t)have,(off_t)from)!=(ssize_t)have) { [_condition unlock]; return nil; }
        }
        if (!have && !closed) [_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
        [_condition unlock];
        if (closed || (!self.waits && offset+count>come+(32<<20))) return nil;
        if (come>before) { before=come; heard=CFAbsoluteTimeGetCurrent(); }
        if (have) {
            if (result.length>=count) return result;
            if (arrived) arrived(result);
        }
        if (wanted && !wanted()) return nil;
        if (CFAbsoluteTimeGetCurrent()-heard>_patience) {
            self.failure=@"The stream stopped responding";
            self.lost=CFAbsoluteTimeGetCurrent();
            return nil;
        }
    }
}

- (void)forget:(uint64_t)offset {
    [_condition lock];
    if (_kept && _kept->offset==offset) [self drop:_kept];
    [_condition unlock];
}
- (void)leave:(uint64_t)offset {
    [_condition lock];
    if (_kept && (offset<_kept->offset || offset>_kept->offset+_kept->data.length+(16<<20))) [self drop:_kept];
    [_condition unlock];
}
- (BOOL)asking {
    [_condition lock];
    const BOOL asking=_lines.count>0 || _readers>0;
    [_condition unlock];
    return asking;
}
- (BOOL)repeats {
    [_condition lock];
    const BOOL repeats=!_here && _patience<1000;
    [_condition unlock];
    return repeats;
}
- (double)silent {
    [_condition lock];
    const double silent=_readers ? CFAbsoluteTimeGetCurrent()-MAX(self.heard,_since) : 0;
    [_condition unlock];
    return silent;
}
- (void)renew:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if (_here || url.isFileURL) return;
    [_condition lock];
    if (!_closed && !_whole) {
        if (!_before) { _before=_url; _headersBefore=_headers; }
        _url=url;
        _headers=[headers copy];
        _patience=patienceWith(url);
        _direct=nil;
        _turn++;
        // Whoever waits asks there at once.
        for (SMPVRangeLine *line in _lines.allValues) line->job->pushed=0;
        [_condition broadcast];
    }
    [_condition unlock];
}

// The next three are called with the lock held. Notes that something came.
- (void)came:(uint64_t)bytes {
    const CFTimeInterval now=CFAbsoluteTimeGetCurrent();
    if (_readers) _longest=MAX(_longest,now-MAX(self.heard,_since));
    self.heard=now;
    [self turnTo:(long)now];
    _bytes[_second%30]+=bytes;
}
- (void)turnTo:(long)second {
    if (second-_second>=30) memset(_bytes,0,sizeof _bytes);
    else while (_second<second) _bytes[++_second%30]=0;
    _second=MAX(_second,second);
}
- (void)enters:(int)change {
    if (!_readers && change>0) _since=CFAbsoluteTimeGetCurrent();
    _readers+=change;
}
- (void)explain:(void (^)(NSString *))done {
    [_condition lock];
    NSMutableArray<NSURLSessionTask *> *tasks=[NSMutableArray array];
    for (SMPVRangeLine *line in _lines.allValues) if (line->task) [tasks addObject:line->task];
    [_condition unlock];
    for (NSURLSessionTask *task in tasks) [task cancel];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,(int64_t)(.4*NSEC_PER_SEC)),dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        [self->_condition lock];
        NSMutableArray<NSString *> *all=[NSMutableArray array];
        for (NSString *end in [self->_ends.allObjects sortedArrayUsingSelector:@selector(compare:)])
            [all addObject:[NSString stringWithFormat:@"%lu %@",(unsigned long)[self->_ends countForObject:end],end]];
        [self->_condition unlock];
        done([all componentsJoinedByString:@", "]);
    });
}
#ifndef GNUSTEP      // which measures nothing
// Comes before the end of each request, also of one that was cancelled.
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didFinishCollectingMetrics:(NSURLSessionTaskMetrics *)metrics {
    NSURLSessionTaskTransactionMetrics *last=metrics.transactionMetrics.lastObject;
    NSHTTPURLResponse *http=[last.response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)last.response : nil;
    if (last.responseStartDate && http.statusCode>=200 && http.statusCode<300) return;
    NSString *end=http ? [NSString stringWithFormat:@"refused with %ld",(long)http.statusCode] :
        last.requestEndDate ? @"asked without an answer" :
        last.secureConnectionStartDate && !last.secureConnectionEndDate ? @"stuck in the handshake" :
        last.connectStartDate && !last.connectEndDate ? @"stuck while connecting" :
        last.domainLookupStartDate && !last.domainLookupEndDate ? @"stuck while looking up the server" : @"never sent";
    if (metrics.redirectCount) end=[end stringByAppendingString:@" after a redirect"];
    [_condition lock];
    if (!_ends) _ends=[NSCountedSet set];
    [_ends addObject:end];
    [_condition unlock];
}
#endif
- (NSString *)account {
    [_condition lock];
    const CFTimeInterval now=CFAbsoluteTimeGetCurrent();
    if (_readers) _longest=MAX(_longest,now-MAX(self.heard,_since));
    [self turnTo:(long)now];
    uint64_t all=0;
    for (const uint64_t one : _bytes) all+=one;
    NSString *said=[NSString stringWithFormat:@"%.1f MB in the last 30 s, silent for up to %.1f s, asked again %d times",all/1e6,_longest,_again];
    _longest=0; _again=0;
    _since=now;
    [_condition unlock];
    return said;
}

- (NSData *)read:(uint64_t)offset count:(uint64_t)count while:(BOOL (^)(void))wanted { return [self read:offset count:count arrived:nil while:wanted]; }
- (NSData *)read:(uint64_t)offset count:(uint64_t)count arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted {
    [_condition lock];
    [self enters:1];
    [_condition unlock];
    NSData *data=[self take:offset count:count arrived:arrived while:wanted];
    [_condition lock];
    [self enters:-1];
    [_condition unlock];
    return data;
}
- (NSData *)take:(uint64_t)offset count:(uint64_t)count arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted {
    if (self.length) {
        if (offset>=self.length) return nil;
        count=MIN(count,self.length-offset);
    }
    if (!count) return nil;
    if (_here) {
        NSFileHandle *file=[NSFileHandle fileHandleForReadingFromURL:_url error:nil];
        NSData *data=[file seekToOffset:offset error:nil] ? [file readDataUpToLength:(NSUInteger)count error:nil] : nil;
        [file closeFile];
        if (data.length!=count) self.failure=@"The file could not be read";
        return data.length==count ? data : nil;
    }
    [_condition lock];
    const BOOL comes=_whole!=nil;
    [_condition unlock];
    if (comes) return [self wait:offset count:count arrived:arrived while:wanted];
    NSMutableData *result=[NSMutableData dataWithCapacity:(NSUInteger)count];
    double patience=arrived ? 12 : 0;            // no longer than Apple's player is given to go on
    const CFTimeInterval asked=CFAbsoluteTimeGetCurrent();
    for (int attempt=0;attempt<4;attempt++) {
        [_condition lock];
        if (_closed) { [_condition unlock]; return nil; }
        const uint64_t from=offset+result.length;
        // Some of it may have been fetched ahead, or be about to come.
        SMPVRangeJob *ahead=[self ahead:from], *job=ahead ?: [SMPVRangeJob new];
        const BOOL kept=ahead!=nil;
        if (!kept) {
            job->offset=from;
            job->count=count-result.length;
            [self start:job];
        }
        const uint64_t before=result.length;
        uint64_t used=from-job->offset;      // how far into what the job has
        BOOL keep=YES, beaten=NO, passes=NO;
        while (true) {
            const uint64_t have=MIN((uint64_t)job->data.length,used+count-result.length);
            const BOOL more=have>used;
            if (more) {
                [result appendBytes:(const char *)job->data.bytes+used length:(NSUInteger)(have-used)];
                used=have;
                // Nobody else reads it, and a piece can be large.
                if (!kept) { job->offset+=used; job->count-=used; job->data.length=0; used=0; }
            }
            // Others have asked for the same by then, see push:.
            const double silence=!kept ? _patience : _patience/3;
            if (result.length>=count || used>=job->count || job->done || _closed || CFAbsoluteTimeGetCurrent()-job->heard>silence) break;
            [_condition unlock];
            if (more && arrived) arrived(result);
            keep=!wanted || wanted();
            [_condition lock];
            if (!keep) break;
            beaten=!kept && !job->data.length && result.length==before && [self ahead:from]==_end && _end;
            if (beaten) break;
            // Where it hangs before it has come this far, the rest of the way isn't asked for again, only what is wanted.
            if ((passes=job->status && job->data.length<used && [self canPush:job] && CFAbsoluteTimeGetCurrent()-job->heard>=[self calm:job])) break;
            if (job->data.length<=used) [self push:job];
            if (!job->done && job->data.length<=used+(256<<10)) [_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
        }
        const BOOL closed=_closed;
        if (kept) {
            if (job->status==206 && job->url && job->turn==_turn && !_direct) _direct=job->url;
            // Once all of it is used, or no more comes, it only takes up memory.
            if (used>=job->count || (keep && result.length<count)) [self drop:job];
            if (passes) {
                [_session finishTasksAndInvalidate];
                _session=[self connect];
            }
        } else {
            [self endAll:job];
            if (!beaten) _direct=job->status==206 && job->turn==_turn ? job->url : nil;
        }
        [_condition unlock];
        // The first answer says how long the file is, and a small one can end before that.
        if (self.length>offset) count=MIN(count,self.length-offset);
        if (result.length>=count) return result;
        // The last of what was fetched ahead may be all that was missing, and asking for more takes another answer.
        if (!closed && keep && arrived && result.length>before) {
            arrived(result);
            keep=!wanted || wanted();
        }
        if (closed || !keep) return nil;
        [_condition lock];
        const BOOL whole=!_closed && !self.playlist && (_whole || (job->unsupported && [self fetchWhole:job->total]));
        [_condition unlock];
        if (whole) return [self wait:offset count:count arrived:arrived while:wanted];
        if (job->unsupported && !job->total) self.endless=YES;
        if (job->unsupported) { self.failure=@"This server does not support seeking"; return nil; }
        if (result.length>before) attempt=0;
        else if (kept || beaten) attempt--;
        else if ((job->status==429 || job->status==503) && patience>0) {
            // Asking again at once would only make it take longer.
            const double pause=MIN(patience,job->pause>0 ? job->pause : 2);
            patience-=pause;
            attempt--;
            for (const CFTimeInterval until=CFAbsoluteTimeGetCurrent()+pause;CFAbsoluteTimeGetCurrent()<until;[NSThread sleepForTimeInterval:.1])
                if (_closed || (wanted && !wanted())) return nil;
        }
        else {
            // Without any answer it is the network. That can be gone for a few seconds, and a film that has come this far plays on meanwhile.
            if (attempt==3 && !job->status && arrived && self.heard>0 && CFAbsoluteTimeGetCurrent()-MAX(asked,self.heard)<20) attempt--;
            for (const CFTimeInterval until=CFAbsoluteTimeGetCurrent()+.3*(attempt+1);CFAbsoluteTimeGetCurrent()<until;[NSThread sleepForTimeInterval:.1])
                if (_closed || (wanted && !wanted())) return nil;
        }
    }
    self.failure=@"The stream stopped responding";
    self.lost=CFAbsoluteTimeGetCurrent();
    return nil;
}

- (void)URLSession:(NSURLSession *)session didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
 completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition,NSURLCredential *))completion {
    NSURLProtectionSpace *space=challenge.protectionSpace;
    if (self.trusts && [space.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust] && space.serverTrust)
        completion(NSURLSessionAuthChallengeUseCredential,[NSURLCredential credentialForTrust:space.serverTrust]);
    else completion(NSURLSessionAuthChallengePerformDefaultHandling,nil);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition))handler {
    NSHTTPURLResponse *http=[response isKindOfClass:NSHTTPURLResponse.class] ? (NSHTTPURLResponse *)response : nil;
    [_condition lock];
    SMPVRangeLine *line=_lines[numberOf(task)];
    SMPVRangeJob *job=line ? line->job : nil;
    BOOL valid=task==_whole && http.statusCode==200;
    if (job) {
        if (http.statusCode==429 || http.statusCode==503) self.crowded=YES;
        const CFTimeInterval now=CFAbsoluteTimeGetCurrent();
        unsigned long long first=0,last=0,total=0;
        NSString *range=[http valueForHTTPHeaderField:@"Content-Range"];
        const BOOL right=http.statusCode==206 && range && sscanf(range.UTF8String,"bytes %llu-%llu/%llu",&first,&last,&total)>=2 && (first==line->at || (job==_end && !job->count && last>=first));
        if (_before && line->turn==_turn) {
            if (!right || (self.length && total!=self.length)) {
                // The new address leads to something else, or nowhere. So nothing that was sent there counts.
                _url=_before; _headers=_headersBefore; _direct=nil;
                _patience=patienceWith(_url);
                _before=nil; _headersBefore=nil;
                for (SMPVRangeLine *other in _lines.allValues) if (other->turn==_turn) {
                    [self end:other];
                    if (!other->job->lines.count) other->job->done=YES;
                }
                _turn++;
                [_condition broadcast];
                [_condition unlock];
                handler(NSURLSessionResponseCancel);
                return;
            }
            _before=nil; _headersBefore=nil;
        }
        const BOOL alone=job->lines.count<2;
        if (right || alone || (http.statusCode>=200 && http.statusCode<300)) {
            job->status=http.statusCode;
            job->pause=[http valueForHTTPHeaderField:@"Retry-After"].doubleValue;       // 0 for one that names a time of day
            job->url=response.URL;
            job->turn=line->turn;
        } else {
            // Another one may still be answered. Nobody waits for this one.
            if (http.statusCode==429 || http.statusCode==503) job->crowded=YES;
            [self end:line];
            [_condition unlock];
            handler(NSURLSessionResponseCancel);
            return;
        }
        job->heard=now;
        if (right) {
            valid=YES;
            line->url=response.URL;
            const double took=now-line->sent;
            if (job!=_end) {
                if (!self.answer) self.answer=now-job->began;
                if ([response.URL isEqual:line->from]) _usual=_usual>0 ? _usual*.7+took*.3 : took;
            }
            if (total) self.length=total;
            if (job==_end) { job->offset=first; job->count=last-first+1; }
            else if (total) {
                [self fetchEnd:response.URL length:total];
                [self fetchExpected:response.URL length:total];
            }
        } else if (job==_end) [self drop:job];           // it can't do that, or not while it sends the start
        else if (http.statusCode>=200 && http.statusCode<300) {
            job->unsupported=YES;
            job->total=(uint64_t)MAX(0,http.expectedContentLength);
            for (SMPVRangeLine *other in job->lines.copy) if (other!=line) [self end:other];
        }
        // Those are often made on the spot, by servers that only hand out all of one.
        if (http.statusCode>=200 && http.statusCode<300 && ([http.MIMEType.lowercaseString containsString:@"mpegurl"] ||
            [@[@"m3u8",@"m3u"] containsObject:_url.pathExtension.lowercaseString])) self.playlist=YES;
        if ([http.MIMEType.lowercaseString containsString:@"dash+xml"]) self.list=YES;
    }
    [_condition unlock];
    handler(valid ? NSURLSessionResponseAllow : NSURLSessionResponseCancel);
}

// Sign-in details stay with the site they were given for.
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task willPerformHTTPRedirection:(NSHTTPURLResponse *)response
        newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))handler {
    NSMutableURLRequest *next=[request mutableCopy];
    [_condition lock];
    NSDictionary<NSString *,NSString *> *headers=_headers;
    NSURL *start=_url;
    [_condition unlock];
    for (NSString *name in headers)
        if (carriesHeader(name)) [next setValue:!privateHeader(name) || sameOrigin(next.URL,start) ? headers[name] : nil forHTTPHeaderField:name];
    handler(next);
    // Now it is known where the film is, and the first answer from there is still to come.
    [_condition lock];
    if (SMPVRangeLine *line=_lines[numberOf(task)]; line && line->job!=_end) {
        [self fetchEnd:next.URL length:0];
        [self fetchExpected:next.URL length:0];
    }
    [_condition unlock];
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    [_condition lock];
    SMPVRangeLine *line=_lines[numberOf(task)];
    SMPVRangeJob *job=line ? line->job : nil;
    if (task==_whole && !_closed && _disk>=0) {
        [self came:data.length];
        if (pwrite(_disk,data.bytes,data.length,(off_t)_come)==(ssize_t)data.length) _come+=data.length;
        else [_whole cancel];                // the disk is full
        [_condition broadcast];
    }
    if (job) {
        [self wins:line];
        [self came:data.length];
        job->heard=self.heard;
        const BOOL first=job->offset+job->data.length==line->at;
        uint64_t room=job->count-job->data.length;
        [job->data appendData:data.length>room ? [data subdataWithRange:NSMakeRange(0,(NSUInteger)room)] : data];
        if (job->data.length>=job->count) job->done=line->whole=YES;
        // Whoever waits looks again ten times a second anyway. That is late for the first of it, and for a film that comes fast.
        if (first || job->done || job==_kept || job==_end || job->data.length>=64<<10) [_condition broadcast];
    }
    [_condition unlock];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    [_condition lock];
    if (SMPVRangeLine *line=_lines[numberOf(task)]) {
        [self end:line];
        // Another one may still bring it.
        if (!line->job->lines.count) line->job->done=YES;
    }
    [_condition broadcast];
    [_condition unlock];
}

- (void)URLSession:(NSURLSession *)session didBecomeInvalidWithError:(NSError *)error {
    [_condition lock];
    [_sessions removeObjectIdenticalTo:session];
    [_condition unlock];
}

- (void)close {
    [_condition lock];
    _closed=YES;
    _kept=_end=nil;
    for (SMPVRangeLine *line in _lines.allValues) line->job->lines=nil;
    [_lines removeAllObjects];
    NSArray<NSURLSession *> *sessions=_sessions.copy;
    [_sessions removeAllObjects];
    if (_disk>=0) close(_disk);
    _disk=-1;
    [_condition broadcast];
    [_condition unlock];
    for (NSURLSession *session in sessions) [session invalidateAndCancel];
}
@end
