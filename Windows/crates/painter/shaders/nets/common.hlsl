// What all shaders of the networks share. Which numbers they are made with comes from src/nets/plan.rs.

#if HALF
#define num min16float
#define num2 min16float2
#define num4 min16float4
#else
#define num float
#define num2 float2
#define num4 float4
#endif

cbuffer Where : register(b0) {
    int2 places;            // how many there are of what this layer makes, before any of it is spread over several dots
    int2 film;              // dots of the film
    float2 within;          // 1 / size of the texture that holds the film, which may be larger than the film
    uint first;             // the first slice, or four, that is made here
    uint begins;            // where its cells begin in the list
};
cbuffer Now : register(b2) { uint is_listed; uint3 nothing; };

Buffer<uint> cells : register(t10);
SamplerState between : register(s0);

// Of the picture, in places. A list names only those in which something changed.
#define CELL 32

// Where the group begins that covers `size` places, all of them or those of a cell of the list.
int2 corner(uint3 group, int2 size) {
    if (!is_listed) return int2(group.xy) * size;
    const uint2 many = CELL / size;
    const uint each = many.x * many.y, cell = cells[begins + group.x / each], own = group.x % each;
    return int2(cell & 0xFFFF, cell >> 16) * CELL + int2(own % many.x, own / many.x) * size;
}

#if BUFFERS
// Rows of a plane follow each other, and after the last dot of each and after the last row is one that is always nothing.
#define Planes Buffer<float4>
#define Made RWBuffer<float4>
int slot(int2 at, uint slice) { return (int(slice) * (places.y + 1) + at.y) * (places.x + 1) + at.x; }
#else
#define Planes Texture2DArray<num4>
#define Made RWTexture2DArray<float4>
#endif

num4 plane(Planes from, int2 at, uint slice) {
#if BUFFERS
#if ZERO
    at = (uint2(at) < uint2(places)) ? at : places;
#else
    at = clamp(at, 0, places - 1);
#endif
    return num4(from[slot(at, slice)]);
#else
#if !ZERO
    at = clamp(at, 0, places - 1);
#endif
    // Beyond a texture there is nothing, which Direct3D promises.
    return from.Load(int4(at, slice, 0));
#endif
}
