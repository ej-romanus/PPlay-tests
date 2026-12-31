#pragma once
// Fetches what FilmSource can't have in any order: the parts that DASH cuts a film into, and streams without an end.
#import <Foundation/Foundation.h>
#include "FilmSource.h"

NS_ASSUME_NONNULL_BEGIN

@interface PPParts : NSObject
- (instancetype)init NS_UNAVAILABLE;
/// headers go to the film's own server, and those that aren't secret to the others that its parts lie on.
- (instancetype)initWithURL:(NSURL *)url headers:(nullable NSDictionary<NSString *,NSString *> *)headers NS_DESIGNATED_INITIALIZER;
@property(atomic) BOOL trusts;                       // reads even from a server that can't prove who it is
@property(atomic,copy,nullable) void (^onData)(void);                // on any thread
/// All of what is there, or from one byte to before another. nullptr when the server doesn't give it. endless is for a live
/// stream, of which only the last bit is kept.
- (std::unique_ptr<film::Input>)open:(NSURL *)url from:(int64_t)from to:(int64_t)to endless:(BOOL)endless;
- (void)close;
@end

NS_ASSUME_NONNULL_END
