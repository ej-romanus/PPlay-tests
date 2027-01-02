// What the viewer's shaders need besides themselves: the picture at the size of the screen, as light, and moved by less than a dot (metal-support.metal).
cbuffer Filed : register(b1) { int2 from; float2 held; float2 by; uint taps, lit; };
Texture2D<float4> picture : register(t0);
Buffer<float> numbers : register(t1);       // for each dot: where the ones begin that go into it, between which it stays, and how much each counts

float4 to_lit(float4 v) { const float4 a = abs(v); return a > 0 ? sign(v) * pow(max(a, 1e-7), 2.2) : 0; }
float4 from_lit(float4 v) { const float4 a = abs(v); return a > 0 ? sign(v) * pow(max(a, 1e-7), 1 / 2.2) : 0; }

// WAY 0 is across, and 1 down. `lit` bit 1 converts input to linear light (gamma 2.2), bit 2 converts output back.
float4 sized(float4 pos : SV_Position) : SV_Target {
    const int2 to = (int2)pos.xy, one = WAY ? int2(0, 1) : int2(1, 0);
    const int row = (WAY ? to.y : to.x) * ((int)taps + 3);
    const int2 first = from + (WAY ? int2(to.x, 0) : int2(0, to.y)) + one * (int)numbers[row];
    const float2 inner = float2(numbers[row + 1], numbers[row + 2]);
    float4 sum = 0, least = 1e6, most = -1e6;
    [loop] for (int i = 0; i < (int)taps; i++) {
        float4 v = picture.Load(int3(first + one * i, 0));
        if (lit & 1) v = to_lit(v);
        sum += v * numbers[row + 3 + i];
        if (i >= inner.x && i <= inner.y) { least = min(least, v); most = max(most, v); }
    }
    float4 out_ = held.x == 0 && held.y == 0 ? sum : lerp(sum, clamp(sum, least, most), sum < least ? max(held.x, held.y) : held.x);
    if (lit & 2) out_ = from_lit(out_);
    return out_;
}

// For shaders that want to work with light, or with light bent so that edges keep their shape.
static const float Bend = 6.5, Middle = .75, Low = .003637, Span = .989114;
float4 to_light(float4 pos : SV_Position) : SV_Target { return float4(pow(max(picture.Load(int3(pos.xy, 0)).rgb, 0), 2.4), 1); }
float4 from_light(float4 pos : SV_Position) : SV_Target { return float4(pow(max(picture.Load(int3(pos.xy, 0)).rgb, 0), 1 / 2.4), 1); }
float4 to_sigmoid(float4 pos : SV_Position) : SV_Target {
    const float3 light = pow(saturate(picture.Load(int3(pos.xy, 0)).rgb), 2.4);
    return float4(Middle - log(1 / (light * Span + Low) - 1) / Bend, 1);
}
float4 from_sigmoid(float4 pos : SV_Position) : SV_Target {
    const float3 light = (1 / (1 + exp(Bend * (Middle - picture.Load(int3(pos.xy, 0)).rgb))) - Low) / Span;
    return float4(pow(max(light, 0), 1 / 2.4), 1);
}

float4 curve(float t) { return float4(((-.5 * t + 1) * t - .5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + .5) * t, (.5 * t - .5) * t * t); }
float4 moved(float4 pos : SV_Position) : SV_Target {
    const float2 at = floor(pos.xy) + by, base = floor(at);
    const float4 across = curve(at.x - base.x), down = curve(at.y - base.y);
    int2 last; picture.GetDimensions(last.x, last.y);
    float4 sum = 0;
    [unroll] for (int j = 0; j < 4; j++) [unroll] for (int i = 0; i < 4; i++) sum += picture.Load(int3(clamp((int2)base + int2(i - 1, j - 1), 0, last - 1), 0)) * (across[i] * down[j]);
    return sum;
}
