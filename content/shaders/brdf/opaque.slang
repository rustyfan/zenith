import zenith_bindings;
import brdf.brdf;
import brdf.bxdf;
import brdf.ibl_sampling;
import brdf.surface_sampling;

struct BrdfTables {
    tex directional;
    tex average;
    sampler linear_sampler;

    func integral(float cosine, float roughness) -> float2 {
        Texture2D<float2> lut = ResourceDescriptorHeap[NonUniformResourceIndex(directional)];
        SamplerState state = SamplerDescriptorHeap[NonUniformResourceIndex(linear_sampler)];
        return lut.SampleLevel(state, brdf_lut_uv(cosine, roughness), 0.0);
    }

    func hemispherical(float roughness) -> float2 {
        Texture2D<float2> lut = ResourceDescriptorHeap[NonUniformResourceIndex(average)];
        SamplerState state = SamplerDescriptorHeap[NonUniformResourceIndex(linear_sampler)];
        return lut.SampleLevel(state, float2(0.5, roughness), 0.0);
    }
};

struct OpaqueInput {
    float3 n;
    float3 v;
    float3 base_color;
    float metallic;
    float roughness;
    float3 dielectric_f0;
    float specular_weight;
};

struct OpaqueBxDF : IBxDF {
    float3 n;
    float3 v;
    float roughness;
    float3 f0;
    MicrofacetEnergy energy;
    BrdfTables tables;

    static func new(OpaqueInput surface, BrdfTables tables, bool multiple_scattering, bool furnace = false) -> OpaqueBxDF {
        let roughness = clamp(surface.roughness, MIN_ROUGHNESS, 1.0);
        let metallic = saturate(surface.metallic);
        let color = furnace ? float3(1.0) : surface.base_color;
        let f0 = lerp(surface.dielectric_f0, color, metallic);
        let f90 = lerp(surface.specular_weight, 1.0, metallic);
        let diffuse = furnace ? float3(1.0) : (1.0 - metallic) * color;
        let view = tables.integral(saturate(dot(surface.n, surface.v)), roughness);
        let average = tables.hemispherical(roughness);
        var energy = MicrofacetEnergy.new(f0, diffuse, view, average, f90);
        if (!multiple_scattering) { energy.multiple_scattering = 0.0; }
        return OpaqueBxDF(surface.n, surface.v, roughness, f0, energy, tables);
    }

    func eval(BxDFQuery query) -> float3 {
        let nol = saturate(dot(n, query.wi));
        if (nol <= 0.0) { return 0.0; }
        let light = tables.integral(nol, roughness);
        return evaluate_microfacet_brdf(n, v, query.wi, roughness * roughness, f0, energy, light) * nol;
    }

    func sampling_weights() -> float2 {
        let y = float3(0.2126, 0.7152, 0.0722);
        // The broad multiple-scattering term shares the cosine proposal.
        return max(float2(dot(energy.diffuse + energy.multiple_scattering, y),
                          dot(energy.single_scattering, y)), 0.0);
    }

    func reflection() -> GgxReflection {
        return GgxReflection(n, roughness * roughness);
    }

    func mixture() -> SurfaceMixture {
        let ggx = reflection();
        return SurfaceMixture(ggx, ggx, float3(sampling_weights(), 0.0));
    }

    func sample(BxDFSampleInput input) -> BxDFSample {
        return mixture().sample(v, input);
    }

    func pdf(BxDFQuery query) -> float {
        return mixture().pdf(v, query.wi);
    }
};
