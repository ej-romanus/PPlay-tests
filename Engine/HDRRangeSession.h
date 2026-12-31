#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// What has come of one range so far, and how it ended.
@interface PPHDRRangeTaskState : NSObject
@property(nonatomic) int64_t maxBytes;
@property(nonatomic) NSInteger statusCode;
@property(nonatomic) int64_t totalSize;
@property(nonatomic) int retryAfterMs;
@property(nonatomic, copy, nullable) NSString *resolvedURL;
@property(nonatomic, strong) NSMutableData *buffer;
@property(nonatomic, strong, nullable) NSError *error;
@property(nonatomic) BOOL rejected;
@property(nonatomic, strong) dispatch_semaphore_t done;
/// Called once, on a queue of its own.
@property(nonatomic, copy, nullable) void (^whenDone)(PPHDRRangeTaskState *state);
@end

/// Asks servers for ranges of a film. Only an answer with just that range (206) is taken, or a whole film would fill the memory.
@interface PPHDRRangeSession : NSObject <NSURLSessionDataDelegate>
@property(nonatomic, strong) NSURLSession *session;
@property(nonatomic, copy) NSSet<NSString *> *trustedHosts;
- (instancetype)initWithTrustedHosts:(NSSet<NSString *> *)hosts;
- (PPHDRRangeTaskState *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes taskOut:(NSURLSessionDataTask * _Nullable * _Nullable)taskOut;
- (NSURLSessionDataTask *)startRequest:(NSURLRequest *)request maxBytes:(int64_t)maxBytes whenDone:(void (^)(PPHDRRangeTaskState *state))whenDone;
- (void)invalidate;
@end

NS_ASSUME_NONNULL_END
