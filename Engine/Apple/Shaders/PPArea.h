#pragma once
#include <stdint.h>

// A part of a film's picture, in its dots from the top left.
typedef struct { uint32_t x, y, width, height; } PPArea;
