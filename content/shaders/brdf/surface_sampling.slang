import brdf.brdf;
import brdf.bxdf;
import common.math_constants;

// Dupuy and Benyoub, Sampling Visible GGX Normals with Spherical Caps (2023).
func sample_ggx_vndf(float3 local_v, float2 azimuth, float u, float alpha) -> float3 {
    let stretched = normalize(float3(alpha * local_v.xy, local_v.z));
    let height = (1.0 - u) * (1.0 + stretched.z);
    let z = height - stretched.z;
    let disk = sqrt(saturate(1.0 - z * z)) * azimuth;
    return normalize(float3(alpha * (stretched.xy + disk), height));
}

struct GgxReflection {
    float3 n;
    float alpha;

    func pdf(float3 v, float3 l) -> float {
        let nov = dot(n, v);
        if (nov <= 0.0 || dot(n, l) <= 0.0 || dot(l + v, l + v) <= 1e-8) { return 0.0; }
        let h = normalize(l + v);
        let alpha2 = alpha * alpha;
        // D(h) * G1(v) / (4 * NoV), cancelling NoV before division at grazing angles.
        let projected = sqrt(alpha2 + (1.0 - alpha2) * nov * nov);
        return ndf_ggx(n, h, alpha2) * (0.5 / (nov + projected));
    }
};

// Cosine, base GGX and optional coat GGX share a single solid-angle density.
struct SurfaceMixture {
    GgxReflection base;
    GgxReflection coat;
    float3 weights;

    func pdf(float3 v, float3 l) -> float {
        let total = weights.x + weights.y + weights.z;
        let nol = dot(base.n, l);
        if (dot(base.n, v) <= 0.0 || nol <= 0.0 || total <= 0.0) { return 0.0; }
        float density = weights.x * nol * ONE_OVER_PI + weights.y * base.pdf(v, l);
        if (weights.z > 0.0) { density += weights.z * coat.pdf(v, l); }
        return density / total;
    }

    func sample(float3 v, BxDFSampleInput input) -> BxDFSample {
        let rejected = BxDFSample(float3(0.0), 0.0);
        let total = weights.x + weights.y + weights.z;
        if (dot(base.n, v) <= 0.0 || total <= 0.0) { return rejected; }
        let choice = input.component * total;
        let ggx = choice < weights.x + weights.y ? base : coat;
        let basis = build_orthonormal_basis(ggx.n);
        let phi = 2.0 * PI * input.uv.x;
        let azimuth = float2(cos(phi), sin(phi));
        let u = input.uv.y;
        float3 l;
        if (choice < weights.x) {
            l = mul(basis, float3(sqrt(u) * azimuth, sqrt(1.0 - u)));
        } else {
            let h = sample_ggx_vndf(mul(v, basis), azimuth, u, ggx.alpha);
            l = reflect(-v, mul(basis, h));
            if (dot(ggx.n, l) <= 0.0) { return rejected; }
        }
        let density = pdf(v, l);
        return density > 0.0 ? BxDFSample(l, density) : rejected;
    }
};
