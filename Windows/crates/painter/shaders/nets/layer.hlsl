// One layer of a network: each value from the dots around it, by weights. Each thread makes WIDE by 2 places.
//
// FORM says how 3x3 dots are added up:
//   PLAIN  as it is written down
//   EARLY  after Winograd: picture and weights are transformed, so that 16 multiplications do the work of 36. What each four that is seen adds is
//          transformed back at once, which needs the fewest registers
//   LATE   the same, but all of it is added up first and transformed back once, which needs fewer sums and more registers
// WIDE 4 takes six dots across instead of four, and 24 multiplications do the work of 72.
// The sums themselves are written out line by line by src/nets/write.rs.
//
// INTO fours are seen and PART of them are made, from `first` on. With SPLIT each value is seen twice: what is above zero, and all of it.
#include "common.hlsl"
#define PLAIN 0
#define EARLY 1
#define LATE 2

cbuffer Weights : register(b1) { float4 weights[COUNT]; };      // one row for each value that is seen
cbuffer Ends : register(b3) { float4 bias[PART]; float4 slope[PART]; };

#if FROMS > 0
Planes images0 : register(t0);
#endif
#if FROMS > 1
Planes images1 : register(t1);
Planes images2 : register(t2);
Planes images3 : register(t3);
Planes images4 : register(t4);
#endif
#if FROMS > 5
Planes images5 : register(t5);
Planes images6 : register(t6);
#endif
#if SKIP
Planes skipped : register(t7);
#endif
#if SOURCE == 3 || END == 5 || END == 6 || END == 7
Texture2D<float4> picture : register(t8);
#else
Texture2D<float> picture : register(t8);
#endif
Texture2D<float2> colour : register(t9);

#if END == 0
Made made : register(u0);
#elif END == 1 || END == 2 || END == 3
RWTexture2D<float> made : register(u0);
#elif END == 4 || END == 8
RWTexture2D<float2> made : register(u0);
#else
RWTexture2D<float4> made : register(u0);
#endif

// The four number `t` of what this layer sees.
num4 seen(uint t, int2 at) {
#if SOURCE == 0
    return plane(images0, at, t);
#elif SOURCE == 2
    // Four dots of light are one place, and then the colour that they share.
    const int2 last = film - 1;
    num4 value;
    if (t == 0) {
        value.x = num(picture.Load(int3(clamp(at * 2, 0, last), 0)));
        value.y = num(picture.Load(int3(clamp(at * 2 + int2(1, 0), 0, last), 0)));
        value.z = num(picture.Load(int3(clamp(at * 2 + int2(0, 1), 0, last), 0)));
        value.w = num(picture.Load(int3(clamp(at * 2 + int2(1, 1), 0, last), 0)));
    } else value = num4(num2(colour.Load(int3(clamp(at, 0, places - 1), 0)) - 0.5), 0.0, 0.0);
    return all(uint2(at) < uint2(places)) ? value : num4(0.0, 0.0, 0.0, 0.0);
#else
#if ZERO
    const bool is_inside = all(uint2(at) < uint2(film));
#else
    const bool is_inside = true;
    at = clamp(at, 0, film - 1);
#endif
#if SOURCE == 1
    const num light = num(picture.Load(int3(at, 0)));
    return is_inside ? num4(light, 0.0, 0.0, 0.0) : num4(0.0, 0.0, 0.0, 0.0);
#else
    return is_inside ? num4(picture.Load(int3(at, 0))) : num4(0.0, 0.0, 0.0, 0.0);
#endif
#endif
}

// What a four adds to another, by the 4x4 weights from `at` on.
num4 by(num4 value, uint at) {
    num4 sum = num4(weights[at]) * value.x;
#if USED > 1
    sum += num4(weights[at + 1]) * value.y;
#endif
#if USED > 2
    sum += num4(weights[at + 2]) * value.z;
#endif
#if USED > 3
    sum += num4(weights[at + 3]) * value.w;
#endif
    return sum;
}

// The film between its dots, for a place of a picture twice as large.
float2 middle(int2 at) { return clamp((float2(at) + 0.5) * 0.5, 0.5, float2(film) - 0.5) * within; }

// Here follows what src/nets/write.rs writes.
