// Makes a group soft: first a smaller copy of it, then a Gaussian from side to side, then one from top to bottom.

Texture2D<float4> picture : register(t0);
SamplerState bilinear : register(s0);

cbuffer Blur : register(b0) {
    int2 from;           // the group's upper left pixel in the texture, less the room around it
    int2 mask_from;      // the same for what masks it
    int4 inside;         // the group's pixels in the texture: left, top, right, bottom
    int smaller;         // how many pixels side by side become one
    int count;           // how many of the places below there are
    int is_masked;
    int room;
    float2 direction;    // one pixel further, in the texture's own places
    float2 each;         // one pixel, in the texture's own places
    float4 places[12];   // how far away, and how much it counts. Two pixels are taken at once by looking between them
};

float4 corner(uint vertex : SV_VertexID) : SV_Position { return float4(vertex & 1 ? 3 : -1, vertex & 2 ? -3 : 1, 0, 1); }

float4 shrink(float4 at : SV_Position) : SV_Target {
    int2 first = int2(at.xy) * smaller;
    float4 sum = 0;
    [loop] for (int y = 0; y < smaller; y++) {
        [loop] for (int x = 0; x < smaller; x++) {
            int2 here = first + int2(x, y) + from;
            if (here.x < inside.x || here.y < inside.y || here.x >= inside.z || here.y >= inside.w) continue;
            float4 color = picture.Load(int3(here, 0));
            if (is_masked) color *= picture.Load(int3(first + int2(x, y) + mask_from, 0)).a;
            sum += color;
        }
    }
    return sum / (smaller * smaller);
}

float4 soften(float4 at : SV_Position) : SV_Target {
    float2 middle = at.xy * each;
    float4 sum = picture.SampleLevel(bilinear, middle, 0) * places[0].y;
    [loop] for (int number = 1; number < count; number++) {
        float2 away = direction * places[number].x;
        sum += (picture.SampleLevel(bilinear, middle + away, 0) + picture.SampleLevel(bilinear, middle - away, 0)) * places[number].y;
    }
    return sum;
}
