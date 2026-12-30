import brdf.ibl_sampling;
import raytracing.environment;

struct Root {
    float* cdf;
    float4* results;
    uint size;
};
#include "zenith_root.slang"

[shader("compute")]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    let n = root.size;
    if (any(id.xy >= n)) { return; }
    let row = id.z * n + id.y;
    let index = row * n + id.x;
    let map = EnvironmentDistribution(root.cdf, n);
    if (!map.available()) {
        root.results[index] = 0.0;
        return;
    }
    let direction = cubemap_direction(id.z, (float2(id.xy) + 0.5) / float(n));
    float2 u = (float2(id.x, row) + 0.5) / float2(n, 6u * n);
    if (index == 0) { u = 0.0; }
    if (index == 6u * n * n - 1u) { u = asfloat(0x3f7fffffu); }
    let sample = map.sample(u);
    root.results[index] = float4(map.pdf(direction), sample.pdf, map.pdf(sample.direction), root.cdf[6u*n]);
}
