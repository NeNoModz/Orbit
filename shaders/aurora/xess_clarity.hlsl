// Aurora XeSS clarity. Run once on the reconstructed scene, before the UI.
// Single-frame five-tap filter. No feedback, motion input or sample history.
cbuffer Settings : register(b0) {
    uint2 extent;
    float amount;
    uint linearHDR;
    float maximumValue;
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
    // Scene-referred reconstruction can contain signed values. Keep the
    // denominator positive even if the opposing neighbors cancel.
    float contrast = (high - low) / (abs(high) + abs(low) + floorY);
    float weight = smoothstep(0.018, 0.085, contrast)
                 * (1.0 - 0.75 * smoothstep(0.48, 0.95, contrast));

    // A high-pass component bounded by the nearest local extremum in the
    // direction of the correction. Peaks, troughs and hard steps stay put.
#ifdef AURORA_DIRECTIONAL
    // Concentrate the correction along a coherent soft edge. The two
    // opposing pairs are already available, so no extra texture reads.
    float2 gradient = abs(nearby.xz - nearby.yw);
    float gx = gradient.x;
    float gy = gradient.y;
    float axis = (gx - gy) / (gx + gy + floorY);
    float horizontal = 0.5 + 0.35 * axis;
    float localMean = lerp(0.5 * (nearby.z + nearby.w),
                           0.5 * (nearby.x + nearby.y), horizontal);
    float baseDetail = y - dot(nearby, float4(0.25, 0.25, 0.25, 0.25));
    float edgeDetail = y - localMean;
    // Keep the directional correction continuous as the isotropic detail
    // crosses zero. A sign branch here can amplify rounding differences
    // into a visible correction at cancelling horizontal/vertical edges.
    float allowance = 0.7 * abs(baseDetail);
    float detail = clamp(edgeDetail, baseDetail - allowance, baseDetail + allowance);
#else
    float detail = y - dot(nearby, float4(0.25, 0.25, 0.25, 0.25));
#endif
    float room = max(0.0, (detail > 0.0 ? high - y : y - low));
    float bound = min(room * 0.45, max(y, 0.0) * (hdr ? 0.16 : 0.09));
    float delta = clamp(detail * (hdr ? 1.35 : 1.0), -bound, bound);
    // One gain for the three channels preserves hue. Leave linear HDR
    // highlights above 1.0 intact for the game's subsequent tone map.
    float gain = 1.0 + strength * weight * delta / max(y, floorY);
    if (!hdr) {
        float peak = max(rgb.r, max(rgb.g, rgb.b));
        gain = min(gain, rcp(max(peak, 0.001)));
    } else {
        // Restrict amplification to the destination's finite channel
        // range. Preserve valid source peaks when a packed format's
        // channels have different limits, including at strength zero.
        float peakMagnitude = max(abs(rgb.r), max(abs(rgb.g), abs(rgb.b)));
        float allowedGain = max(1.0, maximumValue / max(peakMagnitude, 0.001));
        gain = min(gain, allowedGain);
    }
    return rgb * gain;
}

#ifdef AURORA_SHARED_SAMPLES
// A group needs its 8x8 centers plus four eight-sample borders. Corners
// are unused by the cross filter. Each center still keeps full RGBA in
// registers, while the group shares only luminance (400 bytes total).
groupshared float tile[10][10];
#endif

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID, uint3 local : SV_GroupThreadID) {
    uint2 p = id.xy;
#ifdef AURORA_SHARED_SAMPLES
    // Every lane, including padding at the image edges, must reach the
    // barrier. Clamp loads first and skip only the out-of-bounds stores.
    uint2 sampleAt = min(p, extent - 1u);
    float4 center = scene.Load(int3(sampleAt, 0));
    uint2 t = local.xy + 1u;
    tile[t.y][t.x] = luma(center.rgb);
    if (local.x == 0u) {
        uint x = max(p.x, 1u) - 1u;
        tile[t.y][0] = luma(scene.Load(int3(x, sampleAt.y, 0)).rgb);
    }
    if (local.x == 7u) {
        uint x = min(p.x + 1u, extent.x - 1u);
        tile[t.y][9] = luma(scene.Load(int3(x, sampleAt.y, 0)).rgb);
    }
    if (local.y == 0u) {
        uint y = max(p.y, 1u) - 1u;
        tile[0][t.x] = luma(scene.Load(int3(sampleAt.x, y, 0)).rgb);
    }
    if (local.y == 7u) {
        uint y = min(p.y + 1u, extent.y - 1u);
        tile[9][t.x] = luma(scene.Load(int3(sampleAt.x, y, 0)).rgb);
    }
    GroupMemoryBarrierWithGroupSync();
    if (any(p >= extent)) return;
    float4 neighbors = float4(
        tile[t.y][t.x - 1u], tile[t.y][t.x + 1u],
        tile[t.y - 1u][t.x], tile[t.y + 1u][t.x]);
#else
    if (any(p >= extent)) return;
    uint2 prev = max(p, 1u) - 1u;
    uint2 next = min(p + 1u, extent - 1u);
    float4 center = scene.Load(int3(p, 0));
    float4 neighbors = float4(
        luma(scene.Load(int3(prev.x, p.y, 0)).rgb),
        luma(scene.Load(int3(next.x, p.y, 0)).rgb),
        luma(scene.Load(int3(p.x, prev.y, 0)).rgb),
        luma(scene.Load(int3(p.x, next.y, 0)).rgb));
#endif
    destination[p] = float4(clarify(center.rgb, neighbors, amount, linearHDR != 0), center.a);
}
