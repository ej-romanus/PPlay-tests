// What is new in a picture of a drawn film, after Engine/Apple/Shaders/PPChanges.h. Often only a mouth or an arm moves, and then nothing else has to be
// drawn again. All of it happens on the graphics card, which also begins the layers with what is found here, so that nobody waits for an answer.
//
//   STEP 0  compares the picture with what the one on the screen was made of, in fields of 8 by 8 dots
//   STEP 1  lists the cells that each layer has to make again
//   STEP 2  keeps what is new, for the next picture

cbuffer Where : register(b0) {
    int2 film;
    int2 fields;            // of 8 by 8 dots
    int2 many;              // cells
    int cell;               // dots of one, each way
    uint is_all;            // nothing is known of the picture before
};
// What comes out changes up to `seen` dots from what is new, and is drawn in whole cells. Around those a layer has to be right for `dots` more.
struct Reach { uint dots, begins; int seen; uint count; };  // and how many there are
cbuffer Lists : register(b1) { Reach reaches[16]; };

// Kept in sixteen bits, with room for what is blacker than black and whiter than white.
#define ROOM 0.75
#define BELOW 0.125

// Storing a film changes it a little from one picture to the next, so hardly any two are the same to the last value. In 432 pictures of drawings that each
// stay for three, fields of 8 by 8 were half a step to one and a half apart on average while a drawing stayed, and at least five for a new one. Slow fades
// and moving mist are told by the whole picture.
#define MOST 96.0
#define MEAN 0.15

#if STEP == 0
Texture2D<float> light : register(t0);
Texture2D<float2> colour : register(t1);
Texture2D<float> old_light : register(t2);
Texture2D<float2> old_colour : register(t3);
RWBuffer<uint> changed : register(u0);
RWByteAddressBuffer stays : register(u1);       // for light and for colour: how far apart the fields are that stay, in 1/256 of a step, and how many

// Each value within the film is as far as 219 or 224 steps from black to white.
float kept(float value) { return saturate(value * ROOM + BELOW); }
float2 kept(float2 value) { return saturate(value * ROOM + BELOW); }

[numthreads(8, 8, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {
    // Each thread is a field.
    const int2 field = int2(group.xy) * 8 + int2(thread.xy);
    if (any(field >= fields)) return;
    const int2 last = film - 1, half_last = ((film + 1) >> 1) - 1;
    // The last ones lie within the picture too.
    const int2 from = min(field * 8, max(film - 8, 0));
    float one = 0, two = 0;
    [loop] for (int y = 0; y < 8; y++) [unroll] for (int x = 0; x < 8; x++) {
        const int3 at = int3(min(from + int2(x, y), last), 0);
        one += abs(kept(light.Load(at)) - old_light.Load(at));
    }
    // Colour has half as many dots with two values each, and a field of those has 8 rows of 4: twice as high as one of light.
    const int2 half_from = int2(from.x >> 1, min((field.y >> 1) * 8, max(half_last.y - 7, 0)));
    [loop] for (int v = 0; v < 8; v++) [unroll] for (int u = 0; u < 4; u++) {
        const int3 at = int3(min(half_from + int2(u, v), half_last), 0);
        two += dot(abs(kept(colour.Load(at)) - old_colour.Load(at)), 1.0);
    }
    one *= 219 / ROOM; two *= 224 / ROOM;
    const bool is_new = one > MOST || two > MOST;
    changed[field.y * fields.x + field.x] = is_new;
    if (one <= MOST) { stays.InterlockedAdd(0, uint(one * 16 + 0.5)); stays.InterlockedAdd(4, 1); }
    if (two <= MOST) { stays.InterlockedAdd(8, uint(two * 16 + 0.5)); stays.InterlockedAdd(12, 1); }
}

#elif STEP == 1
Buffer<uint> changed : register(t0);
ByteAddressBuffer stays : register(t1);
RWBuffer<uint> cells : register(u0);
RWByteAddressBuffer groups : register(u1);      // for each list three numbers for shaders that take a cell in four, and three for those that take it in two

[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= many)) return;
    const uint4 sums = stays.Load4(0);
    const bool all_of_it = is_all || float(sums.x) > float(sums.y) * (64 * MEAN * 16) || float(sums.z) > float(sums.w) * (64 * MEAN * 16);
    [loop] for (uint n = 0; n < reaches[0].count; n++) {
        bool is_new = all_of_it;
        if (!is_new) {
            const uint2 corner = uint2(at * cell), last = corner + uint(cell) - 1 + reaches[n].dots;
            const int2 first = int2((max(corner, reaches[n].dots) - reaches[n].dots) / uint(cell)) * cell, end = int2(last / uint(cell) + 1) * cell;
            const int2 from = max(first - reaches[n].seen, 0) >> 3, to = min((end + reaches[n].seen + 7) >> 3, fields);
            [loop] for (int y = from.y; y < to.y && !is_new; y++)
                [loop] for (int x = from.x; x < to.x; x++) if (changed[y * fields.x + x]) { is_new = true; break; }
        }
        if (is_new) {
            uint place, unused;
            groups.InterlockedAdd(n * 24, 4, place);
            groups.InterlockedAdd(n * 24 + 12, 2, unused);
            cells[reaches[n].begins + place / 4] = uint(at.y) << 16 | uint(at.x);
        }
    }
}

#else
Texture2D<float> light : register(t0);
Texture2D<float2> colour : register(t1);
Buffer<uint> cells : register(t2);
RWTexture2D<float> old_light : register(u0);
RWTexture2D<float2> old_colour : register(u1);

// The first list has the cells that changed themselves. Four groups make one.
[numthreads(8, 8, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {
    const uint place = cells[reaches[0].begins + group.x / 4], own = group.x % 4;
    const int size = cell >> 1;
    const int2 corner = int2(place & 0xFFFF, place >> 16) * cell + int2(own & 1, own >> 1) * size;
    // Each thread has as many blocks of two by two dots as there are.
    const uint each = uint(size) / 16;
    [loop] for (uint n = 0; n < each * each; n++) {
        const int2 at = corner + int2(thread.xy * each + uint2(n % each, n / each)) * 2;
        [unroll] for (int k = 0; k < 4; k++) {
            const int3 dot = int3(at + int2(k & 1, k >> 1), 0);
            old_light[dot.xy] = saturate(light.Load(dot) * ROOM + BELOW);
        }
        old_colour[at >> 1] = saturate(colour.Load(int3(at >> 1, 0)) * ROOM + BELOW);
    }
}
#endif
