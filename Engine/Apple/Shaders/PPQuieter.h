#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Takes the noise off the pictures of an HDR film (PPQuiet.h), in the film's own ten bits, before they are made as large as the screen.
@interface PPQuieter : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Both planes come as textures from 0 to 1 (R16Unorm and RG16Unorm). What it makes of them is here afterwards, as whole numbers, until the next
// picture on the same queue.
- (BOOL)quiet:(id<MTLTexture>)light colour:(id<MTLTexture>)colour on:(id<MTLCommandBuffer>)command;
@property(nonatomic,readonly,nullable) id<MTLTexture> light, colour;
@end

NS_ASSUME_NONNULL_END
