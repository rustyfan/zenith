import zenith_bindings;
import brdf.brdf;
import brdf.bxdf;
import brdf.clearcoat;
import brdf.ibl_sampling;
import brdf.opaque;
import common.math_constants;

struct TestCase { float4 material; float4 geometry; };
struct Root {
    TestCase* cases;
    float4* output;
    tex directional;
    tex average;
    sampler sampler;
    uint samples;
};
#include "zenith_root.slang"
groupshared float3 integrals[64];
groupshared float4 sampling_integrals[64];
groupshared float4 contract_errors[64];

func consistent_sample<T : IBxDF>(T bxdf, BxDFSample sampled) -> bool {
    let wi = sampled.direction;
    let density = bxdf.pdf(BxDFQuery(wi));
    if (sampled.pdf == 0.0) { return all(wi == 0.0) && density == 0.0; }
    return sampled.pdf > 0.0 && isfinite(sampled.pdf) && abs(dot(wi, wi) - 1.0) < 1e-5
        && abs(density - sampled.pdf) <= 1e-5 * sampled.pdf;
}

func check_surface_sampling(OpaqueBxDF base, uint lane) -> float4 {
    let input = BxDFSampleInput(hammersley(lane, 64), (float(lane) + 0.5) / 64.0);
    let coat_n = float3(0.6, 0.0, 0.8);
    let coat = ClearCoatBxDF.new(base, ClearCoatInput(coat_n, 0.75, 1.0));
    let uncoated = ClearCoatBxDF.new(base, ClearCoatInput(coat_n, 0.0, 1.0));
    let opaque_sample = base.sample(input);
    let coat_sample = coat.sample(input);
    let zero_coat_sample = uncoated.sample(input);
    let query = BxDFQuery(opaque_sample.direction);
    let same = all(opaque_sample.direction == zero_coat_sample.direction) && opaque_sample.pdf == zero_coat_sample.pdf
        && all(base.eval(query) == uncoated.eval(query));
    // At unit roughness the tilted coat's VNDF density is constant on its valid hemisphere.
    let weights = base.sampling_weights();
    let base_weight = (weights.x + weights.y) * coat.base_transmission;
    let coat_density = dot(coat_n, coat_sample.direction) > 0.0 ? ONE_OVER_PI * 0.5 / (1.0 + dot(coat_n, base.v)) : 0.0;
    let expected = (base_weight * base.pdf(BxDFQuery(coat_sample.direction)) + coat.reflectance * coat_density)
        / (base_weight + coat.reflectance);
    return float4(consistent_sample(base, opaque_sample) ? 0.0 : 1.0,
        consistent_sample(coat, coat_sample) ? 0.0 : 1.0, same ? 0.0 : 1.0,
        abs(coat_sample.pdf - expected) <= 1e-5 * max(1.0, expected) ? 0.0 : 1.0);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    let test = root.cases[group.x];
    let f0 = lerp(float3(0.04), test.material.xyz, test.material.w);
    let diffuse = (1.0 - test.material.w) * test.material.xyz;
    let roughness = max(test.geometry.x, MIN_ROUGHNESS);
    let alpha = roughness * roughness;
    let nov = test.geometry.y;
    let v = float3(sqrt(saturate(1.0 - nov * nov)), 0.0, nov);
    let n = float3(0.0, 0.0, 1.0);
    let tables = BrdfTables(root.directional, root.average, root.sampler);
    let average = tables.hemispherical(roughness);
    let view_integral = tables.integral(nov, roughness);
    let surface = OpaqueInput(n, v, test.material.xyz, test.material.w, roughness, float3(0.04), 1.0);
    let bxdf = OpaqueBxDF.new(surface, tables, true);
    let energy = bxdf.energy;
    contract_errors[lane] = check_surface_sampling(bxdf, lane);
    let sampling_normal = normalize(float3(0.3, -0.4, -0.5));
    let sampling_v = mul(build_orthonormal_basis(sampling_normal), v);
    let sampling_bxdf = OpaqueBxDF(sampling_normal, sampling_v, 1.0, f0, energy, tables);
    let weights = bxdf.sampling_weights();
    let total = weights.x + weights.y;
    let cosine_probability = total > 0.0 ? weights.x / total : 0.0;
    float3 integral = 0.0;
    float4 sampling_integral = 0.0;
    for (uint i = lane; i < root.samples; i += 64) {
        // Give each conditional integral the same resolution, then weight by its selection probability.
        let uv = hammersley(i / 2, root.samples / 2);
        let cosine_lobe = (i & 1) == 0;
        let probability = cosine_lobe ? cosine_probability : 1.0 - cosine_probability;
        let choice = cosine_lobe ? 0.5 * probability : 1.0 - 0.5 * probability;
        let sample = bxdf.sample(BxDFSampleInput(uv, choice));
        let l = sample.direction;
        if (sample.pdf > 0.0) {
            integral += bxdf.eval(BxDFQuery(l)) * (2.0 * probability / sample.pdf);
        }
        if (roughness == 1.0 && nov > 0.0) {
            let selector = (float(i) + 0.5) / float(root.samples);
            let sample = sampling_bxdf.sample(BxDFSampleInput(uv, selector));
            if (sample.pdf > 0.0) {
                let cosine = dot(sampling_normal, sample.direction);
                sampling_integral.xyz += float3(1.0, cosine, cosine * cosine);
                let expected_pdf = lerp(0.5 / (1.0 + nov), cosine, cosine_probability) * ONE_OVER_PI;
                sampling_integral.w += !all(isfinite(sample.direction)) || !isfinite(sample.pdf)
                    || cosine <= 0.0 || abs(dot(sample.direction, sample.direction) - 1.0) > 1e-5
                    || abs(sample.pdf - expected_pdf) > 1e-5 ? 1.0 : 0.0;
            } else {
                sampling_integral.w += any(sample.direction != 0.0) || sample.pdf != 0.0 ? 1.0 : 0.0;
            }
        }
    }
    integrals[lane] = integral / float(root.samples);
    sampling_integrals[lane] = sampling_integral / float(root.samples);
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0) {
        integral = 0.0;
        sampling_integral = 0.0;
        float4 errors = 0.0;
        for (uint j = 0; j < 64; j++) {
            errors += contract_errors[j];
            integral += integrals[j];
            sampling_integral += sampling_integrals[j];
        }
        let nol = test.geometry.z;
        let tangent = sqrt(saturate(1.0 - nol * nol));
        let l = float3(tangent * cos(test.geometry.w), tangent * sin(test.geometry.w), nol);
        let light_integral = tables.integral(nol, roughness);
        let reverse_energy = MicrofacetEnergy.new(f0, diffuse, light_integral, average);
        root.output[group.x * 7] = float4(integral, view_integral.x);
        root.output[group.x * 7 + 1] = float4(energy.environment(float3(1.0), float3(1.0), 1.0), view_integral.y);
        root.output[group.x * 7 + 2] = float4(bxdf.eval(BxDFQuery(l)) / max(nol, 1e-8), 1.0);
        root.output[group.x * 7 + 3] = float4(evaluate_microfacet_brdf(n, l, v, alpha, f0, reverse_energy, view_integral), 1.0);
        let smooth = MicrofacetEnergy.new(f0, diffuse, float2(1.0, 0.0), float2(1.0, 0.0));
        root.output[group.x * 7 + 4] = float4(smooth.evaluate(f0, float2(1.0, 0.0)), 1.0);
        root.output[group.x * 7 + 5] = sampling_integral;
        root.output[group.x * 7 + 6] = errors;
    }
}
