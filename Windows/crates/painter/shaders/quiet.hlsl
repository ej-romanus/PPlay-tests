// Takes the noise off calm places of a film and leaves the rest. For each two by two dots, how much the 10 by 10 around them differ is held against how much this film's noise
// differs at that brightness. Where there is no more than noise, the mean takes over, and where there is much more, the film stays as it is. How strong the noise is comes from
// the film: each part of a picture is looked at in four places, and the calmest of all parts have nothing in them but noise. So a clean film loses nothing. After the guided
// filter by He, Sun and Tang. How it was chosen, and what else was tried: docs/superpowers/plans/2026-12-30-less-noise.md.
//
// Brightness and colour go through it by themselves, in seven steps each: across, cells, curve, share, spread, both ways, and done. All but the last are half as wide and high as
// the film. Every thread makes four dots of a line there, for which it reads eight. WAY 1 is for colour.
cbuffer Quiet : register(b1) { int2 from, size; float scale; float3 none; };    // the picture in its texture, and what makes numbers from 0 to 1 of it
SamplerState smooth_edge : register(s0);
#if WAY == 1
#define Tint 1
Texture2DArray<float2> film : register(t0);
float2 film_at(int2 at) { return film.Load(int4(from + clamp(at, 0, size - 1), 0, 0)) * scale; }
#else
#define Tint 0
Texture2DArray<float> film : register(t0);
float2 film_at(int2 at) { return float2(film.Load(int4(from + clamp(at, 0, size - 1), 0, 0)) * scale, 0); }
#endif
Texture2D<float4> rows : register(t1);
Texture2D<float4> curve : register(t2);
RWTexture2D<float4> to : register(u0);
RWTexture2D<unorm float4> done_to : register(u0);

static const int Around = 2, All = Around * 2 + 1, Bands = 8, Steps = 64;
// The square of a difference is so small that sixteen bits hold it better this much larger.
static const float Larger = 1024;
// Noise is looked for between these, of all from black to white.
static const float Least = .15 / 255, Most = 6. / 255;

// The mean of ten by two dots, and how much they differ. Colour has two numbers, whose differences count together.
[numthreads(8, 8, 1)]
void across(uint3 id : SV_DispatchThreadID) {
    uint2 all; to.GetDimensions(all.x, all.y);
    const int2 at = int2(id.x * 4, id.y);
    if (any(at >= (int2)all)) return;
    const float2 middle = film_at((at + int2(-Around, 0)) * 2);
    float2 sums[All + 3], squares[All + 3];
    [unroll] for (int i = 0; i < All + 3; i++) {
        sums[i] = squares[i] = 0;
        [unroll] for (int n = 0; n < 4; n++) { const float2 v = film_at((at + int2(i - Around, 0)) * 2 + int2(n & 1, n >> 1)) - middle; sums[i] += v; squares[i] += v * v; }
    }
    [unroll] for (int k = 0; k < 4; k++) {
        float2 sum = 0, square = 0;
        [unroll] for (int i = k; i < k + All; i++) { sum += sums[i]; square += squares[i]; }
        sum /= All * 4; square = max(square / (All * 4) - sum * sum, 0) * Larger;
        to[uint2(at.x + k, at.y)] = Tint ? float4(middle + sum, square.x + square.y, 0) : float4(middle.x + sum.x, square.x, 0, 0);
    }
}

// The calmest of four places in each part of the picture: how bright it is, and how much it differs.
[numthreads(8, 8, 1)]
void cells(uint3 id : SV_DispatchThreadID) {
    uint2 parts, all; to.GetDimensions(parts.x, parts.y); rows.GetDimensions(all.x, all.y);
    if (any(id.xy >= parts)) return;
    float2 best = float2(0, 1);
    [unroll] for (int n = 0; n < 4; n++) {
        const int2 place = (int2)((id.xy + float2(n & 1, n >> 1) * .5 + .25) * all / parts);
        float2 middle = 0, sum = 0; float inner = 0, square = 0;
        [unroll] for (int j = -Around; j <= Around; j++) {
            const float3 row = rows.Load(int3(place.x, clamp(place.y + j, 0, (int)all.y - 1), 0)).rgb;
            const float2 mean = Tint ? row.rg : float2(row.r, 0);
            if (j == -Around) middle = mean;
            sum += mean - middle; square += dot(mean - middle, mean - middle); inner += Tint ? row.b : row.g;
        }
        sum /= All;
        const float apart = sqrt(max(inner / All / Larger + square / All - dot(sum, sum), 0));
        if (apart < best.y) best = float2(Tint ? .5 : middle.x + sum.x, apart);
    }
    to[id.xy] = float4(best, 0, 0);
}

// How strong the noise is in each of eight bands of brightness.
static const float Finest = .1 / 255, Octaves = 7;      // from there to 128 times as much, in 64 steps
groupshared uint counts[(Bands + 1) * Steps];           // of each band, and of all
groupshared uint sums[Bands + 1];
float calmest(uint band) {
    const float wanted = sums[band] * .15;
    float before = 0, found = 0;
    bool is_found = false;
    [loop] for (int i = 0; i < Steps && !is_found; i++) {
        const float here = counts[band * Steps + i], now = before + here;
        if (now >= wanted && here > 0) { found = Finest * exp2((i + (wanted - before) / here) * Octaves / Steps); is_found = true; }
        before = now;
    }
    return found;
}
[numthreads(64, 1, 1)]
void noise(uint3 id : SV_GroupThreadID) {
    [unroll] for (int n = 0; n < Bands + 1; n++) counts[n * Steps + id.x] = 0;
    if (id.x <= (uint)Bands) sums[id.x] = 0;
    GroupMemoryBarrierWithGroupSync();
    uint2 parts; rows.GetDimensions(parts.x, parts.y);
    if (id.x < parts.x) [loop] for (uint y = 0; y < parts.y; y++) {
        const float2 cell = rows.Load(int3(id.x, y, 0)).rg;
        // Black bars, and what is as white as it gets, have none.
        if (cell.y > Least && cell.x > .02 && cell.x < .98) {
            const int step_ = clamp((int)(log2(cell.y / Finest) * Steps / Octaves), 0, Steps - 1), band = clamp((int)(cell.x * Bands), 0, Bands - 1);
            InterlockedAdd(counts[band * Steps + step_], 1); InterlockedAdd(counts[Bands * Steps + step_], 1);
            InterlockedAdd(sums[band], 1); InterlockedAdd(sums[Bands], 1);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (id.x >= (uint)Bands) return;
    float found = 0;
    if (sums[Bands] >= 24) {
        const float all = calmest(Bands);
        [unroll] for (int k = 0; k < 3; k++) {
            // At both ends the band beside it is the last one itself.
            const uint one = clamp((int)id.x + k - 1, 0, Bands - 1);
            const float count = sums[one];
            // A band with few parts goes by all of them. One in which everything has a pattern would take that for noise, so there is a limit.
            const float own = count > 0 ? calmest(one) : all;
            found += min(lerp(all, own, min(1, count / 80)), all * 1.5) * (k == 1 ? .5 : .25);
        }
    }
    // The calmest of four, and of those the calmest: noise as a whole is a quarter stronger.
    to[uint2(id.x, 0)] = min(found * 1.25, Most);
}

// How much of the film stays, and what takes the place of the rest.
[numthreads(8, 8, 1)]
void share(uint3 id : SV_DispatchThreadID) {
    uint2 size_; to.GetDimensions(size_.x, size_.y);
    const int2 at = int2(id.x, id.y * 4);
    if (any(at >= (int2)size_)) return;
    float3 all[All + 3];
    [unroll] for (int n = 0; n < All + 3; n++) all[n] = rows.Load(int3(at.x, clamp(at.y + n - Around, 0, (int)size_.y - 1), 0)).rgb;
    const float2 middle = Tint ? all[3].rg : float2(all[3].r, 0);
    [unroll] for (int k = 0; k < 4; k++) {
        float2 sum = 0; float inner = 0, square = 0;
        [unroll] for (int i = k; i < k + All; i++) {
            const float2 d = (Tint ? all[i].rg : float2(all[i].r, 0)) - middle;
            sum += d; square += dot(d, d); inner += Tint ? all[i].b : all[i].g;
        }
        sum /= All;
        const float2 mean = middle + sum;
        const float apart = max(inner / All / Larger + square / All - dot(sum, sum), 0), place = clamp((Tint ? .5 : mean.x) * Bands - .5, 0, Bands - 1.);
        const uint low = min((uint)place, (uint)(Bands - 2));
        const float noise_ = lerp(curve.Load(int3(low, 0, 0)).r, curve.Load(int3(low + 1, 0, 0)).r, place - low);
        // A tenth of it stays everywhere, or skin and cloth would look like plastic.
        const float stays = noise_ > 0 ? max(1 - 2 * noise_ * noise_ / max(apart, 1e-9), .1) : 1;
        to[uint2(at.x, at.y + k)] = Tint ? float4(mean * (1 - stays), stays, 0) : float4(mean.x * (1 - stays), stays, 0, 0);
    }
}

// Each dot goes by the mean of what all the squares say that it is in, so nothing begins or ends with an edge.
void spread_by(int2 one, int2 way) {
    uint2 size_; to.GetDimensions(size_.x, size_.y);
    if (any(one >= (int2)size_)) return;
    float3 all[All + 3];
    [unroll] for (int n = 0; n < All + 3; n++) all[n] = rows.Load(int3(clamp(one + way * (n - Around), 0, (int2)size_ - 1), 0)).rgb;
    [unroll] for (int k = 0; k < 4; k++) to[one + way * k] = float4((all[k] + all[k + 1] + all[k + 2] + all[k + 3] + all[k + 4]) / All, 0);
}
[numthreads(8, 8, 1)]
void spread(uint3 id : SV_DispatchThreadID) { spread_by(int2(id.x * 4, id.y), int2(1, 0)); }
[numthreads(8, 8, 1)]
void spread_down(uint3 id : SV_DispatchThreadID) { spread_by(int2(id.x, id.y * 4), int2(0, 1)); }
[numthreads(8, 8, 1)]
void done(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= size)) return;
    uint2 half_; rows.GetDimensions(half_.x, half_.y);
    const float3 part = rows.SampleLevel(smooth_edge, (id.xy + .5) / 2 / half_, 0).rgb;
    const float2 own = film_at(id.xy);
    done_to[id.xy] = Tint ? float4(part.rg + part.b * own, 0, 1) : float4(part.r + part.g * own.r, 0, 0, 1);
}
