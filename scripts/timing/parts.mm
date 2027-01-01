// How much of an anime's pictures is new each time: nothing, a part that fits into a quarter or half of the picture, or more than that. So it can be told
// what the neural engine could leave out. Reads films that Apple can open, without showing anything.
//   clang++ -std=c++20 -O2 -fobjc-arc -IEngine/Apple/Shaders scripts/timing/parts.mm -framework AVFoundation -framework CoreMedia -framework CoreVideo -framework Foundation -o parts && ./parts film.mp4 ...
#import <AVFoundation/AVFoundation.h>
#include "PPChanges.h"
#include <cstdio>

static changes::Plane planeOf(CVPixelBufferRef frame,size_t plane) {
    return {(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,plane),CVPixelBufferGetBytesPerRowOfPlane(frame,plane),CVPixelBufferGetWidthOfPlane(frame,plane)*(plane+1),CVPixelBufferGetHeightOfPlane(frame,plane)};
}
int main(int count,const char **names) { @autoreleasepool {
    const int From=getenv("FROM") ? atoi(getenv("FROM")) : 0, Most=getenv("SECONDS") ? atoi(getenv("SECONDS")) : 240, Around=24;
    for (int i=1;i<count;i++) @autoreleasepool {
        AVURLAsset *film=[AVURLAsset assetWithURL:[NSURL fileURLWithPath:@(names[i])]];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        AVAssetTrack *track=[film tracksWithMediaType:AVMediaTypeVideo].firstObject;
#pragma clang diagnostic pop
        if (!track) { printf("%d: can't be opened\n",i); continue; }
        AVAssetReader *reader=[AVAssetReader assetReaderWithAsset:film error:nil];
        reader.timeRange=CMTimeRangeMake(CMTimeMake(From,1),CMTimeMake(Most,1));
        AVAssetReaderTrackOutput *out=[AVAssetReaderTrackOutput assetReaderTrackOutputWithTrack:track outputSettings:@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)}];
        [reader addOutput:out]; [reader startReading];
        changes::Drawn drawn;
        int all=0, same=0, eighth=0, quarter=0, half=0, most=0, whole=0, w=0, h=0;
        double area=0;
        while (CMSampleBufferRef sample=[out copyNextSampleBuffer]) {
            if (CVPixelBufferRef frame=CMSampleBufferGetImageBuffer(sample)) {
                CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
                const changes::Plane planes[2]={planeOf(frame,0),planeOf(frame,1)};
                w=(int)planes[0].across; h=(int)planes[0].rows;
                std::vector<PPArea> found;
                const auto answer=drawn.look(planes,false,Around,.9,found);
                all++;
                if (answer==changes::Drawn::Same) same++;
                else if (answer==changes::Drawn::All) { whole++; area+=1; }
                else {
                    // One box around all of it, with what the network looks at beyond.
                    int left=w, top=h, right=0, bottom=0;
                    for (const PPArea &a:found) { left=MIN(left,(int)a.x); top=MIN(top,(int)a.y); right=MAX(right,(int)(a.x+a.width)); bottom=MAX(bottom,(int)(a.y+a.height)); }
                    left=MAX(0,left-Around); top=MAX(0,top-Around); right=MIN(w,right+Around); bottom=MIN(h,bottom+Around);
                    const double across=(right-left)/(double)w, down=(bottom-top)/(double)h;
                    if (across<=.5 && down<=.25) eighth++; else if (across<=.5 && down<=.5) quarter++; else if (across<=.5 || down<=.5) half++; else most++;
                    area+=changes::Drawn::sizeOf(found,Around,w,h);
                }
                CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
            }
            CFRelease(sample);
        }
        if (!all) { printf("%d: no pictures\n",i); continue; }
        const double one=100./all;
        printf("%d: %dx%d, %d pictures: %.0f%% as before, %.0f%% in an eighth, %.0f%% in a quarter, %.0f%% in half, %.0f%% scattered, %.0f%% new; areas alone %.0f%%\n",i,w,h,all,same*one,eighth*one,quarter*one,half*one,most*one,whole*one,area*one);
    }
} }
