import zenith_bindings;
import brdf.bxdf;
import brdf.opaque;
import brdf.clearcoat;
import raytracing.scene;
import raytracing.surface_bxdf;
import raytracing.ray_query;
import shading.sh;

struct SurfaceLighting {
    float4* sh;
    BrdfTables tables;
    float ao;
    tex specular;
    sampler linear_sampler;
    uint debug_mode;
    float3 direction_to_light;
    float3 light_radiance;
    float max_mip;
    bool furnace;
    bool multiple_scattering;
    float sky_intensity;
    float3 position;
    RayTracingInstance* instances;
    uint64_t acceleration;
    float ray_bias;
    bool shadows_enabled;
};
struct ShadingResult { float3 direct; float3 indirect; };

func surface_environment(SurfaceLighting lighting, float3 direction, float roughness) -> float3 {
    TextureCube<float4> environment = ResourceDescriptorHeap[NonUniformResourceIndex(lighting.specular)];
    SamplerState sampler = SamplerDescriptorHeap[NonUniformResourceIndex(lighting.linear_sampler)];
    return environment.SampleLevel(sampler, direction, roughness * lighting.max_mip).rgb * lighting.sky_intensity;
}

func reflected_radiance(SurfaceLighting lighting, float3 direction, PathTracingSurface surface) -> float3 {
    let v = -direction;
    let base = surface.opaque_bxdf(v, lighting.tables, lighting.multiple_scattering);
    let reflected = surface_environment(lighting, reflect(direction, base.n), base.roughness);
    let diffuse = evaluate_diffuse_sh(lighting.sh, base.n) * lighting.sky_intensity;
    var indirect = base.energy.environment(reflected, diffuse, 1.0);
    let l = lighting.direction_to_light;
    float3 direct;
    if (surface.coat_weight > 0.0) {
        let coat = surface.coated_bxdf(base);
        let coat_radiance = surface_environment(lighting, reflect(direction, coat.n), coat.roughness);
        indirect = coat.environment(indirect, coat_radiance);
        direct = evaluate_direct(coat, l, lighting.light_radiance);
    } else {
        direct = evaluate_direct(base, l, lighting.light_radiance);
    }
    if (lighting.shadows_enabled && any(direct > 0.0)) {
        direct *= ray_visibility(lighting.acceleration, surface.position, surface.geometric_normal, l, lighting.ray_bias, 1e30);
    }
    return surface.emissive + indirect + direct;
}

func surface_reflection(SurfaceLighting lighting, float3 n, float3 v, float roughness) -> float3 {
    if (lighting.furnace) { return 1.0; }
    let direction = reflect(-v, n);
    let environment = surface_environment(lighting, direction, roughness);
#ifdef ZENITH_CAPTURE
    return environment;
#else
    if (lighting.acceleration == 0 || roughness >= 0.6) { return environment; }
    RayDesc ray;
    ray.Origin = lighting.position + n * lighting.ray_bias;
    ray.Direction = direction;
    ray.TMin = 0.0;
    ray.TMax = 1e30;
    RaytracingAccelerationStructure scene = RaytracingAccelerationStructure(lighting.acceleration);
    RayQuery<RAY_FLAG_FORCE_OPAQUE> query;
    query.TraceRayInline(scene, RAY_FLAG_NONE, 0xff, ray);
    while (query.Proceed()) {}
    if (query.CommittedStatus() != COMMITTED_TRIANGLE_HIT) { return environment; }
    let surface = load_opaque_surface(lighting.instances, query.CommittedInstanceID(), query.CommittedPrimitiveIndex(),
        query.CommittedTriangleBarycentrics(), direction);
    let local = reflected_radiance(lighting, direction, surface);
    // One local ray supplies sharp reflections; rough surfaces blend toward the prefiltered environment.
    return lerp(local, environment, smoothstep(0.35, 0.6, roughness));
#endif
}
