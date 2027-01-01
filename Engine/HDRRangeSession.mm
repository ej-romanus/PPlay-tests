#import "HDRRangeSession.h"
#include <algorithm>
#include <cmath>
#include <cstdlib>

@implementation PPHDRRangeTaskState
- (instancetype)initWithMaxBytes:(int64_t)maxBytes {
    if ((self = [super init])) {
        _maxBytes = maxBytes;
        _totalSize = -1;
        _buffer = [NSMutableData new];
        _done = dispatch_semaphore_create(0);
    }
    return self;
}
@end

@implementation PPHDRRangeSession {
    NSMutableDictionary<NSNumber *, PPHDRRangeTaskState *> *_states;
    NSLock *_lock;
}

- (instancetype)initWithTrustedHosts:(NSSet<NSString *> *)hosts {
    if ((self = [super init])) {
        _trustedHosts = [hosts copy] ?: [NSSet set];
        _states = [NSMutableDictionary dictionary];
        _lock = [NSLock new];
        NSURLSessionConfiguration *cfg = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        cfg.URLCache = nil;
        cfg.HTTPCookieStorage = nil;
        cfg.HTTPMaximumConnectionsPerHost = 32;
        cfg.timeoutIntervalForRequest = 15.0;
        cfg.timeoutIntervalForResource = 45.0;
        cfg.HTTPShouldUsePipelining = YES;
        NSOperationQueue *q = [NSOperationQueue new];
        // One after the other: with more, two pieces of one answer can be added at the same moment, or in the wrong order.
        q.maxConcurrentOperationCount = 1;
        _session = [NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:q];
    }
    return self;
}

- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut {
    return [self startRequest:request maxBytes:maxBytes whenDone:nil taskOut:taskOut];
}

- (NSURLSessionDataTask *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes whenDone:(void (^)(PPHDRRangeTaskState *))whenDone {
    NSURLSessionDataTask *task = nil;
    [self startRequest:request maxBytes:maxBytes whenDone:whenDone taskOut:&task];
    return task;
}

- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes
                             whenDone:(void (^ _Nullable)(PPHDRRangeTaskState *))whenDone
                              taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut {
    NSURLSessionDataTask *task = [_session dataTaskWithRequest:request];
    PPHDRRangeTaskState *state = [[PPHDRRangeTaskState alloc] initWithMaxBytes:maxBytes];
    state.whenDone = whenDone;
    [_lock lock];
    _states[@(task.taskIdentifier)] = state;
    [_lock unlock];
    if (taskOut) *taskOut = task;
    [task resume];
    return state;
}

- (void)invalidate {
    [_session invalidateAndCancel];
}

- (nullable PPHDRRangeTaskState *)stateFor:(NSURLSessionTask *)task remove:(BOOL)remove {
    [_lock lock];
    NSNumber *key = @(task.taskIdentifier);
    PPHDRRangeTaskState *state = _states[key];
    if (remove) [_states removeObjectForKey:key];
    [_lock unlock];
    return state;
}

- (void)URLSession:(NSURLSession *)session
didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
  completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential * _Nullable))completionHandler {
    NSString *host = challenge.protectionSpace.host.lowercaseString ?: @"";
    if ([_trustedHosts containsObject:host] &&
        [challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust] &&
        challenge.protectionSpace.serverTrust != NULL) {
        completionHandler(NSURLSessionAuthChallengeUseCredential,
                          [NSURLCredential credentialForTrust:challenge.protectionSpace.serverTrust]);
        return;
    }
    completionHandler(NSURLSessionAuthChallengePerformDefaultHandling, nil);
}

- (void)URLSession:(NSURLSession *)session
          dataTask:(NSURLSessionDataTask *)dataTask
didReceiveResponse:(NSURLResponse *)response
 completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
    PPHDRRangeTaskState *state = [self stateFor:dataTask remove:NO];
    if (!state || ![response isKindOfClass:[NSHTTPURLResponse class]]) {
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
    state.statusCode = http.statusCode;
    state.resolvedURL = http.URL.absoluteString;

    NSString *ra = [http valueForHTTPHeaderField:@"Retry-After"];
    if (ra.length > 0) {
        int secs = ra.intValue;
        if (secs > 0) state.retryAfterMs = MIN(secs * 1000, 10000);
    }

    NSString *cr = [http valueForHTTPHeaderField:@"Content-Range"];
    if (cr.length > 0) {
        NSRange slash = [cr rangeOfString:@"/"];
        if (slash.location != NSNotFound) {
            long long parsed = [[cr substringFromIndex:slash.location + 1] longLongValue];
            if (parsed > 0) state.totalSize = (int64_t)parsed;
        }
    }

    // Strictly require 206 Partial Content and bounded Content-Length so a 200 OK on a 50 GB file never buffers in RAM!
    const int64_t expected = response.expectedContentLength;
    if (http.statusCode != 206 || (expected > 0 && expected > state.maxBytes)) {
        state.rejected = YES;
        completionHandler(NSURLSessionResponseCancel);
        return;
    }
    completionHandler(NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)dataTask didReceiveData:(NSData *)data {
    PPHDRRangeTaskState *state = [self stateFor:dataTask remove:NO];
    if (!state) return;
    if ((int64_t)state.buffer.length + (int64_t)data.length > state.maxBytes) {
        state.rejected = YES;
        [dataTask cancel];
        return;
    }
    [state.buffer appendData:data];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(nullable NSError *)error {
    PPHDRRangeTaskState *state = [self stateFor:task remove:YES];
    if (!state) return;
    state.error = error;
    dispatch_semaphore_signal(state.done);
    if (void (^then)(PPHDRRangeTaskState *) = state.whenDone) {
        state.whenDone = nil;
        then(state);
    }
}
@end
