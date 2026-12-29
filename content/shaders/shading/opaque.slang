import brdf.bxdf;
import brdf.opaque;
import debug.debug;
import shading.sh;
import shading.surface;

func opaque_environment(OpaqueBxDF bxdf, SurfaceLighting lighting) -> float3 {
    if (lighting.furnace) {
        return bxdf.energy.environment(float3(1.0), float3(1.0), 1.0);
    }
    let reflection = surface_reflection(lighting, bxdf.n, bxdf.v, bxdf.roughness);
    let diffuse = evaluate_diffuse_sh(lighting.sh, bxdf.n) * lighting.sky_intensity;
    return bxdf.energy.environment(reflection, diffuse, lighting.ao);
}

func shade_opaque(OpaqueBxDF bxdf, SurfaceLighting lighting) -> ShadingResult {
    ShadingResult result;
    result.direct = 0.0;
    result.indirect = 0.0;
    if ((lighting.debug_mode & DebugMode.CoatOnly) != 0) { return result; }
    if (!lighting.furnace) {
        result.direct = evaluate_direct(bxdf, lighting.direction_to_light, lighting.light_radiance);
    }
    result.indirect = opaque_environment(bxdf, lighting);
    return result;
}
