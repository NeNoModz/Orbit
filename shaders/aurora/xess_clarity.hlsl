// Aurora XeSS clarity. Run once on the reconstructed scene, before the UI.
// Single-frame five-tap filter. No feedback, motion input or sample history.
cbuffer Settings : register(b0) {
    uint2 extent;
    float amount;
    uint linearHDR;
};
Texture2D<float4> scene : register(t0);
RWTexture2D<float4> destination : register(u0);

float luma(float3 rgb) {
    return dot(rgb, float3(0.2126, 0.7152, 0.0722));
}

float3 clarify(float3 rgb, float4 nearby, float strength, bool hdr) {
    float y = luma(rgb);
    float low = min(min(nearby.x, nearby.y), min(nearby.z, nearby.w));
    float high = max(max(nearby.x, nearby.y), max(nearby.z, nearby.w));

    // Make the change proportional to local contrast. Reject flat areas
    // and very dark noise, and ease off on high contrast silhouettes.
    float floorY = hdr ? 0.004 : 0.035;
    float contrast = (high - low) / (high + low + floorY);
    float weight = smoothstep(0.018, 0.085, contrast)
                 * (1.0 - 0.75 * smoothstep(0.48, 0.95, contrast));

    // A high-pass component bounded by the nearest local extremum in the
    // direction of the correction. Peaks, troughs and hard steps stay put.
    float detail = y - dot(nearby, float4(0.25, 0.25, 0.25, 0.25));
    float room = max(0.0, (detail > 0.0 ? high - y : y - low));
    float bound = min(room * 0.45, max(y, 0.0) * (hdr ? 0.16 : 0.09));
    float delta = clamp(detail * (hdr ? 1.35 : 1.0), -bound, bound);
    // One gain for the three channels preserves hue. Leave linear HDR
    // highlights above 1.0 intact for the game's subsequent tone map.
    float gain = 1.0 + strength * weight * delta / max(y, floorY);
    if (!hdr) {
        float peak = max(rgb.r, max(rgb.g, rgb.b));
        gain = min(gain, rcp(max(peak, 0.001)));
    }
    return rgb * gain;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (any(p >= extent)) return;
    uint2 prev = max(p, 1u) - 1u;
    uint2 next = min(p + 1u, extent - 1u);
    float4 center = scene.Load(int3(p, 0));
    float4 neighbors = float4(
        luma(scene.Load(int3(prev.x, p.y, 0)).rgb),
        luma(scene.Load(int3(next.x, p.y, 0)).rgb),
        luma(scene.Load(int3(p.x, prev.y, 0)).rgb),
        luma(scene.Load(int3(p.x, next.y, 0)).rgb));
    destination[p] = float4(clarify(center.rgb, neighbors, amount, linearHDR != 0), center.a);
}
