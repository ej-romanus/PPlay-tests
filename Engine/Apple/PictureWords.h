#import <Foundation/Foundation.h>
#include <vector>

struct PicturePacket { NSData *data; int64_t start,length; };       // milliseconds. A length below 0 isn't known

/// Subtitles that are pictures, read as text. iOS's small window and a television over AirPlay show nothing but the film and the
/// text that Apple's player has.
@interface PictureWords : NSObject
/// Whether these can be read, by the codec and the language that a film says.
+ (BOOL)reads:(NSString *)codec in:(NSString *)language;
- (instancetype)initWithCodec:(NSString *)codec setup:(NSData *)setup language:(NSString *)language;
/// Reads a sample, so that later nobody has to wait for the first line. Says on another thread whether it could.
- (void)prepare:(void (^)(BOOL works))done;
/// Gives every line between two moments as soon as it has been read, in the notation of SRT files. Takes a moment for each
/// picture, and leaves out what takes longer than a few seconds. The packets include some from before, for what still shows.
/// Stops when `give` says NO.
- (BOOL)read:(const std::vector<PicturePacket> &)packets from:(int64_t)from to:(int64_t)to give:(BOOL (^)(NSString *text,int64_t start,int64_t length))give;
@end
