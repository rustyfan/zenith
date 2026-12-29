import brdf.bxdf;
import brdf.clearcoat;
import debug.debug;
import shading.opaque;
import shading.surface;

func shade_clearcoat(ClearCoatBxDF bxdf, SurfaceLighting lighting) -> ShadingResult {
    let show_base = (lighting.debug_mode & DebugMode.CoatOnly) == 0;
    let show_coat = (lighting.debug_mode & DebugMode.BaseOnly) == 0;
    ShadingResult result;
    result.direct = 0.0;
    if (!lighting.furnace) {
        let query = BxDFQuery(lighting.direction_to_light);
        if (show_base && show_coat) {
            result.direct = evaluate_direct(bxdf, query.wi, lighting.light_radiance);
        } else if (show_base) {
            result.direct = bxdf.eval_base(query) * lighting.light_radiance;
        } else if (show_coat) {
            result.direct = bxdf.eval_coat(query) * lighting.light_radiance;
        }
    }
    float3 base = 0.0;
    float3 coat = 0.0;
    if (show_base) { base = opaque_environment(bxdf.base, lighting); }
    if (show_coat && bxdf.weight > 0.0) {
        coat = surface_reflection(lighting, bxdf.n, bxdf.base.v, bxdf.roughness);
    }
    result.indirect = bxdf.environment(base, coat);
    return result;
}
