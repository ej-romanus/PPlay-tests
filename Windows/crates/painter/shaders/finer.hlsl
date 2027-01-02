// Gives colour the fine detail that only light still has, and holds back what compression left behind in light. Both work on the picture once it has its size, in light and colour,
// counted in steps of ten bits.
//
// A film stores colour for only every fourth dot, and compression takes most from it. But where a film has an edge or a pattern, light and colour nearly always change together. So
// for every small part of the picture this finds out how much colour changes with light there, and gives it light's detail by as much. Where the two have nothing to do with each
// other, colour stays as the film has it. How they go together is read from the film itself, before it is sized. How it was chosen, and what it is worth:
// docs/superpowers/plans/2026-12-30-colour-follows-light.md and 2026-12-31-weak-waves.md.
// WAY has two things: which of the four steps, and 1 more for ordinary films.
#define PART (WAY / 2)
#define MET (WAY - WAY / 2 * 2)
cbuffer Soft : register(b1) {
    float2 start, by;                   // where the first dot of the screen lies among the blocks, and how far the next is
    float4 over, down;                  // how much of light goes to a dot of colour: one dot before it, its own, and one after it
    float4 near, wide;                  // makes light as soft as colour is on this screen, and then as soft as the nine dots around one
    float2 scale;                       // the film's numbers to steps of ten bits, for light and for colour
    float more, sharp, instead, most, least, trust, go;
    float3 none;
    int2 from, size, tint_from, tint_size;
    float2 one_dot, one_tint;               // one dot of the film's textures
};
// How strong a wave has to be to keep about half, squared: rows of eight, from the coarsest wave on.
cbuffer Waves : register(b2) { float4 weak[16]; float wave_least, wave_more, wave_end, waves_none; };
SamplerState smooth_edge : register(s0);

// Between the passes a dot has sixteen bits, from half a white below black to half a one above white.
static const float Room = .5, Light = 876, Colour = 896;

#if PART == 0
Texture2DArray<float> film_light : register(t0);
Texture2DArray<float2> film_tint : register(t1);
RWTexture2D<float4> one : register(u0);
RWTexture2D<float4> two : register(u1);
RWTexture2D<float4> three : register(u2);
// The four dots from this one on. They come as those below, left and right, and then those above, right and left.
float4 lights(int2 dot_) { return film_light.Gather(smooth_edge, float3((from + clamp(dot_, -1, size - 2) + 1) * one_dot, 0)) * scale.x; }
float4 blues(int2 dot_) { return film_tint.GatherRed(smooth_edge, float3((tint_from + clamp(dot_, 0, tint_size - 2) + 1) * one_tint, 0)) * scale.y; }
float4 reds(int2 dot_) { return film_tint.GatherGreen(smooth_edge, float3((tint_from + clamp(dot_, 0, tint_size - 2) + 1) * one_tint, 0)) * scale.y; }
// What each dot has that the four it is one of don't all have.
float4 fine_above(float4 above, float4 below) { return above - (above + above.yxwz + below + below.yxwz) / 4; }

// What light, blue and red do in every block of the film's own dots of colour, by themselves and together, and then only what is finest of them. An eighth of the squares, which
// half floats can hold for the hardest edge there is. 4 by 4 dots at a time: one block in HDR, and four in an ordinary film (MET).
[numthreads(8, 8, 1)]
void blocks(uint3 id : SV_DispatchThreadID) {
    uint2 count; one.GetDimensions(count.x, count.y);
#if MET
    if (any(id.xy * 2 >= count)) return;
#else
    if (any(id.xy >= count)) return;
#endif
    const int2 dot_ = id.xy * 4;
    // Counted from a dot in the middle.
    const float3 base = float3(film_light.Load(int4(from + min(dot_ * 2 + 4, size - 1), 0, 0)) * scale.x, film_tint.Load(int4(tint_from + min(dot_ + 2, tint_size - 1), 0, 0)) * scale.y);
    // Light where colour's dots are, and as soft as they are: from the film's dots -1 to 7, two by two.
    float4 l[4] = { (float4)0, (float4)0, (float4)0, (float4)0 }, u[4], v[4];
    int j, i;
    [unroll] for (j = 0; j < 5; j++) {
        float4 before[2] = { (float4)0, (float4)0 }, own[2] = { (float4)0, (float4)0 }; float2 last = 0;
        [unroll] for (i = 0; i < 5; i++) {
            const float4 four = lights(dot_ * 2 - 1 + 2 * int2(i, j)) - base.x;
            if (i == 4) last = four.wx;
            else { before[0][i] = four.w; own[0][i] = four.z; before[1][i] = four.x; own[1][i] = four.y; }
        }
        const float4 above = over.x * before[0] + over.y * own[0] + over.z * float4(before[0].yzw, last.x), below = over.x * before[1] + over.y * own[1] + over.z * float4(before[1].yzw, last.y);
        if (j) l[j - 1] += down.z * above;
        if (j < 4) l[j] = down.x * above + down.y * below;
    }
    [unroll] for (j = 0; j < 2; j++) {
        const float4 a = blues(dot_ + int2(0, 2 * j)) - base.y, b = blues(dot_ + int2(2, 2 * j)) - base.y, c = reds(dot_ + int2(0, 2 * j)) - base.z, d = reds(dot_ + int2(2, 2 * j)) - base.z;
        u[j * 2] = float4(a.wz, b.wz); u[j * 2 + 1] = float4(a.xy, b.xy);
        v[j * 2] = float4(c.wz, d.wz); v[j * 2 + 1] = float4(c.xy, d.xy);
    }
#if MET
    [unroll] for (j = 0; j < 2; j++) [unroll] for (i = 0; i < 2; i++) {
        const uint2 to = id.xy * 2 + uint2(i, j);
        const float4 y = i ? float4(l[j * 2].zw, l[j * 2 + 1].zw) : float4(l[j * 2].xy, l[j * 2 + 1].xy), p = i ? float4(u[j * 2].zw, u[j * 2 + 1].zw) : float4(u[j * 2].xy, u[j * 2 + 1].xy);
        const float4 q = i ? float4(v[j * 2].zw, v[j * 2 + 1].zw) : float4(v[j * 2].xy, v[j * 2 + 1].xy);
        const float3 mean = float3(dot(y, .25), dot(p, .25), dot(q, .25));
        one[to] = float4(mean + base - 512, max(dot(y, y) / 4 - mean.x * mean.x, 0) / 8);
        two[to] = (float4(dot(y, p), dot(y, q), dot(p, p), dot(q, q)) / 4 - float4(mean.x * mean.yz, mean.yz * mean.yz)) / 8;
    }
#else
    float3 mean = 0, fines = 0; float4 pairs = 0; float square = 0;
    [unroll] for (j = 0; j < 4; j++) {
        const float4 a = l[j], b = u[j], c = v[j], fine = fine_above(a, l[j ^ 1]);
        mean += float3(dot(a, 1), dot(b, 1), dot(c, 1));
        square += dot(a, a); pairs += float4(dot(a, b), dot(a, c), dot(b, b), dot(c, c));
        fines += float3(dot(fine, fine), dot(fine, fine_above(b, u[j ^ 1])), dot(fine, fine_above(c, v[j ^ 1])));
    }
    mean /= 16;
    one[id.xy] = float4(mean + base - 512, max(square / 16 - mean.x * mean.x, 0) / 8);
    two[id.xy] = (pairs / 16 - float4(mean.x * mean.yz, mean.yz * mean.yz)) / 8;
    three[id.xy] = float4(fines / (16 * 8), 0);
#endif
}
#endif

#if PART == 1
Texture2D<float4> one : register(t0);
Texture2D<float4> two : register(t1);
Texture2D<float4> three : register(t2);
RWTexture2D<float4> changes : register(u0);
RWTexture2D<float4> keeps : register(u1);
// `changes` has how much of light's detail goes to blue and red, and how much of what is finest of all. `keeps` has how much of its own finest detail colour gives up for that. The
// blocks around count as well, so that nothing jumps from one to the next.
[numthreads(8, 8, 1)]
void together(uint3 id : SV_DispatchThreadID) {
    uint2 count; one.GetDimensions(count.x, count.y);
    if (any(id.xy >= count)) return;
    // Counted from the block in the middle.
    const float3 here = one.Load(int3(id.xy, 0)).xyz;
    float3 mean = 0, fines = 0; float4 pairs = 0; float light = 0;
    [unroll] for (int y = -1; y <= 1; y++) [unroll] for (int x = -1; x <= 1; x++) {
        const int3 p = int3(clamp((int2)id.xy + int2(x, y), 0, (int2)count - 1), 0);
        const float share = (x ? .25 : .5) * (y ? .25 : .5);
        const float4 a = one.Load(p), b = two.Load(p);
        const float3 off = a.xyz - here;
        mean += share * off; light += share * (a.w * 8 + off.x * off.x); pairs += share * (b * 8 + float4(off.x * off.yz, off.yz * off.yz));
#if MET
        // What is finest is all there is in a small block.
        fines += share * 8 * float3(a.w, b.xy);
#else
        fines += share * 8 * three.Load(p).xyz;
#endif
    }
    light = max(light - mean.x * mean.x, 0) + 5;
    const float2 both = pairs.xy - mean.x * mean.yz, tint = max(pairs.zw - mean.yz * mean.yz, 0) + 4;
    const float2 slope = clamp(both / light, -4, 4), sure = saturate(both * both / (light * tint));
    // In a drawing three paints can meet in a block, red and blue with a black line between them. One slope doesn't fit that, and would leave a thin glowing line. So where much of
    // colour isn't explained by light, 20 steps or more, less is done.
    const float2 rest = (tint - 4) * (1 - sure) / 400, calm = go > 0 ? 1 : 1 / (1 + rest * rest), takes = instead * sure * calm;
    // How much of the finest detail that light says there should be is gone from colour. Only a guess where the two hardly go together.
    const float2 close = saturate((sure - go) * trust), gone = (1 - saturate(slope * fines.yz / (slope * slope * fines.x + least))) * close;
    const float2 kept = slope * (go > 0 ? close : calm);
    changes[id.xy] = float4(kept * (1 + more * gone), kept * (sharp * gone + takes));
    keeps[id.xy] = float4(takes, 0, 0);
}
#endif

#if PART == 2
Texture2D<float4> shown : register(t0);
Texture2D<float4> changes : register(t1);
Texture2D<float4> keeps : register(t2);
RWTexture2D<unorm float4> to : register(u0);
// Four by four dots of the screen at once, from the eight by eight around them.
[numthreads(8, 8, 1)]
void followed(uint3 id : SV_DispatchThreadID) {
    const int2 dot_ = id.xy * 4;
    int2 whole; to.GetDimensions(whole.x, whole.y);
    if (any(dot_ >= whole)) return;
    const float3 steps = float3(Light, Colour, Colour) / Room, base = shown.Load(int3(min(dot_ + 2, whole - 1), 0)).xyz * steps;
    // Each dot's own light and colour, light as soft as colour and softer still, and the sums of the nine dots around it.
    float4 own[4], soft[4], softer[4], blue[4], red[4], blue_sums[4], red_sums[4];
    int j, y;
    [unroll] for (y = 0; y < 4; y++) { own[y] = blue[y] = red[y] = 0; soft[y] = softer[y] = blue_sums[y] = red_sums[y] = 0; }
    [unroll] for (j = 0; j < 4; j++) {
        float4 l[4], u[4], v[4];        // above left and right, and below
        [unroll] for (int side = 0; side < 2; side++) {
            const float2 a = (dot_ - 1 + 2 * int2(side * 2, j)) / (float2)whole, b = (dot_ - 1 + 2 * int2(side * 2 + 1, j)) / (float2)whole;
            const float4 y1 = shown.GatherRed(smooth_edge, a) * steps.x - base.x, y2 = shown.GatherRed(smooth_edge, b) * steps.x - base.x;
            const float4 b1 = shown.GatherGreen(smooth_edge, a) * steps.y - base.y, b2 = shown.GatherGreen(smooth_edge, b) * steps.y - base.y;
            const float4 r1 = shown.GatherBlue(smooth_edge, a) * steps.z - base.z, r2 = shown.GatherBlue(smooth_edge, b) * steps.z - base.z;
            l[side] = float4(y1.wz, y2.wz); l[2 + side] = float4(y1.xy, y2.xy);
            u[side] = float4(b1.wz, b2.wz); u[2 + side] = float4(b1.xy, b2.xy);
            v[side] = float4(r1.wz, r2.wz); v[2 + side] = float4(r1.xy, r2.xy);
        }
        [unroll] for (int s = 0; s < 2; s++) {
            const int row = 2 * j + s - 2;
            const float4 a = l[s * 2], b = l[s * 2 + 1], here = float4(a.zw, b.xy), sides = float4(a.yzw, b.x) + float4(a.w, b.xyz), ends = a + b;
            const float4 first = near.x * here + near.y * sides + near.z * ends, second = wide.x * here + wide.y * sides + wide.z * ends;
            [unroll] for (y = 0; y < 4; y++) { const int far = abs(row - y); if (far < 3) { soft[y] += near[far] * first; softer[y] += wide[far] * second; } }
            if (row >= -1 && row <= 4) {
                const float4 c = float4(u[s * 2].zw, u[s * 2 + 1].xy), d = float4(v[s * 2].zw, v[s * 2 + 1].xy);
                const float4 three = c + float4(u[s * 2].yzw, u[s * 2 + 1].x) + float4(u[s * 2].w, u[s * 2 + 1].xyz), six = d + float4(v[s * 2].yzw, v[s * 2 + 1].x) + float4(v[s * 2].w, v[s * 2 + 1].xyz);
                [unroll] for (y = 0; y < 4; y++) if (abs(row - y) < 2) { blue_sums[y] += three; red_sums[y] += six; }
                if (row >= 0 && row < 4) { own[row] = here; blue[row] = c; red[row] = d; }
            }
        }
    }
    [unroll] for (y = 0; y < 4; y++) {
        const float4 fine = own[y] - soft[y], finest = soft[y] - softer[y], b = blue[y] - blue_sums[y] / 9, r = red[y] - red_sums[y] / 9;
        [unroll] for (int x = 0; x < 4; x++) {
            // Between the middles of four blocks.
            const int2 at = dot_ + int2(x, y);
            const float2 place = start + by * at;
            const float4 gets = changes.SampleLevel(smooth_edge, place, 0);
            const float2 added = clamp(gets.xy * fine[x] + gets.zw * finest[x] - keeps.SampleLevel(smooth_edge, place, 0).xy * float2(b[x], r[x]), -most, most);
            if (all(at < whole)) to[at] = float4(float3(own[y][x] + base.x, float2(blue[y][x], red[y][x]) + base.yz + added) / steps, 1);
        }
    }
}
#endif

#if PART == 3
// Holds back what compression left behind in light: shadows beside edges, steps between blocks, faint patches. Fine detail that is weak where it stands is mostly the compressor's,
// and strong detail is right and a little too weak. So light is taken apart into waves, 8 by 8 dots at a time and four times over, each wave keeps as much as it is strong beside
// those most like it, and strong ones get a little more.
Texture2D<float4> shown : register(t0);
RWTexture2D<unorm float4> to : register(u0);
// A group makes Tile by Tile dots. They lie in 8 by 8 overlapping blocks, one for each thread, from four dots before the first one on.
static const int Tile = 28, Wide = Tile + 8;
groupshared float own[Wide * Wide];
groupshared float4 made[64 * 16];
// Eight numbers, each of which is four columns, into waves and back.
#define A .35355339
#define B .46193977
#define C .19134172
#define D .49039264
#define E .41573481
#define F .27778512
#define G .09754516
void into_waves(inout float4 x[16], const int o) {
    const float4 s0 = x[o] + x[o + 7], s1 = x[o + 1] + x[o + 6], s2 = x[o + 2] + x[o + 5], s3 = x[o + 3] + x[o + 4], d0 = x[o] - x[o + 7], d1 = x[o + 1] - x[o + 6], d2 = x[o + 2] - x[o + 5], d3 = x[o + 3] - x[o + 4];
    const float4 a = s0 + s3, b = s1 + s2, c = s0 - s3, d = s1 - s2;
    x[o] = (a + b) * A; x[o + 4] = (a - b) * A;
    x[o + 2] = c * B + d * C; x[o + 6] = c * C - d * B;
    x[o + 1] = d0 * D + d1 * E + d2 * F + d3 * G;
    x[o + 3] = d0 * E - d1 * G - d2 * D - d3 * F;
    x[o + 5] = d0 * F - d1 * D + d2 * G + d3 * E;
    x[o + 7] = d0 * G - d1 * F + d2 * E - d3 * D;
}
void out_of_waves(inout float4 x[16], const int o) {
    const float4 a = (x[o] + x[o + 4]) * A, b = (x[o] - x[o + 4]) * A, c = x[o + 2] * B + x[o + 6] * C, d = x[o + 2] * C - x[o + 6] * B;
    const float4 e0 = a + c, e1 = b + d, e2 = b - d, e3 = a - c;
    const float4 o0 = x[o + 1] * D + x[o + 3] * E + x[o + 5] * F + x[o + 7] * G, o1 = x[o + 1] * E - x[o + 3] * G - x[o + 5] * D - x[o + 7] * F;
    const float4 o2 = x[o + 1] * F - x[o + 3] * D + x[o + 5] * G + x[o + 7] * E, o3 = x[o + 1] * G - x[o + 3] * F + x[o + 5] * E - x[o + 7] * D;
    x[o] = e0 + o0; x[o + 7] = e0 - o0; x[o + 1] = e1 + o1; x[o + 6] = e1 - o1; x[o + 2] = e2 + o2; x[o + 5] = e2 - o2; x[o + 3] = e3 + o3; x[o + 4] = e3 - o3;
}
// Rows become columns. The first eight are the left half of the block, and the others the right one.
void turned(inout float4 x[16]) {
    const float4x4 a = transpose(float4x4(x[0], x[1], x[2], x[3])), b = transpose(float4x4(x[4], x[5], x[6], x[7])), c = transpose(float4x4(x[8], x[9], x[10], x[11])), d = transpose(float4x4(x[12], x[13], x[14], x[15]));
    [unroll] for (int i = 0; i < 4; i++) { x[i] = a[i]; x[4 + i] = c[i]; x[8 + i] = b[i]; x[12 + i] = d[i]; }
}
// How strong the waves of a row are, each with half of those beside it.
struct Row { float4 left, right; };
Row strengths(float4 a, float4 b) {
    a = a * a / 4096; b = b * b / 4096;
    Row row;
    row.left = .5 * a + .25 * (float4(0, a.xyz) + float4(a.yzw, b.x)); row.right = .5 * b + .25 * (float4(a.w, b.xyz) + float4(b.yzw, 0));
    row.left.x *= 4 / 3.; row.right.w *= 4 / 3.;
    return row;
}
[numthreads(8, 8, 1)]
void held_back(uint3 group : SV_GroupID, uint me : SV_GroupIndex) {
    int2 whole; to.GetDimensions(whole.x, whole.y);
    const int2 first = (int2)group.xy * Tile;
    // Light of the whole tile and four dots around it, in steps of ten bits. Beyond the picture its edge goes on.
    [unroll] for (uint n = 0; n < 2; n++) {
        const uint k = me + n * 64;
        if (k < (uint)(Wide * Wide / 16)) {
            const int2 cell = int2(k % (Wide / 4), k / (Wide / 4)) * 4;
            [unroll] for (int y = 0; y < 4; y++) [unroll] for (int x = 0; x < 4; x++) {
                const int2 in_ = cell + int2(x, y);
                own[in_.y * Wide + in_.x] = shown.Load(int3(clamp(first + in_ - 4, 0, whole - 1), 0)).x * (Light / Room) - 874;
            }
        }
    }
    GroupMemoryBarrierWithGroupSync();
    // One block for each thread. x has its left half and then its right one, row by row, all from its middle on, because small numbers are more exact.
    const int2 block = int2(me % 8, me / 8) * 4;
    const float middle = own[(block.y + 4) * Wide + block.x + 4];
    float4 x[16];
    int y, side, i;
    [unroll] for (y = 0; y < 8; y++) [unroll] for (side = 0; side < 2; side++) {
        const int at = (block.y + y) * Wide + block.x + side * 4;
        x[side * 8 + y] = float4(own[at], own[at + 1], own[at + 2], own[at + 3]) - middle;
    }
    into_waves(x, 0); into_waves(x, 8); turned(x); into_waves(x, 0); into_waves(x, 8);
    // The mean of the block is no wave.
    x[0].x = 0;
    Row before, here = strengths(x[0], x[8]);
    before.left = before.right = 0;
    [unroll] for (y = 0; y < 8; y++) {
        Row after;
        after.left = after.right = 0;
        if (y < 7) after = strengths(x[y + 1], x[y + 9]);
        const float edge = y == 0 || y == 7 ? 4 / 3. : 1;
        [unroll] for (side = 0; side < 2; side++) {
            const float4 strong = (side ? .5 * here.right + .25 * (before.right + after.right) : .5 * here.left + .25 * (before.left + after.left)) * edge, half_ = weak[y * 2 + side];
            const float4 far = min(strong * wave_end, 16);
            // What changes, and not what is left.
            x[side * 8 + y] *= (wave_more / (1 + far * far) * strong - (1 - wave_least) * half_) / (strong + half_);
        }
        before = here; here = after;
    }
    out_of_waves(x, 0); out_of_waves(x, 8); turned(x); out_of_waves(x, 0); out_of_waves(x, 8);
    [unroll] for (i = 0; i < 16; i++) made[me * 16 + i] = x[i];
    GroupMemoryBarrierWithGroupSync();
    // Four by four dots for each of the first 49 threads. Each lies in four blocks: in the right lower quarter of one, and so on.
    const int2 cell_ = int2(me % 7, me / 7), dot_ = first + cell_ * 4;
    if (me < 49 && all(dot_ < whole)) [unroll] for (y = 0; y < 4; y++) {
        const float4 change = (made[(cell_.y * 8 + cell_.x) * 16 + 12 + y] + made[(cell_.y * 8 + cell_.x + 1) * 16 + 4 + y] + made[((cell_.y + 1) * 8 + cell_.x) * 16 + 8 + y] + made[((cell_.y + 1) * 8 + cell_.x + 1) * 16 + y]) / 4;
        [unroll] for (i = 0; i < 4; i++) {
            const int2 at = dot_ + int2(i, y);
            if (all(at < whole)) { const float4 is = shown.Load(int3(at, 0)); to[at] = float4(is.x + change[i] * (Room / Light), is.yzw); }
        }
    }
}
#endif
