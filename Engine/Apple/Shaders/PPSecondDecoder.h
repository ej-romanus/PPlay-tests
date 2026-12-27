#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#include <memory>
#include "../DolbyStore.h"
@class SMPVRemux;

// What belongs to one picture of the film. Without a recipe or a buffer there is nothing to add to it.
struct PPSecondPicture {
    std::shared_ptr<const dolby::Recipe> recipe;
    std::shared_ptr<__CVBuffer> buffer;
    bool adds() const { return buffer && recipe && recipe->adds; }
};

// Decodes the second layer of a Dolby Vision film a little ahead of where it plays. Use it on the main thread.
@interface PPSecondDecoder : NSObject
@property(atomic,readonly) BOOL failed;
- (instancetype)initWithRemux:(SMPVRemux *)remux store:(std::shared_ptr<dolby::Store>)store;
// Where the film plays now, in seconds. Say it often.
- (void)follow:(double)now;
// The film was moved.
- (void)jump;
// NO when it isn't there yet.
- (BOOL)picture:(PPSecondPicture &)out at:(double)seconds within:(double)slack;
- (void)stop;
@end
