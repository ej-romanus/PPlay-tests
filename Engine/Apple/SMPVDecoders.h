#pragma once
// What this device has decoders for, where Apple doesn't simply say so. The first question can take a quarter of a second, so not on the main thread.
#import <Foundation/Foundation.h>
#include "Matroska.h"

/// AV1 like that of a film.
BOOL SMPVHasAV1(const mkv::Track &track);
/// H.264 with ten bits, in 4:2:0. Much anime is stored that way.
BOOL SMPVHasDeepH264(void);
