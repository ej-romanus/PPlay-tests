#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <CoreVideo/CoreVideo.h>
#include "PPArea.h"

// How to read the film's own values: the matrix it was made with, its bits, and where its colour samples sit.
// As long as its likeness in the shaders, where four numbers in one make the whole a multiple of their size.
typedef struct { float y[2], c[2], mix[4], place[2], rest[2]; } SMPVVideo;
FOUNDATION_EXPORT SMPVVideo SMPVVideoOf(CVPixelBufferRef frame);

// The film's brightness, enlarged by something else than a shader. Its values times the scale, plus the offset, go from 0 to 1.
// Or the whole picture, with its red, green and blue one below the other.
@interface SMPVLarger : NSObject
@property(nonatomic,strong) id<MTLTexture> luma;
@property(nonatomic,strong) id<MTLTexture> tint;    // its colour, where the network made that too: as large as the film, blue above red, around zero
@property(nonatomic) NSUInteger tintRows;           // where red begins in it
@property(nonatomic) NSUInteger width, height;      // of the film in it, from the top left
@property(nonatomic) float scale, offset;
@property(nonatomic) NSUInteger rows, margin;       // of the whole picture: how far apart its colours are, and what is beside it
@property(nonatomic) BOOL leads;                    // its lines are far crisper than the film's, and colour is left to the film. That goes after them at any size (PPFollower.h)
@property(nonatomic) float noise;                   // how strong the film's grain is, from 0 to 1, as far as anyone looked
@property(nonatomic) NSUInteger from, above;        // the first row of the film that is in it, and what is above that. The shader draws the rows before
@property(nonatomic,strong) id keep;        // for as long as the texture is used
@end

// PPlay's own way to take the noise off a film (PPQuiet.h), for the list of shaders.
FOUNDATION_EXPORT NSString * const SMPVQuietShader;

// Create and use on a serial worker queue. Textures are private to this instance.
@interface SMPVMetalGraph : NSObject
@property(nonatomic, readonly) NSUInteger executedPasses;
@property(nonatomic, readonly) double gpuMilliseconds;
@property(nonatomic, readonly) NSString *failure;
- (instancetype)initWithDevice:(id<MTLDevice>)device directory:(NSString *)directory;
- (BOOL)prepare:(NSArray<NSString *> *)names;
// Shows the film without the shaders, still sized for the screen.
@property(nonatomic) BOOL bypass;
// Whether the same film picture could come out different the next time. Some of the viewer's own shaders do that, as with grain.
@property(nonatomic,readonly) BOOL moves;
// Colour of a video gets the fine detail that only light still has, once the picture has its size (PPFollower.h). For the next frame, and not for one of
// which only `areas` are drawn. A film that is made nearly twice as large or more stays as it is, unless its light `leads`.
@property(nonatomic) BOOL follows;
@property(nonatomic) double sharper;                // how much more of it than usual (PPFollower.h)
@property(nonatomic) BOOL drawn;                    // the film is drawn, so light's detail counts sooner
@property(nonatomic,readonly) BOOL followed;       // whether it did for the last picture
// For the next frame of a video: takes the place of its own brightness.
@property(nonatomic,strong) SMPVLarger *larger;
// Leaves out the network whose work comes from elsewhere, for the moment before that arrives.
@property(nonatomic) BOOL waitsForLarger;
// Whether this shader has a translation, and the viewer's copy is the one that was translated.
+ (BOOL)knows:(NSString *)path directory:(NSString *)directory;
// The folder with the viewer's files. One that the app has no translation for is translated when it is first used.
@property(class,nonatomic,copy) NSString *shaderDirectory;
// Why Apple's player can't use a shader, or nil if it can. Translates it, so from a worker queue.
+ (NSString *)problemWith:(NSString *)path directory:(NSString *)directory needsMPV:(BOOL *)needsMPV;
// The same without translating it, which finds what only mpv can do and most mistakes. Quick, and it remembers.
+ (NSString *)quickProblemWith:(NSString *)path directory:(NSString *)directory needsMPV:(BOOL *)needsMPV;
// Whether a shader makes brightness larger.
+ (BOOL)enlarges:(NSString *)name;
// Where Anime4K restores the picture in one of the sizes that the neural engine can do too, with nothing before that changes
// what it sees. NSNotFound without that.
+ (NSUInteger)restoresIn:(NSArray<NSString *> *)names;
// Compile ahead of time, from any thread.
+ (void)warm:(NSArray<NSString *> *)names directory:(NSString *)directory;
// How many dots of the film further a change can be seen in what these shaders make of it. NSNotFound where they can't draw only
// a part of a picture.
@property(nonatomic,readonly) NSUInteger reach;
// For the next frame of a video: the parts of it that changed, as PPArea one after the other. What is drawn already stays everywhere else,
// so it has to be there. Without it, or where the shaders can't or make the film smaller, the whole picture is drawn.
@property(nonatomic,copy) NSData *areas;
// About how much of the work for a whole picture the last one took, up to 1.
@property(nonatomic,readonly) double part;
// Encode on the caller's command buffer. Submit in order on one queue. Several frames may be waiting at once.
- (BOOL)encodeVideo:(id<MTLTexture>)luma chroma:(id<MTLTexture>)chroma as:(SMPVVideo)video to:(id<MTLTexture>)output
            command:(id<MTLCommandBuffer>)command;
- (BOOL)encodeHDR:(id<MTLTexture>)input to:(id<MTLTexture>)output
          command:(id<MTLCommandBuffer>)command;
- (BOOL)render:(id<MTLTexture>)input to:(id<MTLTexture>)output;
@end
