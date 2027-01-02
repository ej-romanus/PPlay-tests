// Draws everything a scene is made of. One draw call carries as many things as possible, in the order of the scene, so what each of them is
// stands in a buffer, and the pixel shader looks it up. The same words as in src/plan.rs.
//
// A thing is always an upright box of whole pixels ("quad"), already cut to what can be seen of it. Where a pixel lies within the thing is
// found with the way back from the screen ("way"). So turned things need nothing special, and edges on whole pixels are exact.

struct Thing {
    float4 way;        // from the screen's pixels to the thing's own: x' = way.x * x + way.z * y + from.x
    float2 from;
    uint2 quad;        // left and top, right and bottom, 16 bits each
    float4 area;       // left, top, right, bottom, in the thing's own pixels
    float4 corners;    // how round: upper left, upper right, lower right, lower left. Or, for a mask: its place and step in the atlas
    uint2 color;       // multiplied with its opacity, 16 bits for each part. Or, for a gradient: its first stop, and how many
    uint small;        // a half: the line's width, the blur of a shadow, or how much smaller a picture is shown. Above it the clip
    uint kind;         // bits 0 to 2 what it is, 3 that it is stretched, 4 and 5 what fills it, then flags, 8 to 15 which texture, 16 to 31 opacity
    float4 extra;      // the gradient's axes, or the part of the picture
};

struct Clip { float4 way; float2 from; uint kind; uint parent; float4 area; float4 corners; };
struct Stop { float4 color; float at; float3 room; };

StructuredBuffer<Thing> things : register(t0);
StructuredBuffer<Clip> clips : register(t1);
StructuredBuffer<Stop> stops : register(t2);
Texture2DArray<float> masks : register(t3);
Texture2DArray<float4> small_pictures : register(t4);
Texture3D<float> bends : register(t5);      // how far a place is from Apple's round corner, see src/bend.rs
Texture2D<float4> pictures[16] : register(t6);
SamplerState bilinear : register(s0);

cbuffer Target : register(b0) {
    float2 target_step;  // from pixels to the target's own places, 2 / size
    float2 mask_step;    // from pixels of the atlas to its own places, 1 / size
    float2 small_step;
    float2 room;
};

static const uint BOX = 0, SHADOW = 1, MASK = 2, PICTURE = 3, GROUP = 4;
static const uint UNEVEN = 8, CIRCULAR = 64, TINTED = 128;
static const uint CLIP_ROUND = 1, CLIP_CIRCULAR = 2, CLIP_MASK = 4, CLIP_UNEVEN = 8;

struct Corner { float4 at : SV_Position; nointerpolation uint number : NUMBER; nointerpolation int2 origin : ORIGIN; };

// - origin: where the picture that is drawn lies in the target. Groups lie beside each other in one.
Corner corner(uint vertex : SV_VertexID, uint number : NUMBER, int2 origin : ORIGIN) {
    int2 quad = asint(things[number].quad);
    int2 x = (quad << 16) >> 16, y = quad >> 16;
    float2 at = float2(vertex & 1 ? x.y : x.x, vertex & 2 ? y.y : y.x) + origin;
    Corner result;
    result.at = float4(at.x * target_step.x - 1, 1 - at.y * target_step.y, 0, 1);
    result.number = number;
    result.origin = origin;
    return result;
}

float2 along(float4 way, float2 from, float2 at) { return float2(way.x * at.x + way.z * at.y, way.y * at.x + way.w * at.y) + from; }

// How far a place is outside of a box with round corners, in pixels. Less than nothing inside.
float away(float2 at, float4 area, float4 corners, bool circular) {
    float2 middle = (area.xy + area.zw) * 0.5, half_size = (area.zw - area.xy) * 0.5;
    float2 from = at - middle;
    float2 inside = half_size - abs(from);
    float radius = from.x < 0 ? (from.y < 0 ? corners.x : corners.w) : (from.y < 0 ? corners.y : corners.z);
    float straight = max(-inside.x, -inside.y);
    if (radius <= 0) return straight;
    if (circular) {
        float2 rest = radius - inside;
        return length(max(rest, 0)) + min(max(rest.x, rest.y), 0) - radius;
    }
    float2 part = inside / radius;
    if (max(part.x, part.y) >= 1.6) return straight;
    float apple = saturate((min(half_size.x, half_size.y) / radius - 1) / 0.528665);
    float3 place = float3(saturate(part / 1.6) * (63.0 / 64) + 0.5 / 64, apple * (8.0 / 9) + 0.5 / 9);
    return bends.SampleLevel(bilinear, place, 0) * radius + length(min(inside, 0));
}

// How much of a pixel lies in a box that has straight corners. Exact for upright ones.
float covered(float2 at, float4 area) {
    float2 part = saturate(min(area.zw, at + 0.5) - max(area.xy, at - 0.5));
    return part.x * part.y;
}

// - line_width: of a line along its inside. 0 for all of it.
// - stretched: the way from the screen for a box whose pixels are not as large as the screen's, otherwise nothing
float covered(float2 at, float4 area, float4 corners, bool circular, float line_width, float4 stretched) {
    float whole;
    [branch] if (!any(corners > 0)) {
        whole = covered(at, area);
        if (line_width > 0) {
            float4 inner = area + float4(line_width, line_width, -line_width, -line_width);
            if (inner.z > inner.x && inner.w > inner.y) whole -= covered(at, inner);
        }
    }
    else {
        float gone = away(at, area, corners, circular);
        // How much further out the next pixel of the screen is.
        float each = 1;
        [branch] if (any(stretched)) {
            float2 x = stretched.xy * 0.5, y = stretched.zw * 0.5;
            each = max(length(float2(away(at + x, area, corners, circular) - away(at - x, area, corners, circular),
                away(at + y, area, corners, circular) - away(at - y, area, corners, circular))), 1e-3);
        }
        whole = saturate(0.5 - gone / each);
        if (line_width > 0) whole -= saturate(0.5 - (gone + line_width) / each);
    }
    return whole;
}

float clipped(uint number, float2 at) {
    float left = 1;
    [loop] while (number != 0 && left > 0) {
        Clip clip = clips[number];
        float2 own = along(clip.way, clip.from, at);
        [branch] if (clip.kind & CLIP_MASK) {
            float2 place = clip.corners.xy + (own - clip.area.xy) * clip.corners.zw;
            left *= masks.SampleLevel(bilinear, float3(place * mask_step, clip.kind >> 8), 0);
            left *= covered(own, clip.area);
        }
        else left *= covered(own, clip.area, clip.kind & CLIP_ROUND ? clip.corners : 0, clip.kind & CLIP_CIRCULAR, 0, clip.kind & CLIP_UNEVEN ? clip.way : 0);
        number = clip.parent;
    }
    return left;
}

float4 gradient(Thing thing, float2 at) {
    uint fill = (thing.kind >> 4) & 3;
    float4 extra = thing.extra;
    float place;
    if (fill == 1) place = dot(at, extra.xy) + extra.z;
    else {
        float2 from = at - extra.xy;
        if (fill == 2) place = (length(from) - extra.z) * extra.w;
        else { place = atan2(from.y, from.x) * 0.15915494309; if (place < 0) place += 1; }
    }
    Stop before = stops[thing.color.x];
    float4 color = before.color;
    [loop] for (uint number = 1; number < thing.color.y; number++) {
        Stop next = stops[thing.color.x + number];
        color = lerp(color, next.color, saturate((place - before.at) / max(next.at - before.at, 1e-6)));
        before = next;
    }
    color.a *= (thing.kind >> 16) / 65535.0;
    return float4(color.rgb * color.a, color.a);
}

float4 plain(Thing thing) {
    return float4(thing.color.x & 0xffff, thing.color.x >> 16, thing.color.y & 0xffff, thing.color.y >> 16) / 65535.0;
}

// Less than one step of a colour, different for each pixel, so that wide and dark gradients have no stripes. What is nothing stays nothing,
// and what is full stays full.
float4 grained(float4 color, float2 pixel) {
    float grain = frac(52.9829189 * frac(dot(pixel, float2(0.06711056, 0.00583715)))) - 0.5;
    return saturate(color + grain / 255 * (color > 0 && color < 1));
}

// The part of a Gaussian between two places, both already divided by the square root of two times its deviation. Right to five digits.
float4 bell(float4 x) {
    float4 a = abs(x), t = 1 / (1 + 0.47047 * a);
    float4 rest = t * (0.3480242 + t * (-0.0958798 + t * 0.7478556)) * exp(-a * a);
    return sign(x) * (1 - rest);
}

// A box with round corners, blurred. Where no corner is near it is the closed form for a box. Near one the box is taken as eight flat
// stripes, each with its own ends, and for each of them the closed form holds again.
float shadow(float2 at, float4 area, float4 corners, float deviation) {
    float by = 0.70710678 / deviation;
    float2 half_size = (area.zw - area.xy) * 0.5, from = at - (area.xy + area.zw) * 0.5;
    float4 ends = bell(float4(half_size - from, -half_size - from) * by);
    float straight = (ends.x - ends.z) * (ends.y - ends.w) * 0.25;
    float2 inside = half_size - abs(from);
    float radius = max(max(corners.x, corners.y), max(corners.z, corners.w));
    float reach = 3 * deviation;
    if (radius <= 0 || (inside.x > radius + reach) || (inside.y > radius + reach)) return straight;
    float top = max(-half_size.y, from.y - reach), bottom = min(half_size.y, from.y + reach);
    if (bottom <= top) return 0;
    float high = (bottom - top) / 8, sum = 0;
    float before = bell((top - from.y) * by).x;
    [loop] for (int stripe = 0; stripe < 8; stripe++) {
        float y = top + high * (stripe + 0.5);
        float2 bend = y < 0 ? corners.xy : corners.wz;
        float2 rest = max(bend - half_size.y + abs(y), 0);
        float2 cut = bend - sqrt(max(bend * bend - rest * rest, 0));
        float3 next = bell(float4(float3(y + high * 0.5 - from.y, -half_size.x + cut.x - from.x, half_size.x - cut.y - from.x) * by, 0)).xyz;
        sum += (next.x - before) * (next.z - next.y);
        before = next.x;
    }
    return sum * 0.25;
}

// Where a picture is shown smaller than it is, four places of each pixel are looked at in a level that is one finer than usual. That is as
// clean as the usual way, and much sharper.
float4 look(Texture2D<float4> picture, float2 place, float2 wide, float2 high, float level) {
    return 0.25 * (picture.SampleLevel(bilinear, place - wide - high, level) + picture.SampleLevel(bilinear, place + wide - high, level)
                 + picture.SampleLevel(bilinear, place - wide + high, level) + picture.SampleLevel(bilinear, place + wide + high, level));
}

#define CASE(number) case number: color = look(pictures[number], place, wide, high, level); break;
float4 look(uint texture_number, float2 place, float2 wide, float2 high, float level) {
    float4 color = 0;
    [forcecase] switch (texture_number) {
        CASE(0) CASE(1) CASE(2) CASE(3) CASE(4) CASE(5) CASE(6) CASE(7) CASE(8) CASE(9) CASE(10) CASE(11) CASE(12) CASE(13) CASE(14) CASE(15)
        default: break;
    }
    return color;
}

float4 picture(Thing thing, float2 at) {
    uint texture_number = (thing.kind >> 8) & 0xff;
    float smaller = f16tof32(thing.small);
    float spread = saturate(smaller - 1) * 0.25;
    float2 size = thing.area.zw - thing.area.xy;
    float2 each = (thing.extra.zw - thing.extra.xy) / size;
    float2 place = thing.extra.xy + (at - thing.area.xy) * each;
    float2 wide = float2(each.x * spread, 0), high = float2(0, each.y * spread);
    float4 color = 0;
    [branch] if (texture_number < 16) color = look(texture_number, place, wide, high, max(log2(max(smaller, 1)) - 1, 0));
    else {
        float4 edges = float4(min(thing.extra.xy, thing.extra.zw) + 0.5, max(thing.extra.xy, thing.extra.zw) - 0.5);
        [branch] if (texture_number < 128) {
            for (int number = 0; number < 4; number++) {
                float2 one = clamp(place + (number & 1 ? wide : -wide) + (number & 2 ? high : -high), edges.xy, edges.zw);
                color += small_pictures.SampleLevel(bilinear, float3(one * small_step, texture_number - 16), 0);
            }
        }
        else {
            for (int number = 0; number < 4; number++) {
                float2 one = clamp(place + (number & 1 ? wide : -wide) + (number & 2 ? high : -high), edges.xy, edges.zw);
                color += masks.SampleLevel(bilinear, float3(one * mask_step, texture_number - 128), 0);
            }
        }
        color *= 0.25;
    }
    return color;
}

#define GROUP_CASE(number) case number: \
    color = pictures[number].SampleLevel(bilinear, place, 0); \
    if (thing.kind & TINTED) color *= pictures[number].SampleLevel(bilinear, mask, 0).a; \
    break;

// Several things that were drawn by themselves first, as one.
// - extra: where its pixels are in the texture of groups: the place of the screen's first one, and how far it is from one to the next.
//   corners: the same for what masks it. area: the one colour that all of it gets, if the flag says so
float4 together(Thing thing, float2 screen) {
    float2 place = screen * thing.extra.zw + thing.extra.xy, mask = screen * thing.extra.zw + thing.corners.xy;
    float4 color = 0;
    [forcecase] switch ((thing.kind >> 8) & 0xff) {
        GROUP_CASE(0) GROUP_CASE(1) GROUP_CASE(2) GROUP_CASE(3) GROUP_CASE(4) GROUP_CASE(5) GROUP_CASE(6) GROUP_CASE(7)
        GROUP_CASE(8) GROUP_CASE(9) GROUP_CASE(10) GROUP_CASE(11) GROUP_CASE(12) GROUP_CASE(13) GROUP_CASE(14) GROUP_CASE(15)
        default: break;
    }
    float colorfulness = asfloat(thing.color.x);
    if (colorfulness != 1) color.rgb = clamp(lerp(dot(color.rgb, float3(0.213, 0.715, 0.072)), color.rgb, colorfulness), 0, color.a);
    return thing.kind & CIRCULAR ? color.a * thing.area : color;
}

float4 pixel(Corner input) : SV_Target {
    Thing thing = things[input.number];
    float2 screen = input.at.xy - input.origin;
    float2 at = along(thing.way, thing.from, screen);
    uint kind = thing.kind & 7;
    float opacity = (thing.kind >> 16) / 65535.0;
    float cover = 1;
    float4 color;
    [branch] if (kind == BOX || kind == PICTURE) {
        cover = covered(at, thing.area, thing.corners, thing.kind & CIRCULAR, kind == BOX ? f16tof32(thing.small) : 0, thing.kind & UNEVEN ? thing.way : 0);
    }
    [branch] if (kind == BOX || (kind == MASK && !(thing.kind & TINTED))) {
        [branch] if (kind == MASK) cover = masks.SampleLevel(bilinear,
            float3((thing.corners.xy + (at - thing.area.xy) * thing.corners.zw) * mask_step, (thing.kind >> 8) & 0xff), 0);
        [branch] if (thing.kind & 48) color = grained(gradient(thing, at), input.at.xy); else color = plain(thing);
    }
    else [branch] if (kind == MASK) {
        color = opacity * small_pictures.SampleLevel(bilinear,
            float3((thing.corners.xy + (at - thing.area.xy) * thing.corners.zw) * small_step, (thing.kind >> 8) & 0xff), 0);
    }
    else [branch] if (kind == PICTURE) {
        color = picture(thing, at);
        color = thing.kind & TINTED ? color.a * plain(thing) : color * opacity;
    }
    else [branch] if (kind == GROUP) color = opacity * together(thing, screen);
    else color = grained(plain(thing) * shadow(at, thing.area, thing.corners, f16tof32(thing.small)), input.at.xy);
    // The box around a turned letter reaches over what lies beside it in the atlas.
    if (kind == MASK && (any(at < thing.area.xy) || any(at > thing.area.zw))) cover = 0;
    uint clip = thing.small >> 16;
    [branch] if (clip) cover *= clipped(clip, screen);
    return color * cover;
}
