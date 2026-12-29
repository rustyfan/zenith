import brdf.bxdf;
import brdf.hair_marschner;
import brdf.ibl_sampling;
import common.math_constants;
import brdf.clearcoat;

struct BxdfCase {
    HairParameters hair;
    float4 angles;
    float4 surface;
};
func validate_bxdf(BxdfCase c) -> float4 {
    let n = float3(0.0, 0.0, 1.0);
    let v = float3(sqrt(max(0.0, 1.0 - c.surface.x * c.surface.x)), 0.0, c.surface.x);
    let l = float3(0.0, sqrt(max(0.0, 1.0 - c.surface.y * c.surface.y)), c.surface.y);
    return float4(evaluate_hair_angles(c.hair, c.angles.x, c.angles.y, c.angles.z, 15, uint(c.angles.w), 1),
        evaluate_clearcoat(n, v, l, c.surface.z));
}

func validate_fiber(BxdfCase c) -> float4 {
    let tangent = float3(0.0, 0.0, 1.0);
    let ti = c.angles.x;
    let to = c.angles.y;
    let phi = c.angles.z;
    let wi = float3(cos(ti), 0.0, sin(ti));
    let v = float3(cos(to) * cos(phi), cos(to) * sin(phi), sin(to));
    let fiber = HairBxDF(c.hair, tangent, v, 15, uint(c.angles.w), 1);
    float errors = 0.0;
    float3 mean = 0.0;
    for (uint i = 0; i < 64; i++) {
        let u = float2((float(i) + 0.5) / 64.0, hammersley(i, 64).y);
        let sampled = fiber.sample(BxDFSampleInput(u, 0.0));
        let density = fiber.pdf(BxDFQuery(sampled.direction));
        if (!all(isfinite(sampled.direction)) || abs(dot(sampled.direction, sampled.direction) - 1.0) > 1e-5
            || sampled.pdf != density || abs(4.0 * PI * density - 1.0) > 1e-6) {
            errors += 1.0;
        }
        mean += sampled.direction / 64.0;
    }
    if (length(mean) > 0.01) { errors += 1.0; }
    return float4(evaluate_direct(fiber, wi, float3(1.0)), errors);
}
