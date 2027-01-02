// To DirectML and back, for the large networks. Direct3D 11 and 12 share only ordinary textures, and DirectML takes only buffers.
//
//   STEP 0  folds the film into places, for the texture that goes over (Direct3D 11)
//   STEP 1  from there to a buffer, one value of all places after the other (12)
//   STEP 2  and what the network made back into a texture (12)
//   STEP 3  and from there to where the picture is wanted (11)
//   STEP 4, 5, 6  the same as 1, 2 and 3 for a network that sees every dot of the film by itself: one value goes in for each, and four come out

#if STEP == 0 || STEP == 3 || STEP == 6
cbuffer Where : register(b0) { int2 places; int2 film; };
#else
cbuffer Where : register(b0) { int2 places; uint has_colour, nothing; };
#define Root "RootConstants(num32BitConstants = 4, b0), DescriptorTable(SRV(t0, numDescriptors = 2), UAV(u0, numDescriptors = 1))"
#endif

#if STEP == 0
Texture2D<float> light : register(t0);
Texture2D<float2> colour : register(t1);
RWTexture2D<float4> four : register(u0);
RWTexture2D<float4> two : register(u1);

[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy), last = film - 1;
    if (any(at >= places)) return;
    four[at] = float4(light.Load(int3(min(at * 2, last), 0)), light.Load(int3(min(at * 2 + int2(1, 0), last), 0)),
                      light.Load(int3(min(at * 2 + int2(0, 1), last), 0)), light.Load(int3(min(at * 2 + int2(1, 1), last), 0)));
    two[at] = float4(colour.Load(int3(at, 0)) - 0.5, 0, 0);
}

#elif STEP == 1
Texture2D<float4> four : register(t0);
Texture2D<float4> two : register(t1);
RWBuffer<float> values : register(u0);

[RootSignature(Root)]
[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    const int place = at.y * places.x + at.x, each = places.x * places.y;
    const float4 a = four.Load(int3(at, 0)), b = two.Load(int3(at, 0));
    values[place] = a.x; values[place + each] = a.y; values[place + each * 2] = a.z; values[place + each * 3] = a.w;
    values[place + each * 4] = b.x; values[place + each * 5] = b.y;
}

#elif STEP == 2
Buffer<float> light : register(t0);         // sixteen dots for each place
Buffer<float> tone : register(t1);          // and four times blue and red
RWTexture2D<float4> made : register(u0);    // two by two dots for each place, and below all of them two beside each other

float4 row(Buffer<float> from, int place, int each, int first) {
    return float4(from[place + each * first], from[place + each * (first + 1)], from[place + each * (first + 2)], from[place + each * (first + 3)]);
}

[RootSignature(Root)]
[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    const int place = at.y * places.x + at.x, each = places.x * places.y;
    [unroll] for (int k = 0; k < 4; k++) made[at * 2 + int2(k & 1, k >> 1)] = row(light, place, each, k * 4);
    if (has_colour) [unroll] for (int t = 0; t < 2; t++) made[int2(at.x * 2 + t, places.y * 2 + at.y)] = row(tone, place, each, t * 4);
}

#elif STEP == 3
Texture2D<float4> made : register(t0);
RWTexture2D<float> light : register(u0);
RWTexture2D<float2> tone : register(u1);    // not there for one that makes no colour, and then nothing is written

[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    [unroll] for (int k = 0; k < 4; k++) {
        const float4 row = made.Load(int3(at * 2 + int2(k & 1, k >> 1), 0));
        [unroll] for (int i = 0; i < 4; i++) light[at * 4 + int2(i, k)] = row[i];
    }
    [unroll] for (int t = 0; t < 2; t++) {
        const float4 pair = made.Load(int3(at.x * 2 + t, places.y * 2 + at.y, 0));
        tone[at * 2 + int2(0, t)] = pair.xy + 0.5;
        tone[at * 2 + int2(1, t)] = pair.zw + 0.5;
    }
}

#elif STEP == 4
Texture2D<float4> four : register(t0);
RWBuffer<float> values : register(u0);

[RootSignature(Root)]
[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    values[at.y * places.x + at.x] = four.Load(int3(at >> 1, 0))[(at.x & 1) + (at.y & 1) * 2];
}

#elif STEP == 5
Buffer<float> light : register(t0);
RWTexture2D<float4> made : register(u0);

[RootSignature(Root)]
[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    const int place = at.y * places.x + at.x, each = places.x * places.y;
    made[at] = float4(light[place], light[place + each], light[place + each * 2], light[place + each * 3]);
}

#elif STEP == 6
Texture2D<float4> made : register(t0);
RWTexture2D<float> light : register(u0);

[numthreads(8, 8, 1)]
void main(uint3 thread : SV_DispatchThreadID) {
    const int2 at = int2(thread.xy);
    if (any(at >= places)) return;
    const float4 dots = saturate(made.Load(int3(at, 0)));
    [unroll] for (int k = 0; k < 4; k++) light[at * 2 + int2(k & 1, k >> 1)] = dots[k];
}
#endif
