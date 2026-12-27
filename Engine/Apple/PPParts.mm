#import "PPParts.h"
#include <atomic>

static const uint64_t kLargePart=64<<20;             // what is larger is a whole film, and gets read where it is needed
static const NSUInteger kUnread=8<<20;
static const double kSilence=20;                     // seconds

// One request, whose answer waits here until somebody takes it.
@interface PPPart : NSObject {
@public
    NSURLSessionDataTask *task;
    NSCondition *condition;
    NSMutableArray<NSData *> *come;
    NSUInteger held;
    NSInteger status;
    NSURL *url;                                      // where it really is
    int64_t length;                                  // -1 when the server doesn't say
    CFTimeInterval heard;
    BOOL answered, done, failed, paused;
}
@end
@implementation PPPart @end

@interface PPParts () <NSURLSessionDataDelegate>
@end

@implementation PPParts {
    NSURL *_url;
    NSDictionary<NSString *,NSString *> *_headers;
    NSURLSession *_session;
    NSMutableDictionary<NSNumber *,PPPart *> *_parts;
    std::atomic<bool> _closed;
}

- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers {
    if (!(self=[super init])) return nil;
    _url=url; _headers=[headers copy]; _closed=false;
    _parts=[NSMutableDictionary dictionary];
    NSURLSessionConfiguration *cfg=NSURLSessionConfiguration.ephemeralSessionConfiguration;
    cfg.URLCache=nil;
    cfg.requestCachePolicy=NSURLRequestReloadIgnoringLocalCacheData;
    cfg.timeoutIntervalForRequest=kSilence;
    cfg.HTTPMaximumConnectionsPerHost=8;
    _session=[NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:nil];
    return self;
}
- (void)close {
    if (!_closed.exchange(true)) [_session invalidateAndCancel];
}

- (BOOL)isOwn:(NSURL *)url {
    return url.host && [url.host caseInsensitiveCompare:_url.host ?: @""]==NSOrderedSame && [url.scheme isEqual:_url.scheme] &&
        (url.port==_url.port || [url.port isEqual:_url.port]);
}

- (PPPart *)start:(NSURL *)url from:(int64_t)from to:(int64_t)to {
    NSMutableURLRequest *request=[NSMutableURLRequest requestWithURL:url];
    for (NSString *name in _headers) {
        NSString *low=name.lowercaseString;
        // These belong to the connection, or would change which bytes come back.
        if ([@[@"range",@"host",@"connection",@"content-length",@"accept-encoding",@"if-range"] containsObject:low]) continue;
        if ([@[@"authorization",@"cookie",@"proxy-authorization"] containsObject:low] && ![self isOwn:url]) continue;
        [request setValue:_headers[name] forHTTPHeaderField:name];
    }
    [request setValue:@"identity" forHTTPHeaderField:@"Accept-Encoding"];
    if (to>from) [request setValue:[NSString stringWithFormat:@"bytes=%lld-%lld",from,to-1] forHTTPHeaderField:@"Range"];
    else if (from) [request setValue:[NSString stringWithFormat:@"bytes=%lld-",from] forHTTPHeaderField:@"Range"];
    PPPart *part=[PPPart new];
    part->condition=[NSCondition new];
    part->come=[NSMutableArray array];
    part->length=-1;
    part->heard=CFAbsoluteTimeGetCurrent();
    @synchronized (self) {
        if (_closed) return nil;
        part->task=[_session dataTaskWithRequest:request];
        _parts[@(part->task.taskIdentifier)]=part;
    }
    [part->task resume];
    return part;
}

// What came next, or nil once there is no more. Waits for it.
- (NSData *)take:(PPPart *)part while:(const film::Wanted &)wanted {
    [part->condition lock];
    NSData *data=nil;
    while (!(data=part->come.firstObject) && !part->done && !_closed) {
        [part->condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
        if (part->come.count) continue;
        [part->condition unlock];
        const BOOL go=!wanted || wanted();
        [part->condition lock];
        if (!go || CFAbsoluteTimeGetCurrent()-part->heard>kSilence) { part->failed=part->done=YES; break; }
    }
    if (data) {
        [part->come removeObjectAtIndex:0];
        part->held-=data.length;
        if (part->paused && part->held<kUnread/2) { part->paused=NO; part->heard=CFAbsoluteTimeGetCurrent(); [part->task resume]; }
    }
    [part->condition unlock];
    return data;
}

- (std::unique_ptr<film::Input>)open:(NSURL *)url from:(int64_t)from to:(int64_t)to endless:(BOOL)endless {
    PPPart *part=nil;
    BOOL good=NO;
    // A new part of something live can be a moment late.
    for (int attempt=0;attempt<3 && !good && !_closed;attempt++) {
        if (attempt) [NSThread sleepForTimeInterval:.4*attempt];
        part=[self start:url from:from to:to];
        if (!part) return nullptr;
        [part->condition lock];
        while (!part->answered && !part->done && !_closed && CFAbsoluteTimeGetCurrent()-part->heard<kSilence)
            [part->condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:.1]];
        // Without a range, all of it from the start is what was asked for.
        good=part->answered && (part->status==206 || (part->status==200 && !from));
        [part->condition unlock];
        if (!good) [part->task cancel];
        if (part->status==401 || part->status==403 || part->status==410) break;
    }
    if (!good) return nullptr;
    PPParts *me=self;
    if (!endless && to<=from && part->length>(int64_t)kLargePart) {
        [part->task cancel];
        return std::make_unique<film::Bytes>((uint64_t)part->length,[me,url](uint64_t at,uint64_t count,const std::function<void(const uint8_t *,size_t)> &give,const film::Wanted &wanted) {
            uint64_t given=0;
            for (int attempt=0;attempt<3 && given<count && wanted();attempt++) @autoreleasepool {
                PPPart *one=[me start:url from:(int64_t)(at+given) to:(int64_t)(at+count)];
                if (!one) break;
                while (NSData *data=[me take:one while:wanted]) {
                    if (one->status!=206) break;
                    const uint64_t n=MIN((uint64_t)data.length,count-given);
                    give((const uint8_t *)data.bytes,(size_t)n);
                    if ((given+=n)>=count) break;
                }
                [one->task cancel];
            }
            return given>=count;
        });
    }
    // A server that doesn't know ranges sends more than was asked for.
    const uint64_t most=to>from ? (uint64_t)(to-from) : UINT64_MAX;
    auto flow=std::make_unique<film::Flow>([me,part,most](const std::function<bool(const uint8_t *,size_t)> &give,const film::Wanted &wanted) {
        uint64_t left=most;
        while (left) @autoreleasepool {
            NSData *data=[me take:part while:wanted];
            if (!data) break;
            const uint64_t n=MIN((uint64_t)data.length,left);
            if (!give((const uint8_t *)data.bytes,(size_t)n)) { [part->task cancel]; return false; }
            left-=n;
        }
        [part->task cancel];
        return !left || !part->failed;
    },!endless);
    if (part->url.absoluteString) flow->url=part->url.absoluteString.UTF8String;
    return flow;
}

- (PPPart *)partOf:(NSURLSessionTask *)task { @synchronized (self) { return _parts[@(task.taskIdentifier)]; } }

- (void)URLSession:(NSURLSession *)session didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
 completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition,NSURLCredential *))completion {
    NSURLProtectionSpace *space=challenge.protectionSpace;
    if (self.trusts && [space.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust] && space.serverTrust)
        completion(NSURLSessionAuthChallengeUseCredential,[NSURLCredential credentialForTrust:space.serverTrust]);
    else completion(NSURLSessionAuthChallengePerformDefaultHandling,nil);
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task willPerformHTTPRedirection:(NSHTTPURLResponse *)response
        newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))completion {
    NSMutableURLRequest *next=[request mutableCopy];
    if (![self isOwn:request.URL]) for (NSString *name in @[@"Authorization",@"Cookie",@"Proxy-Authorization"]) [next setValue:nil forHTTPHeaderField:name];
    completion(next);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    if (PPPart *part=[self partOf:task]) {
        [part->condition lock];
        // A file on this device has no status.
        part->status=[response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 200;
        part->length=response.expectedContentLength;
        part->url=response.URL;
        part->answered=YES;
        part->heard=CFAbsoluteTimeGetCurrent();
        [part->condition broadcast];
        [part->condition unlock];
    }
    completion(NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    if (PPPart *part=[self partOf:task]) {
        [part->condition lock];
        [part->come addObject:[data copy]];
        part->held+=data.length;
        part->heard=CFAbsoluteTimeGetCurrent();
        if (!part->paused && part->held>kUnread) { part->paused=YES; [task suspend]; }
        [part->condition broadcast];
        [part->condition unlock];
    }
    if (void (^told)(void)=self.onData) told();
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    PPPart *part=[self partOf:task];
    @synchronized (self) { [_parts removeObjectForKey:@(task.taskIdentifier)]; }
    if (!part) return;
    [part->condition lock];
    part->failed=part->failed || error!=nil;
    part->done=YES;
    [part->condition broadcast];
    [part->condition unlock];
}
@end
