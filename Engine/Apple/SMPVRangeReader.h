#import <Foundation/Foundation.h>

// Blocking byte-range reads. The delegate form lets a server that ignores Range be
// cancelled at the headers instead of downloading a whole film into memory.
@interface SMPVRangeReader : NSObject <NSURLSessionDataDelegate>
@property(atomic,readonly) uint64_t length;
@property(atomic,copy) NSString *failure;             // whoever reads by another way sets these two as well
@property(atomic) CFTimeInterval heard;     // when something last arrived
@property(atomic,readonly) CFTimeInterval lost;      // when it last gave up on the connection
@property(atomic,readonly) int passed;                // how many requests hung, so that another one brought it
@property(atomic,readonly) double answer;            // how long the first answer took, or 0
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
@property(atomic,readonly) BOOL asking;              // somebody waits for an answer, or for the rest of one
@property(atomic,readonly) BOOL repeats;             // what gets no answer is asked again. Not by PPlay's own torrent server, which takes its time
@property(atomic,readonly) BOOL crowded;             // the server has refused a request because it had too many
@property(atomic,readonly) double silent;            // for how long nothing has come in, while somebody waits for it
/// The same file at another address, for when this one says nothing any more. If it leads to a file of another length, it isn't used.
- (void)renew:(NSURL *)url headers:(NSDictionary<NSString *,NSString *> *)headers;
/// What came in lately, and what had to be waited for since this was last called. For PlayerLog, so without any address.
- (NSString *)account;
/// Ends all requests, and says after a moment how far each kind of them had come. For PlayerLog, so without any address. Close it then.
- (void)explain:(void (^)(NSString *))done;
- (void)close;
@end
