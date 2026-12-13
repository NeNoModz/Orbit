// Aurora experimental output transform. Operate before the existing dither.
// Apply one gain to all channels to preserve RGB ratios. The peak response
// above k is k + (1-k)*(p-k)/(1-k+p-k), continuous with unit slope at k.
float AuroraGain(float peak)
{
    const float knee = 0.94f;
    const float span = 1.0f - knee;
    float excess = max(0.0f, peak - knee);
    float mapped = knee + span * (excess / (span + excess));
    return peak > knee ? mapped / max(peak, knee) : 1.0f;
}

#ifndef AURORA_CPU_TEST
float4 AuroraOutput(float3 rgb, float alpha, float3 amplitude, float noise, bool bounded)
{
    float peak = max(rgb.x, max(rgb.y, rgb.z));
    float3 signal = bounded ? rgb * AuroraGain(peak) : rgb;
    float4 pixel = float4(mad(amplitude, noise, signal), alpha);
    return bounded ? saturate(pixel) : pixel;
}
#endif
