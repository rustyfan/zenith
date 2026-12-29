import zenith_bindings;
import brdf.bxdf;
import brdf.ibl_sampling;

func shade_hair_environment<T : IBxDF>(T bxdf, tex skybox, sampler sampler_id,
    uint samples, bool furnace) -> float3 {
    TextureCube<float4> sky = ResourceDescriptorHeap[NonUniformResourceIndex(skybox)];
    SamplerState sampler = SamplerDescriptorHeap[NonUniformResourceIndex(sampler_id)];
    var environment = float3(0.0);
    for (uint i = 0; i < samples; i++) {
        let uv = float2((float(i) + 0.5) / float(samples), hammersley(i, samples).y);
        let sampled = bxdf.sample(BxDFSampleInput(uv, 0.0));
        if (sampled.pdf <= 0.0) { continue; }
        let incoming = furnace ? float3(1.0) : sky.SampleLevel(sampler, sampled.direction, 0).rgb;
        environment += evaluate_direct(bxdf, sampled.direction, incoming) / sampled.pdf;
    }
    return environment / float(samples);
}
