import zenith_bindings;
import brdf.ibl_sampling;
import raytracing.environment;

struct Root {
    float* cdf;
    tex skybox;
    sampler sampler;
    uint size;
};
#include "zenith_root.slang"

// Split the projected texel along its diagonal. On the unit-distance face
// the scalar triple product of either triangle is exactly step^2.
func triangle_angle(float3 a, float3 b, float3 c, float determinant) -> float {
    let la = length(a);
    let lb = length(b);
    let lc = length(c);
    let denom = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
    return 2.0 * atan2(determinant, denom);
}

func texel_solid_angle(float2 xy, float step) -> float {
    let a = float3(xy * step - 1.0, 1.0);
    let b = a + float3(step, 0.0, 0.0);
    let c = a + float3(step, step, 0.0);
    let d = a + float3(0.0, step, 0.0);
    return triangle_angle(a, b, c, step * step) + triangle_angle(a, c, d, step * step);
}

[shader("compute")]
[numthreads(32, 1, 1)]
void columns(uint3 id : SV_DispatchThreadID) {
    let size = root.size;
    if (id.x >= size) { return; }
    TextureCube<float4> sky = ResourceDescriptorHeap[NonUniformResourceIndex(root.skybox)];
    SamplerState s = SamplerDescriptorHeap[NonUniformResourceIndex(root.sampler)];
    let start = environment_columns_offset(size, id.y * size + id.x);
    float sum = 0.0;
    root.cdf[start] = 0.0;
    for (uint x = 0; x < size; ++x) {
        let xy = float2(x, id.x);
        let wi = cubemap_direction(id.y, (xy + 0.5) / float(size));
        let y = dot(sky.SampleLevel(s, wi, 0.0).rgb, float3(0.2126, 0.7152, 0.0722));
        sum += max(y, 0.0) * texel_solid_angle(xy, 2.0 / float(size));
        root.cdf[start + x + 1u] = sum;
    }
}

[shader("compute")]
[numthreads(1, 1, 1)]
void rows() {
    float sum = 0.0;
    root.cdf[0] = 0.0;
    for (uint row = 0; row < 6u * root.size; ++row) {
        sum += root.cdf[environment_columns_offset(root.size, row) + root.size];
        root.cdf[row + 1u] = sum;
    }
}
