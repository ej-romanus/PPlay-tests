#pragma once
#import <AVFoundation/AVFoundation.h>

// Dolby configuration records store the seven-bit profile after two version bytes.
// -1 means Dolby Vision was identified without a usable profile. Zero means unknown.
static inline NSInteger SMPVDolbyTrackProfile(AVPlayerItem *item) {
    for (AVPlayerItemTrack *track in item.tracks) {
        AVAssetTrack *video=track.assetTrack;
        if (!track.enabled || ![video.mediaType isEqual:AVMediaTypeVideo]) continue;
        BOOL identified=NO;
        for (id raw in video.formatDescriptions) {
            CMFormatDescriptionRef fmt=(__bridge CMFormatDescriptionRef)raw;
            FourCharCode codec=CMFormatDescriptionGetMediaSubType(fmt);
            NSDictionary *atoms=(__bridge NSDictionary *)CMFormatDescriptionGetExtension(fmt,kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms);
            NSData *config=atoms[@"dvcC"] ?: atoms[@"dvvC"];
            if (codec=='dvh1' || codec=='dvhe' || config) identified=YES;
            if ([config isKindOfClass:NSData.class] && config.length>=4) {
                const uint8_t *bytes=(const uint8_t *)config.bytes;
                if (bytes[0]==1 && (bytes[2]>>1)>0) return bytes[2]>>1;
            }
        }
        return identified ? -1 : 0;
    }
    return 0;
}
