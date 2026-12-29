// World-space unit directions point away from the interaction.
struct BxDFQuery {
    float3 wi;
};

// Independent variates in [0, 1). The component selects a lobe in a mixture.
struct BxDFSampleInput {
    float2 uv;
    float component;
};

struct BxDFSample {
    float3 direction;
    float pdf;
};

interface IBxDF {
    // Scattering response per unit incident radiance, including each lobe's projection.
    func eval(BxDFQuery query) -> float3;
    // Rejected samples have zero direction and density. Densities are per steradian.
    func sample(BxDFSampleInput input) -> BxDFSample;
    func pdf(BxDFQuery query) -> float;
}

func evaluate_direct<T : IBxDF>(T bxdf, float3 wi, float3 radiance) -> float3 {
    return bxdf.eval(BxDFQuery(wi)) * radiance;
}
