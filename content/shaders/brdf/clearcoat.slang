import brdf.brdf;
import brdf.bxdf;
import brdf.ibl_sampling;
import brdf.opaque;
import brdf.surface_sampling;

func coat_albedo(float2 integral) -> float {
    return saturate(0.04 * integral.x + integral.y);
}

func coat_transmission(float weight, float2 integral) -> float {
    return 1.0 - weight * coat_albedo(integral);
}

func evaluate_clearcoat(float3 n, float3 v, float3 l, float roughness) -> float {
    let nv = dot(n, v);
    let nl = dot(n, l);
    if (nv <= 0.0 || nl <= 0.0 || dot(v + l, v + l) < 1e-8) { return 0.0; }
    let h = normalize(v + l);
    let alpha = roughness * roughness;
    return fresnel_schlick_appro(float3(0.04), l, h).x
        * ndf_ggx(n, h, alpha * alpha) * vis_smith_ggx(nv, nl, alpha);
}

struct ClearCoatInput {
    float3 normal;
    float weight;
    float roughness;
};

struct ClearCoatBxDF : IBxDF {
    OpaqueBxDF base;
    float3 n;
    float weight;
    float roughness;
    float reflectance;
    float base_transmission;

    static func new(OpaqueBxDF base, ClearCoatInput coat) -> ClearCoatBxDF {
        let weight = saturate(coat.weight);
        let roughness = clamp(coat.roughness, MIN_ROUGHNESS, 1.0);
        let view = base.tables.integral(saturate(dot(coat.normal, base.v)), roughness);
        let average = base.tables.hemispherical(roughness);
        let reflectance = weight * coat_albedo(view);
        let transmission = (1.0 - reflectance) * coat_transmission(weight, average);
        return ClearCoatBxDF(base, coat.normal, weight, roughness, reflectance, transmission);
    }

    func eval_base(BxDFQuery query) -> float3 {
        let light = base.tables.integral(saturate(dot(n, query.wi)), roughness);
        return base.eval(query) * ((1.0 - reflectance) * coat_transmission(weight, light));
    }

    func eval_coat(BxDFQuery query) -> float3 {
        return weight * evaluate_clearcoat(n, base.v, query.wi, roughness) * saturate(dot(n, query.wi));
    }

    func eval(BxDFQuery query) -> float3 {
        return eval_base(query) + eval_coat(query);
    }

    func environment(float3 base_radiance, float3 coat_radiance) -> float3 {
        return base_radiance * base_transmission + coat_radiance * reflectance;
    }

    func mixture() -> SurfaceMixture {
        let coat_energy = dot(n, base.v) > 0.0 ? reflectance : 0.0;
        let weights = float3(base.sampling_weights() * base_transmission, coat_energy);
        return SurfaceMixture(base.reflection(), GgxReflection(n, roughness * roughness), weights);
    }

    func sample(BxDFSampleInput input) -> BxDFSample {
        return mixture().sample(base.v, input);
    }

    func pdf(BxDFQuery query) -> float {
        return mixture().pdf(base.v, query.wi);
    }
};
