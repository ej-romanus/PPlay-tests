#import "SMPVRemux.h"
#import "PPRemux.h"
#import "PictureWords.h"
#import "PPParts.h"
#import <CoreMedia/CoreMedia.h>
#import <VideoToolbox/VideoToolbox.h>
#include "Matroska.h"
#include "Mp4Lines.h"
#include "Mp4Probe.h"
#include "FilmSource.h"
#include "Redraw.h"
#include "DolbyConvert.h"
#include "DolbyStore.h"
#include "SoundConvert.h"
#include <arpa/inet.h>
#include <atomic>
#include <fcntl.h>
#include <map>
#include <memory>
#include <netinet/in.h>
#include <poll.h>
#include <set>
#include <sys/socket.h>
#include <unistd.h>
#include <zlib.h>
#include <CommonCrypto/CommonDigest.h>
#include "Places.h"

// Blocking byte-range reads. The delegate form lets a server that ignores Range be
// cancelled at the headers instead of downloading a whole film into memory.
@interface SMPVRangeReader : NSObject <NSURLSessionDataDelegate>
@property(atomic,readonly) uint64_t length;
@property(atomic,readonly,copy) NSString *failure;
@property(atomic,readonly) CFTimeInterval heard;     // when something last arrived
@property(atomic,readonly) CFTimeInterval lost;      // when it last gave up on the connection
@property(atomic,readonly) BOOL playlist;            // the server says that it is one, for AVPlayer
// Some servers only hand out all of a file, from the start. It goes to the disk then, and is read from there. What is far
// from having arrived isn't waited for, unless this is set.
@property(atomic) BOOL waits;
@property(atomic) BOOL trusts;                       // reads even from a server that can't prove who it is
@property(atomic,readonly) BOOL list;                // or that it is DASH's
@property(atomic,readonly) BOOL endless;             // it comes from the start only too, and nobody says how long it is
@property(atomic,readonly) BOOL straight;            // that is how it comes, so there is no looking ahead
- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers;
- (NSData *)read:(uint64_t)offset count:(uint64_t)count while:(BOOL (^)(void))wanted;
/// arrived is called with everything so far, a few times a second. This one waits when a busy server asks for a pause.
- (NSData *)read:(uint64_t)offset count:(uint64_t)count arrived:(void (^)(NSData *))arrived while:(BOOL (^)(void))wanted;
/// Starts fetching a part that will be read soon. Reads of it then take what has arrived, and wait for the rest.
- (void)keep:(uint64_t)offset count:(uint64_t)count;
/// Fetches the end of the file as soon as the server gives its first sign, for the index that most films have there. A server can
/// take more than a second to answer each request, and it would only be asked once the start has been read.
@property(atomic) BOOL wantsEnd;
- (void)forgetEnd;
/// The same for the part that is probably read after the start and the index. See Places.h.
- (void)expect:(uint64_t)offset count:(uint64_t)count;
/// Stops fetching the part that starts there. It won't be read after all.
- (void)forget:(uint64_t)offset;
/// The same if somebody reads far away from it instead.
- (void)leave:(uint64_t)offset;
@property(atomic,readonly) BOOL asking;              // an answer is still to come, or on its way
- (void)close;
@end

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
@property(atomic,readwrite,copy) NSString *failure;
@property(atomic,readwrite) CFTimeInterval heard, lost;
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

// One playlist entry, starting at a keyframe. The index leaves some out. A loose piece stands for a stretch without any. It starts
// at its time, but its pictures have to be read from the last keyframe before that, and mkv::fit hides those that come too early.
struct Piece { double start,length; mkv::Cue cue; bool loose; };

static NSData *Wrapped(mkv::Bytes &&b) {
    if (b.empty()) return NSData.data;
    auto *owned=new mkv::Bytes(std::move(b));
    return [[NSData alloc] initWithBytesNoCopy:&(*owned)[0] length:owned->size() deallocator:^(void *,NSUInteger){ delete owned; }];
}

@interface SMPVPiece : NSObject {
@public
    // Parts to send in order: the picture with the chosen sound, then every sound on its own. More come until ended.
    std::vector<std::vector<NSData *>> lanes;
    BOOL ended, failed;
    BOOL blind;                      // the picture has made room for others
    NSArray<NSData *> *captions;     // WebVTT
    NSUInteger bytes;
    // Sound to convert waits here until the player asks for it. Usually only one track is.
    std::vector<std::vector<sound::Packet>> packets;
    std::vector<mkv::Bytes> sound;
    std::vector<NSData *> converted;
    std::vector<bool> joined;        // whether it follows on from the piece before
}
@end
@implementation SMPVPiece @end

// Everything in the subtitle tracks for one piece, pictures too.
@interface SMPVLines : NSObject {
@public
    std::vector<std::vector<sound::Packet>> packets;   // by track, in ticks
    std::vector<std::vector<int64_t>> durations;       // milliseconds, or -1
    mkv::Bytes data;
}
@end
@implementation SMPVLines @end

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

@interface SMPVRemux ()
@property(atomic,readwrite) NSInteger dolbyProfile;
@property(atomic,readwrite) BOOL matroska, live, interrupted, convertsDolby, raised;
@property(atomic,readwrite,copy) NSArray<PPRemuxTrack *> *audioTracks, *subtitleTracks;
@property(atomic,readwrite,copy) NSString *codecs, *made;
@end

// A version of an audio track with sound options. There are two of each kind, because the player holds on to what it
// has of the one it plays. A change goes into the other.
struct Slot {
    size_t source;                   // which of the file's own
    bool pair;                       // mixed down to stereo
    shape::Look look;
    double delay=0;
    bool filled=false;
    unsigned turn=0;                 // which use of it this is
    uint64_t used=0;                 // the lowest was used longest ago
};

static const uint64_t kLargestPiece=240ull<<20, kLargestEnd=16u<<20, kLargestStill=8u<<20, kLargestRest=48u<<20;
static const NSUInteger kCacheBytes=64u<<20, kLineBytes=48u<<20, kWarmBytes=48u<<20;
static const double kLongestPiece=60, kLongestLoose=12;
static const uint64_t kLargestLook=48ull<<20;

// What the video itself says about its colours. The file's own label is often missing and sometimes wrong,
// and Apple's player refuses HDR it wasn't told about.
static void readColour(mkv::Track &t) {
    const auto *c=(const uint8_t *)t.priv.data();
    const size_t n=t.priv.size();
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

// A subtitle file. Its lines are read when the first of them is wanted.
struct Offered {
    struct Line { double from,to; std::string text; };
    NSURL *file;
    std::string name, language;
    bool read=false;
    CFTimeInterval tried=-1e9;               // when it last didn't come
    std::vector<Line> lines;                 // as they are styled
    bool spare=false;                        // its file is the one in `lent`
};

@implementation SMPVRemux {
    SMPVRangeReader *_reader;
    NSURL *_url;
    NSDictionary<NSString *,NSString *> *_headers;
    PPParts *_parts;                         // for what comes in parts
    std::unique_ptr<film::Source> _source;   // reads what isn't an MKV
    dispatch_queue_t _work;                  // inspection, then the index, then opening
    BOOL _inspected, _indexed;               // these five are only used on _work
    NSString *_problem;
    NSData *_cues, *_chapters;
    uint64_t _cuesAt, _chaptersAt, _media;   // the index, the chapters, and the first thing after the track list
    std::vector<mkv::Track> _sounds;         // every audio track, in file order
    uint64_t _moov;                          // an MP4's header
    double _start;
    uint64_t _segment, _end;                 // Matroska segment payload
    double _scale, _duration;                // nanoseconds per tick, seconds
    mkv::Track _video, _marks;               // the second as the file has it, for telling keyframes
    BOOL _drawsAgain;                        // the pictures have to be decoded and stored again. `_redraws` would be the property, which the app sets later
    std::shared_ptr<const film::Redraw> _redraw;
    std::atomic<double> _drew;               // when some of it was last stored again
    std::atomic<int> _voicing;               // how many pieces of sound are being converted right now
    // The end of the last pieces that were, from their last keyframe on. Guarded by _condition.
    std::map<size_t,std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>>> _ends;
    playback::Film _film;
    std::string _strip;                      // for the converter, with _nalLength
    unsigned _nalLength;
    std::vector<mkv::Track> _audio;          // playable tracks only, then their versions with sound options
    size_t _own;                             // how many of those are the file's own
    std::vector<mkv::Track> _shapes;         // how each of _sounds is stored again, or no entry if it can't be
    std::vector<Slot> _slots;                // from _audio[_own] on
    // These four are guarded by _condition.
    shape::Look _look;
    double _late;
    uint64_t _uses;
    std::map<size_t,std::shared_ptr<const shape::Shaper>> _known;     // how loud each track was found to be
    BOOL _travels;                           // the chosen sound is stored with the picture
    std::vector<mkv::Track> _captions;       // what Apple's player can show: text, and pictures that can be read
    NSMutableDictionary<NSNumber *,PictureWords *> *_words;     // by place in _captions
    std::vector<int> _captionOptions;        // file order to _captions, or -1
    std::vector<Offered> _offered;           // subtitle files, after _captions
    int _chosen;                             // index into _audio, or -1
    std::vector<Piece> _pieces;
    // For finding loose pieces, guarded by _condition: where clusters are, by tick, and where to read a piece from, once that is known
    std::map<int64_t,uint64_t> _places;
    std::map<size_t,uint64_t> _edges;
    double _apart;                           // about how many seconds lie between keyframes. Most films have one every few seconds
    // What of the last loose piece belongs to the next, and where in the file that is. Guarded like that too, as is the third
    NSData *_rest;
    uint64_t _restAt;
    std::shared_ptr<const std::vector<std::pair<mkv::Bytes,int64_t>>> _still;    // the latest from a keyframe on, for a piece without pictures
    std::string _token, _master;
    uint16_t _port;
    std::atomic<bool> _closed;
    NSCondition *_condition;
    NSMutableDictionary<NSNumber *,SMPVPiece *> *_cache;
    NSMutableArray<NSNumber *> *_recent;
    std::map<size_t,int> _waiting;           // connections interested in each piece
    NSMutableDictionary<NSNumber *,SMPVPiece *> *_making;     // still arriving
    dispatch_queue_t _makers;
    NSMutableIndexSet *_clients;
    size_t _latest;                          // last piece the player asked for
    std::map<std::pair<size_t,size_t>,std::shared_ptr<sound::Tail>> _tails;   // by track and piece
    std::map<std::pair<size_t,size_t>,int> _converting;
    std::set<std::pair<size_t,size_t>> _heard;                  // what was listened to for voices
    std::vector<mkv::Track> _lines;          // every subtitle track, in file order
    NSMutableDictionary<NSNumber *,SMPVLines *> *_said;   // by piece
    std::map<std::pair<size_t,size_t>,lines::Reader> _read;     // of a track, before a piece
    SMPVLines *_ahead;                       // what is known of the whole film from the start
    std::map<size_t,std::vector<Offered::Line>> _aheadText;     // the same by place in _captions, as WebVTT
    uint64_t _attached;                      // where the fonts are, or 0
    mkv::Track _second;                      // Dolby Vision's second layer where it has a track of its own, or number 0
    std::shared_ptr<dolby::Store> _layer;    // that layer from either place, if somebody draws it
}

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if ((self=[super init])) {
        _url=url; _headers=[headers copy];
        _reader=[[SMPVRangeReader alloc] initWithURL:url headers:headers];
        _work=dispatch_queue_create("remux.open",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INITIATED,0));
        _captionRate=1; _chosen=-1; _closed=false; _scale=1e6;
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
            @autoreleasepool { [self listenForHeight]; }
            wanted=self->_film.raised;
        }
        dispatch_async(dispatch_get_main_queue(),^{ completion(wanted); });
        if (self.matroska && wanted) [self indexOnQueue];
    });
}
- (playback::Film)film { return _film; }
- (double)framesPerSecond { return _video.defaultDuration ? 1e9/_video.defaultDuration : 0; }
- (double)megabits { return _duration>60 ? _reader.length*8/_duration/1e6 : 0; }

- (void)openAudio:(NSInteger)audioIndex startAt:(double)seconds completion:(void (^)(NSURL *,NSString *))completion {
    dispatch_async(_work,^{
        [self indexOnQueue];
        self->_start=seconds;
        NSString *reason=self->_problem ?: [self chooseAudio:audioIndex] ?: [self listen];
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
- (BOOL)answered { return _reader.heard>0; }
- (BOOL)cutOff { return (_reader.lost>_reader.heard && !_reader.asking) || (self.live && _source->there().lost); }


- (NSInteger)audioOptionForIndex:(NSInteger)index {
    const NSInteger own=[self ownIndex:index];
    if (own<0) return -1;
    [_condition lock];
    const NSInteger option=(size_t)own<_own ? (NSInteger)[self versionOf:(size_t)own] : own;
    [_condition unlock];
    return option;
}
- (NSInteger)subtitleOptionForIndex:(NSInteger)index {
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

#pragma mark - Matroska

// Reads one element at an absolute offset. Returns its payload, or the start of it when it is too large and cut is on.
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset { return [self element:wanted at:offset cut:NO]; }
- (NSData *)element:(uint32_t)wanted at:(uint64_t)offset cut:(BOOL)cut {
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

// p is the start of its header.
- (void)learnMP4:(const uint8_t *)p size:(size_t)n {
    _film=mp4::film(p,n);
    self.dolbyProfile=mp4::dolbyProfile(p,n);
    if (_film.known() || mp4::u32(p)<=n) return;
    // Hours of sound stored first take up more than was read.
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    [self tracksOfMP4:^BOOL(const uint8_t *track,size_t size) {
        const playback::Film film=mp4::film(track,size);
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
            const std::string cue=mkv::cue(_lines[i],line.text,from,to-from);
            if (_captionOptions[i]>=0 && !cue.empty()) _aheadText[(size_t)_captionOptions[i]].push_back({from,to,cue});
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
        // For the last hundred films, a few kilobytes each
        NSArray<NSURL *> *all=[files contentsOfDirectoryAtURL:Places() includingPropertiesForKeys:@[NSURLContentModificationDateKey] options:0 error:nil];
        if (all.count<=100) return;
        NSDate *(^when)(NSURL *)=^NSDate *(NSURL *one) {
            NSDate *date=nil;
            [one getResourceValue:&date forKey:NSURLContentModificationDateKey error:nil];
            return date ?: NSDate.distantPast;
        };
        all=[all sortedArrayUsingComparator:^NSComparisonResult(NSURL *a,NSURL *b) { return [when(a) compare:when(b)]; }];
        for (NSURL *old in [all subarrayWithRange:NSMakeRange(0,all.count-80)]) [files removeItemAtURL:old error:nil];
    });
}

- (NSString *)readTracks {
    if ([self comesInParts]) return [self readParts:YES];
    // What plays from the start comes right after that, so it goes on arriving while the index is fetched.
    if (self.warms && self.near<1) [_reader keep:0 count:kWarmBytes];
    else if (self.warms) {
        uint64_t from=0, size=0;
        if (NSData *kept=[NSData dataWithContentsOfURL:[self placesFile]]; places::find(std::string((const char *)kept.bytes,kept.length),self.near,from,size))
            [_reader expect:from count:MIN(size,kWarmBytes)];
    }
    // A torrent's end comes from somebody else than its start, and would only hold that up.
    _reader.wantsEnd=self.warms && ![_url.host isEqual:@"127.0.0.1"];
    NSData *head=[_reader read:0 count:262144 while:nil];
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
    if (_video.packed) return [self readSource];
    return [self settleTracks];
}

- (void)learnTrack:(const mkv::Track &)track {
    mkv::Track t=track;
    mkv::learnStyles(t);
    if (t.type==1 && _video.number && !_second.number && dolby::belongs(t,_video)) _second=t;
    if (t.type==1 && !_video.number) _video=t;
    if (t.type==2) _sounds.push_back(t);
    if (t.type==17) {
        _lines.push_back(t);
        // Pictures are read as text, when somebody asks for them.
        BOOL text=mkv::textSubtitle(t) || ((!t.packed || t.deflated) && [PictureWords reads:@(t.codec.c_str()) in:@(t.language.c_str())]);
        _captionOptions.push_back(text ? (int)_captions.size() : -1);
        if (text) _captions.push_back(t);
    }
}

// Some devices say that they decode AV1 and then have no decoder for it, so one is asked for.
static BOOL HasAV1(const mkv::Track &t) {
    if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1)) return NO;
    if (t.priv.empty()) return YES;             // an MP4, which AVPlayer opens by itself
    NSDictionary *more=@{(id)kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms:@{@"av1C":[NSData dataWithBytes:t.priv.data() length:t.priv.size()]}};
    CMVideoFormatDescriptionRef format=NULL;
    if (CMVideoFormatDescriptionCreate(NULL,kCMVideoCodecType_AV1,(int32_t)t.width,(int32_t)t.height,(__bridge CFDictionaryRef)more,&format)) return NO;
    VTDecompressionSessionRef decoder=NULL;
    const OSStatus missing=VTDecompressionSessionCreate(NULL,format,(__bridge CFDictionaryRef)@{(id)kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder:@YES},NULL,NULL,&decoder);
    if (decoder) { VTDecompressionSessionInvalidate(decoder); CFRelease(decoder); }
    CFRelease(format);
    return !missing;
}

// Whether this device has a decoder for the pictures.
- (BOOL)decodes {
    return playback::appleDecodes(_film,_film.codec==playback::Film::Codec::AV1 && HasAV1(_video));
}

// Once all tracks are there.
- (NSString *)settleTracks {
    const bool found=_video.number!=0;
    auto named=[](const std::vector<mkv::Track> &tracks) {
        NSMutableArray<PPRemuxTrack *> *all=[NSMutableArray array];
        for (auto &t : tracks) [all addObject:[[PPRemuxTrack alloc] initWithName:@(t.name.c_str()) ?: @"" language:@(t.language.c_str()) ?: @"" codec:@(t.codec.c_str()) ?: @""
            usual:t.usual forced:t.forced channels:t.type==2 ? t.channels : 0]];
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
    if (points.empty() || points[0].time*_scale/1e9>1) {
        // The film has to start somewhere.
        mkv::Cue cue{};
        if (![self firstKeyframe:cue]) return _reader.failure ?: @"This MKV has no usable seek index";
        points.insert(points.begin(),cue);
    }
    for (auto &cue : points) {
        double at=cue.time*_scale/1e9;
        if (at>=_duration || _segment+cue.cluster>=_end) continue;
        if (_pieces.empty() ? at>1 : at-_pieces.back().start<2.5) continue;
        if (!_pieces.empty() && cue.cluster<_pieces.back().cue.cluster) continue;
        _pieces.push_back({at,0,cue,false});
    }
    if (_pieces.empty()) return @"This MKV has no usable seek index";
    [self cutGaps];
    return nil;
}

- (NSString *)readIndex {
    NSString *problem=[self findPieces];
    if (problem) return problem;
    [self keepPlaces];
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
        if (self.warms && size>had.length) [_reader keep:first+had.length count:MIN(size-had.length,kWarmBytes)];
        if (had) listen(had);
    }
    NSData *sample=enough ? enough : _source ? [self clusters:sampled arrived:listen while:more peeks:YES] : [_reader read:first count:MIN(most,_end-first) arrived:listen while:more];
    if (!sample) sample=enough;
    if (!sample) return _reader.failure ?: @"The stream could not be read";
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

- (NSString *)chooseAudio:(NSInteger)audioIndex {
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
    for (size_t i=0;i<_own;i++) {
        const mkv::Track &full=_shapes[kept[i]];
        if (full.entry.empty()) continue;
        mkv::Track two=full;
        const bool both=full.outChannels>2 && sound::Probe::describe(two,(int)full.timescale,2,24);
        for (int pair=0;pair<(both ? 2 : 1);pair++) for (int turn=0;turn<2;turn++) {
            _audio.push_back(pair ? two : full);
            _slots.push_back({i,pair!=0});
        }
    }
    // The film can open with the options that are already on.
    const size_t first=_chosen<0 ? 0 : [self versionOf:(size_t)_chosen];
    _travels=_chosen>=0 && first==(size_t)_chosen && !_audio[first].converted;
    if (_chosen>=0) _chosen=(int)first;
    [_condition unlock];
    [self writeMaster];
    return nil;
}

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
    if (!look.any() && !_late) return source;
    size_t best=SIZE_MAX;
    for (size_t i=0;i<_slots.size();i++) {
        Slot &s=_slots[i];
        if (s.source!=source || s.pair!=pair) continue;
        if (s.filled && s.look==look && s.delay==_late) { s.used=++_uses; return _own+i; }
        if (best==SIZE_MAX || s.used<_slots[best].used) best=i;
    }
    if (best==SIZE_MAX) return source;
    Slot &s=_slots[best];
    const size_t track=_own+best;
    s.look=look; s.delay=_late; s.filled=true; s.turn++; s.used=++_uses;
    for (NSDictionary<NSNumber *,SMPVPiece *> *pieces in @[_cache,_making]) for (SMPVPiece *piece in pieces.allValues) {
        piece->bytes-=piece->converted[track].length;
        piece->converted[track]=nil; piece->joined[track]=false;
    }
    for (auto i=_tails.begin();i!=_tails.end();) if (i->first.first==track) i=_tails.erase(i); else ++i;
    return track;
}

- (unsigned)channelsOf:(size_t)source {
    for (size_t i=0;i<_slots.size();i++) if (_slots[i].source==source) return _audio[_own+i].outChannels;
    return 0;
}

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
        ear::Ear ear(rate,shape::places(channels));
        double follows=-1;
        for (auto &packet : next->packets[(size_t)own]) {
            const int32_t *samples=nullptr;
            const int got=source.decode(track.strip+mkv::bytes((const uint8_t *)sound.data()+packet.at,packet.size),&samples);
            if (got<=0) continue;
            // The file rounds its times to milliseconds.
            const double said=(packet.tick*_scale-(double)track.delay)/1e9, lasts=(double)got/rate;
            const double at=follows>=0 && (packet.follows || fabs(said-follows)<.02) ? follows : said;
            ear.hear(samples,(size_t)got,at,lasts,memory,2147483648.);
            follows=at+lasts;
        }
    }
}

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
    while (total>kCacheBytes && _recent.count>1) {
        total-=((SMPVPiece *)_cache[_recent[0]])->bytes;
        [_cache removeObjectForKey:_recent[0]];
        [_recent removeObjectAtIndex:0];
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

// The usual audio track is stored with the video. A converted one isn't, so that only what is heard gets converted.
- (BOOL)soundTravels { return _travels; }

- (BOOL)sendSound:(size_t)track of:(size_t)index while:(BOOL (^)(void))wanted to:(BOOL (^)(NSData *))give {
    if (!_audio[track].converted) return [self send:1+track of:index while:wanted to:give];
    return [self with:index picture:NO do:^BOOL(SMPVPiece *piece) {
        const std::pair<size_t,size_t> here{track,index}, ahead{track,index ? index-1 : SIZE_MAX};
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
        } else delete whole;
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

#pragma mark - Dolby Vision's second layer

- (void)keepSecondLayer { if (!_layer) _layer=std::make_shared<dolby::Store>(NSTemporaryDirectory().fileSystemRepresentation); }
- (std::shared_ptr<dolby::Store>)secondLayer { return _layer && _layer->adds() ? _layer : nullptr; }
- (size_t)pieceAt:(double)seconds {
    size_t i=0;
    while (i+1<_pieces.size() && _pieces[i+1].start<=seconds) i++;
    return i;
}

#pragma mark - Subtitles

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

#pragma mark - Playlists

static std::string quoted(std::string s) {
    s.erase(std::remove_if(s.begin(),s.end(),[](unsigned char c){ return c=='"' || c<32; }),s.end());
    return "\""+s+"\"";
}

- (void)writeMaster {
    NSMutableArray<NSString *> *audioLabels=[NSMutableArray array], *subtitleLabels=[NSMutableArray array];
    auto unique=[](std::string label,NSMutableArray<NSString *> *used) {
        NSString *base=@(label.c_str()) ?: @"Track", *name=base;
        for (int i=2;[used containsObject:name];i++) name=[NSString stringWithFormat:@"%@ %d",base,i];
        [used addObject:name];
        return std::string(name.UTF8String);
    };
    std::string m="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n", codecs=_drawsAgain ? mkv::plainHEVC(_video) : _video.codecString;
    // Open at the resume point instead of loading the beginning first.
    if (!self.live && _start>2 && _start<_duration-2) m+="#EXT-X-START:TIME-OFFSET="+std::to_string(_start)+",PRECISE=YES\n";
    for (size_t i=0;i<_audio.size();i++) {
        const auto &t=_audio[i];
        std::string label=t.name.empty() ? (t.language=="und" ? "Audio" : t.language) : t.name;
        // Names must be unique within a group.
        label=unique(label,audioLabels);
        m+="#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME="+quoted(label)+",LANGUAGE="+quoted(t.language)+
            ",CHANNELS="+quoted(t.channelLabel)+",AUTOSELECT="+(i<_own || (int)i==_chosen ? "YES" : "NO")+",DEFAULT="+((int)i==_chosen ? "YES" : "NO");
        // One that travels with the video has no address of its own.
        if ((int)i!=_chosen || !_travels) m+=",URI=\"a"+std::to_string(i)+".m3u8\"";
        m+="\n";
        if (codecs.find(t.codecString)==std::string::npos) codecs+=","+t.codecString;
    }
    size_t captions=0;
    auto offer=[&](const std::string &name,const std::string &spoken) {
        std::string language=spoken=="und" ? "Subtitles" : spoken;
        std::string label=unique(name.empty() ? language : language+", "+name,subtitleLabels);
        m+="#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME="+quoted(label)+",LANGUAGE="+quoted(spoken)+
            ",AUTOSELECT=NO,DEFAULT=NO,FORCED=NO,URI=\"s"+std::to_string(captions++)+".m3u8\"\n";
    };
    for (auto &t : _captions) offer(t.name,t.language);
    for (auto &file : _offered) offer(file.name,file.language);
    // There is only one version to choose, so this decides nothing except how much AVPlayer collects
    // before it starts. By the film's real rate it would take seconds more.
    const uint64_t rate=MAX(100000,(uint64_t)((_end-_segment)*8/_duration)/20);
    std::string about="BANDWIDTH="+std::to_string(rate*2)+",AVERAGE-BANDWIDTH="+std::to_string(rate);
    // Without this, the size and the rate, AVPlayer looks at the film itself. That takes longer, but it can't refuse the film for
    // what it is told.
    if (!self.unnamed) about+=",CODECS="+quoted(codecs);
    int profile=_video.dolbyProfile(), base=_video.dolbyBase(), level=_video.dolbyLevel();
    if (!self.unnamed && profile==8 && (base==1 || base==4)) {
        char s[40]; snprintf(s,sizeof s,"dvh1.08.%02d/%s",level,base==1 ? "db1p" : "db4h");
        about+=",SUPPLEMENTAL-CODECS="+quoted(s);
    }
    if (profile==5 || base==1 || _video.transfer==16) about+=",VIDEO-RANGE=PQ";
    else if (base==4 || _video.transfer==18) about+=",VIDEO-RANGE=HLG";
    if (!self.unnamed) about+=",RESOLUTION="+std::to_string(_video.width)+"x"+std::to_string(_video.height);
    if (!self.unnamed && _video.defaultDuration>1000000) { char s[24]; snprintf(s,sizeof s,",FRAME-RATE=%.3f",1e9/_video.defaultDuration); about+=s; }
    if (!_audio.empty()) about+=",AUDIO=\"audio\"";
    about+=",CLOSED-CAPTIONS=NONE";     // otherwise AVPlayer offers an empty CC track
    if (captions) about+=",SUBTITLES=\"subs\"";
    m+="#EXT-X-STREAM-INF:"+about+"\nv.m3u8\n";
    self.codecs=@(codecs.c_str());
    self.made=@((_marks.codec+(_marks.interlaced ? " interlaced" : "")+" as "+_video.codecString+", "+about).c_str());
    _master=m;
}

// Grows while the stream goes on. AVPlayer asks for it again every few seconds.
- (std::string)livePlaylist:(const std::string &)prefix {
    const double length=_pieces[0].length;
    // It wants to have three times this many seconds before it starts.
    const int most=(int)ceil(length);
    const CFTimeInterval began=CFAbsoluteTimeGetCurrent();
    film::Source::There there=_source->there();
    while (there.to-there.from<4 && !there.ended && !_closed && CFAbsoluteTimeGetCurrent()-began<8) {
        [NSThread sleepForTimeInterval:.05];
        there=_source->there();
    }
    char line[96];
    std::string s="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:"+std::to_string(most)+"\n#EXT-X-MEDIA-SEQUENCE:"+std::to_string(there.from)+"\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (prefix[0]!='s') s+="#EXT-X-MAP:URI=\""+prefix+".mp4\"\n";
    for (size_t i=there.from;i<there.to;i++) {
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",length,prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
        s+=line;
    }
    // One that broke off is opened again by the app, once everything that came has played.
    if (there.ended) s+="#EXT-X-ENDLIST\n";
    return s;
}

- (std::string)playlist:(const std::string &)prefix {
    if (self.live) return [self livePlaylist:prefix];
    double longest=1;
    for (auto &p : _pieces) longest=MAX(longest,p.length);
    std::string s="#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:"+std::to_string((int)ceil(longest))+
        "\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n";
    if (prefix[0]!='s') s+="#EXT-X-MAP:URI=\""+prefix+".mp4\"\n";
    char line[96];
    for (size_t i=0;i<_pieces.size();i++) {
        snprintf(line,sizeof line,"#EXTINF:%.5f,\n%s_%zu.%s\n",_pieces[i].length,prefix.c_str(),i,prefix[0]=='s' ? "vtt" : "m4s");
        s+=line;
    }
    return s+"#EXT-X-ENDLIST\n";
}

#pragma mark - Loopback server

- (int)bindSocket {
    int fd=socket(AF_INET,SOCK_STREAM,0), yes=1;
    if (fd<0) return -1;
    setsockopt(fd,SOL_SOCKET,SO_REUSEADDR,&yes,sizeof yes);
    sockaddr_in a{};
    a.sin_len=sizeof a; a.sin_family=AF_INET; a.sin_port=htons(_port); a.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
    socklen_t n=sizeof a;
    if (bind(fd,(sockaddr *)&a,n) || ::listen(fd,8) || getsockname(fd,(sockaddr *)&a,&n)) { close(fd); return -1; }
    _port=ntohs(a.sin_port);
    return fd;
}

- (NSString *)listen {
    // Other apps can reach loopback. An unguessable path keeps the stream private.
    _token=NSUUID.UUID.UUIDString.UTF8String;
    int fd=[self bindSocket];
    if (fd<0) return @"Local playback could not start";
    // Only this thread closes the listener, so its number is never reused underneath it.
    __weak SMPVRemux *weak=self;
    NSThread *thread=[[NSThread alloc] initWithBlock:^{
        int listener=fd;
        while (true) @autoreleasepool {
            pollfd ready{listener,POLLIN,0};
            int events=listener<0 ? 0 : poll(&ready,1,500);
            SMPVRemux *owner=weak;
            if (!owner || owner->_closed) { if (listener>=0) close(listener); return; }
            if (!events && listener>=0) continue;
            int client=listener<0 ? -1 : accept(listener,NULL,NULL);
            if (client>=0) {
                int yes=1;
                setsockopt(client,SOL_SOCKET,SO_NOSIGPIPE,&yes,sizeof yes);
                timeval idle{60,0};
                setsockopt(client,SOL_SOCKET,SO_RCVTIMEO,&idle,sizeof idle);
                setsockopt(client,SOL_SOCKET,SO_SNDTIMEO,&idle,sizeof idle);
                NSThread *worker=[[NSThread alloc] initWithBlock:^{
                    [owner->_condition lock];
                    [owner->_clients addIndex:(NSUInteger)client];
                    BOOL closed=owner->_closed;
                    [owner->_condition unlock];
                    if (!closed) @autoreleasepool { [owner serve:client]; }
                    [owner->_condition lock];
                    [owner->_clients removeIndex:(NSUInteger)client];
                    [owner->_condition unlock];
                    close(client);
                }];
                worker.stackSize=1<<20;
                [worker start];
                continue;
            }
            if (errno==EINTR || errno==ECONNABORTED || errno==EAGAIN) continue;
            // iOS can reclaim sockets while the app is suspended. Return on the same port.
            if (listener>=0) close(listener);
            [NSThread sleepForTimeInterval:.25];
            listener=[owner bindSocket];
        }
    }];
    thread.name=@"remux";
    [thread start];
    return nil;
}

static BOOL transmit(int fd,const void *data,size_t n) {
    const char *p=(const char *)data;
    while (n) {
        ssize_t k=send(fd,p,n,0);
        if (k<0 && errno==EINTR) continue;
        if (k<=0) return NO;
        p+=k; n-=(size_t)k;
    }
    return YES;
}
static BOOL chunk(int fd,const void *data,size_t n) {
    char size[24]; int k=snprintf(size,sizeof size,"%zx\r\n",n);
    return transmit(fd,size,(size_t)k) && transmit(fd,data,n) && transmit(fd,"\r\n",2);
}

- (void)serve:(int)fd {
    std::string buffer;
    char part[4096];
    while (!_closed) @autoreleasepool {
        size_t end;
        while ((end=buffer.find("\r\n\r\n"))==std::string::npos) {
            ssize_t n=recv(fd,part,sizeof part,0);
            if (n<=0 || buffer.size()>32768) return;
            buffer.append(part,(size_t)n);
        }
        std::string line=buffer.substr(0,buffer.find("\r\n"));
        buffer.erase(0,end+4);
        BOOL head=line.compare(0,5,"HEAD ")==0;
        size_t a=line.find(' '), b=line.find(' ',a+1);
        std::string prefix="/"+_token+"/", path=b==std::string::npos ? "" : line.substr(a+1,b-a-1);
        std::string body, type="application/vnd.apple.mpegurl";
        bool known=false;
        if (path.compare(0,prefix.size(),prefix)==0) {
            std::string name=path.substr(prefix.size());
            unsigned track=0,index=0; int used=0;
            bool video=!name.empty() && name[0]=='v', caption=!name.empty() && name[0]=='s';
            const char *rest=NULL;
            if (video) rest=name.c_str()+1;
            else if (sscanf(name.c_str(),"a%u%n",&track,&used)==1 && track<_audio.size()) rest=name.c_str()+used;
            else if (caption && sscanf(name.c_str(),"s%u%n",&track,&used)==1 && track<_captions.size()+_offered.size()) rest=name.c_str()+used;
            if (name=="master.m3u8") { body=_master; known=true; }
            else if (rest && !strcmp(rest,".m3u8")) { body=[self playlist:name.substr(0,name.find('.'))]; known=true; }
            else if (rest && !caption && !strcmp(rest,".mp4")) {
                std::vector<const mkv::Track *> list;
                if (!video) list={&_audio[track]};
                else { list={&_video}; if ([self soundTravels]) list.push_back(&_audio[_chosen]); }
                body=mkv::initSegment(list); type="video/mp4"; known=true;
            } else if (rest && sscanf(rest,caption ? "_%u.vtt%n" : "_%u.m4s%n",&index,&used)==1 && !rest[used] && index<_pieces.size()) {
                // Answer at once, then keep the player waiting with empty boxes. It gives
                // up after ten silent seconds, which a slow source can exceed.
                std::string reply="HTTP/1.1 200 OK\r\nContent-Type: "+std::string(caption ? "text/vtt" : "video/mp4")+"\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\n\r\n";
                if (!transmit(fd,reply.data(),reply.size())) return;
                if (head) continue;
                __block CFTimeInterval beat=CFAbsoluteTimeGetCurrent();
                BOOL (^wanted)(void)=^BOOL{
                    if (self->_closed) return NO;
                    char c;
                    ssize_t n=recv(fd,&c,1,MSG_PEEK|MSG_DONTWAIT);
                    if (!n || (n<0 && errno!=EAGAIN && errno!=EWOULDBLOCK && errno!=EINTR)) return NO;
                    if (CFAbsoluteTimeGetCurrent()-beat>3) {
                        beat=CFAbsoluteTimeGetCurrent();
                        if (!caption && !chunk(fd,"\0\0\0\x08" "free",8)) return NO;
                    }
                    return YES;
                };
                BOOL (^give)(NSData *)=^BOOL(NSData *part) { beat=CFAbsoluteTimeGetCurrent(); return !part.length || chunk(fd,part.bytes,part.length); };
                const BOOL sent=video ? [self send:0 of:index while:wanted to:give] : caption ? [self sendCaptions:track of:index while:wanted to:give] :
                    [self sendSound:track of:index while:wanted to:give];
                // A cut connection tells AVPlayer the piece failed.
                if (!sent || !transmit(fd,"0\r\n\r\n",5)) return;
                continue;
            }
        }
        std::string reply=known ? "HTTP/1.1 200 OK\r\nContent-Type: "+type+"\r\nCache-Control: no-store\r\n" : "HTTP/1.1 404 Not Found\r\n";
        reply+="Content-Length: "+std::to_string(body.size())+"\r\n\r\n";
        if (!head) reply+=body;
        if (!transmit(fd,reply.data(),reply.size())) return;
    }
}
@end
