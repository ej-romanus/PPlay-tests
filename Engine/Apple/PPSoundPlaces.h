#pragma once
#import "PPSound.h"
#include "SoundShape.h"

NS_ASSUME_NONNULL_BEGIN
shape::Look PPShape(PPSoundLook look);
/// Which speaker each channel belongs to, for any of Apple's ways to say it.
shape::Places PPPlaces(const AudioChannelLayout * _Nullable layout,size_t size,int channels);
/// What happens to each of mpv's samples. given is NULL when playback jumped.
int PPShapeSample(const void *renderer,void * _Nullable given,void * _Nullable * _Nonnull replaced);
NS_ASSUME_NONNULL_END
