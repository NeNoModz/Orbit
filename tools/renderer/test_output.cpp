#include <algorithm>
#include <cassert>
#include <cmath>
#include <cstdio>
using std::max;
#define AURORA_CPU_TEST
#include "../../shaders/aurora/output.hlsli"

int main() {
    float last = 0;
    for (int i = 0; i <= 400000; ++i) {
        float x = i / 100000.f;
        float g = AuroraGain(x), y = g * x;
        assert(std::isfinite(g) && g > 0 && g <= 1.000001f);
        assert(y >= last - 2e-7f && y <= 1.0f);
        if (x <= .94f) assert(g == 1.0f);
        last = y;
    }
    assert(AuroraGain(-1.f) == 1.f);
    // A clamped white highlight loses this difference.
    assert(AuroraGain(1.1f) * 1.1f > AuroraGain(1.0f));
    std::puts("Output curve checks passed");
}
