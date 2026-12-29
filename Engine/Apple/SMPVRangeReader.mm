#import "SMPVRangeReader.h"
#include <algorithm>
#include <fcntl.h>
#include <unistd.h>

@interface SMPVRangeJob : NSObject {
@public
    NSMutableData *data;
    uint64_t offset, count;
    NSInteger status;
    double pause;               // seconds that the server asks us to stay away
    NSURL *url;
    BOOL done, unsupported;
    uint64_t total;                          // what a server says that only hands out all of it
    CFTimeInterval heard, began;             // when something last came, and the first of it
}
@end
@implementation SMPVRangeJob @end

@interface SMPVRangeReader ()
@property(atomic,readwrite) uint64_t length;
@property(atomic,readwrite) CFTimeInterval lost;
@property(atomic,readwrite) BOOL playlist, list, endless;
@end

@implementation SMPVRangeReader {
    NSURL *_url, *_direct;
    NSDictionary<NSString *,NSString *> *_headers;
    NSURLSession *_session;
    NSCondition *_condition;
    NSMutableDictionary<NSNumber *,SMPVRangeJob *> *_jobs;
    SMPVRangeJob *_kept, *_end;             // what is fetched ahead, and the end of the file
    NSURLSessionDataTask *_keeping, *_ending;
    uint64_t _soon, _soonCount;             // what is expected to be read, until it is asked for
    BOOL _closed;
    double _patience;           // seconds without data before a request counts as lost
    // For a server that only hands out all of it
    NSURLSessionDataTask *_whole;
    int _disk;                  // the file it goes to, which nobody else can see
    uint64_t _come;             // how much of it is there
}

// These belong to the connection, or would change which bytes come back.
static BOOL carriesHeader(NSString *name) {
    return ![@[@"range",@"host",@"connection",@"content-length",@"accept-encoding",@"if-range"] containsObject:name.lowercaseString];
}
static BOOL privateHeader(NSString *name) {
    return [@[@"authorization",@"cookie",@"proxy-authorization"] containsObject:name.lowercaseString];
}
static BOOL sameOrigin(NSURL *a,NSURL *b) {
    return a.host && [a.host caseInsensitiveCompare:b.host ?: @""]==NSOrderedSame && [a.scheme isEqual:b.scheme] && (a.port==b.port || [a.port isEqual:b.port]);
}

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if (!(self=[super init])) return nil;
    _url=url;
    _headers=[headers copy];
    _condition=[NSCondition new];
    _jobs=[NSMutableDictionary dictionary];
    _disk=-1;
    if (url.isFileURL) {
        NSNumber *size=nil;
        [url getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
        self.length=size.unsignedLongLongValue;
    } else {
        NSURLSessionConfiguration *cfg=NSURLSessionConfiguration.ephemeralSessionConfiguration;
        cfg.URLCache=nil;
        cfg.requestCachePolicy=NSURLRequestReloadIgnoringLocalCacheData;
        // PPlay's own torrent server says nothing until somebody sends the piece, and hangs up when it can't go on.
        const BOOL ours=[url.host isEqual:@"127.0.0.1"];
        cfg.timeoutIntervalForRequest=ours ? 3600 : 20;
        _patience=ours ? 3600 : 25;
        cfg.HTTPMaximumConnectionsPerHost=8;
        _session=[NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:nil];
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
- (NSURLSessionDataTask *)start:(SMPVRangeJob *)job { return [self start:job from:_direct ?: _url]; }
- (NSURLSessionDataTask *)start:(SMPVRangeJob *)job from:(NSURL *)place {
    NSMutableURLRequest *request=[self requestTo:place];
    [request setValue:[NSString stringWithFormat:@"bytes=%llu-%llu",job->offset,job->offset+job->count-1] forHTTPHeaderField:@"Range"];
    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    NSURLSessionDataTask *task=[_session dataTaskWithRequest:request];
    _jobs[@(task.taskIdentifier)]=job;
    job->data=[NSMutableData data];
    job->heard=job->began=CFAbsoluteTimeGetCurrent();
    [task resume];
    return task;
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
    if (job==_kept) { [_keeping cancel]; _kept=nil; _keeping=nil; }
    if (job==_end) { [_ending cancel]; _end=nil; _ending=nil; }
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
    _ending=[_session dataTaskWithRequest:request];
    _jobs[@(_ending.taskIdentifier)]=_end;
    [_ending resume];
}
- (void)expect:(uint64_t)offset count:(uint64_t)count {
    [_condition lock];
    _soon=offset; _soonCount=_url.isFileURL ? 0 : count;
    [_condition unlock];
}
// Asks for it from where the film is. length is 0 when nobody has said it yet. Called with the lock held.
- (void)fetchExpected:(NSURL *)place length:(uint64_t)length {
    const uint64_t count=length ? MIN(_soonCount,length>_soon ? length-_soon : 0) : _soonCount;
    if (_closed || _kept || !count) return;
    _soonCount=0;
    _kept=[SMPVRangeJob new];
    _kept->offset=_soon; _kept->count=count;
    _keeping=[self start:_kept from:place];
}
- (void)keep:(uint64_t)offset count:(uint64_t)count {
    if (_url.isFileURL || !count) return;
    [_condition lock];
    _soonCount=0;
    if (!_closed && ![self ahead:offset]) {
        [_keeping cancel];
        _kept=[SMPVRangeJob new];
        _kept->offset=offset; _kept->count=count;
        _keeping=[self start:_kept];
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
    const BOOL asking=_jobs.count>0;
    [_condition unlock];
    return asking;
}

- (NSData *)read:(uint64_t)offset count:(uint64_t)count while:(BOOL (^)(void))wanted { return [self read:offset count:count arrived:nil while:wanted]; }
- (NSData *)read:(uint64_t)offset count:(uint64_t)count arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted {
    if (self.length) {
        if (offset>=self.length) return nil;
        count=MIN(count,self.length-offset);
    }
    if (!count) return nil;
    if (_url.isFileURL) {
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
    for (int attempt=0;attempt<4;attempt++) {
        [_condition lock];
        if (_closed) { [_condition unlock]; return nil; }
        const uint64_t from=offset+result.length;
        // Some of it may have been fetched ahead, or be about to come.
        SMPVRangeJob *ahead=[self ahead:from], *job=ahead ?: [SMPVRangeJob new];
        const BOOL kept=ahead!=nil;
        NSURLSessionDataTask *task=nil;
        if (!kept) {
            job->offset=from;
            job->count=count-result.length;
            task=[self start:job];
        }
        const uint64_t before=result.length;
        uint64_t used=from-job->offset;      // how far into what the job has
        BOOL keep=YES, beaten=NO;
        while (true) {
            const uint64_t have=MIN((uint64_t)job->data.length,used+count-result.length);
            const BOOL more=have>used;
            if (more) {
                [result appendBytes:(const char *)job->data.bytes+used length:(NSUInteger)(have-used)];
                used=have;
                // Nobody else reads it, and a piece can be large.
                if (!kept) { job->offset+=used; job->count-=used; job->data.length=0; used=0; }
            }
            // One that has begun and then stops isn't waited for as long as an answer that is still to come.
            const double silence=!kept ? _patience : job->data.length ? 3 : _patience/3;
            if (result.length>=count || used>=job->count || job->done || _closed || CFAbsoluteTimeGetCurrent()-job->heard>silence) break;
            [_condition unlock];
            if (more && arrived) arrived(result);
            keep=!wanted || wanted();
            [_condition lock];
            if (!keep) break;
            beaten=!kept && !job->data.length && result.length==before && [self ahead:from]==_end && _end;
            if (beaten) break;
            if (!job->done && job->data.length<=used+(256<<10)) [_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
        }
        const BOOL closed=_closed;
        if (kept) {
            if (job->status==206 && job->url && !_direct) _direct=job->url;
            // Once all of it is used, or no more comes, it only takes up memory.
            if (used>=job->count || (keep && result.length<count)) [self drop:job];
        } else {
            [_jobs removeObjectForKey:@(task.taskIdentifier)];
            if (!beaten) _direct=job->status==206 ? job->url : nil;
        }
        [_condition unlock];
        [task cancel];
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
        else [NSThread sleepForTimeInterval:.3*(attempt+1)];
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
    SMPVRangeJob *job=_jobs[@(task.taskIdentifier)];
    BOOL valid=task==_whole && http.statusCode==200;
    if (job) {
        job->status=http.statusCode;
        job->pause=[http valueForHTTPHeaderField:@"Retry-After"].doubleValue;       // 0 for one that names a time of day
        job->url=response.URL;
        job->heard=CFAbsoluteTimeGetCurrent();
        unsigned long long first=0,last=0,total=0;
        NSString *range=[http valueForHTTPHeaderField:@"Content-Range"];
        if (http.statusCode==206 && range && sscanf(range.UTF8String,"bytes %llu-%llu/%llu",&first,&last,&total)>=2 && (first==job->offset || (job==_end && !job->count && last>=first))) {
            valid=YES;
            if (total) self.length=total;
            if (job==_end) { job->offset=first; job->count=last-first+1; }
            else if (total) {
                [self fetchEnd:response.URL length:total];
                [self fetchExpected:response.URL length:total];
            }
        } else if (job==_end) [self drop:job];           // it can't do that, or not while it sends the start
        else if (http.statusCode>=200 && http.statusCode<300) { job->unsupported=YES; job->total=(uint64_t)MAX(0,http.expectedContentLength); }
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
    for (NSString *name in _headers)
        if (carriesHeader(name)) [next setValue:!privateHeader(name) || sameOrigin(next.URL,_url) ? _headers[name] : nil forHTTPHeaderField:name];
    handler(next);
    // Now it is known where the film is, and the first answer from there is still to come.
    [_condition lock];
    if (SMPVRangeJob *job=_jobs[@(task.taskIdentifier)]; job && job!=_end) {
        [self fetchEnd:next.URL length:0];
        [self fetchExpected:next.URL length:0];
    }
    [_condition unlock];
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    [_condition lock];
    SMPVRangeJob *job=_jobs[@(task.taskIdentifier)];
    if (task==_whole && !_closed && _disk>=0) {
        self.heard=CFAbsoluteTimeGetCurrent();
        if (pwrite(_disk,data.bytes,data.length,(off_t)_come)==(ssize_t)data.length) _come+=data.length;
        else [_whole cancel];                // the disk is full
        [_condition broadcast];
    }
    if (job) {
        self.heard=job->heard=CFAbsoluteTimeGetCurrent();
        uint64_t room=job->count-job->data.length;
        [job->data appendData:data.length>room ? [data subdataWithRange:NSMakeRange(0,(NSUInteger)room)] : data];
        if (job->data.length>=job->count) job->done=YES;
        if (job->done || job==_kept || job==_end) [_condition broadcast];
    }
    [_condition unlock];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    [_condition lock];
    SMPVRangeJob *job=_jobs[@(task.taskIdentifier)];
    if (job) job->done=YES;
    [_jobs removeObjectForKey:@(task.taskIdentifier)];
    [_condition broadcast];
    [_condition unlock];
}

- (void)close {
    [_condition lock];
    _closed=YES;
    _kept=_end=nil; _keeping=_ending=nil;
    if (_disk>=0) close(_disk);
    _disk=-1;
    [_condition broadcast];
    [_condition unlock];
    [_session invalidateAndCancel];
}
@end
