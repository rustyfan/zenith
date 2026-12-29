import brdf.opaque;
import brdf.clearcoat;
import raytracing.scene;

// Both local reflections and path tracing hit the same textured surface.
extension PathTracingSurface {
    func opaque_bxdf(float3 v, BrdfTables tables, bool multiple_scattering) -> OpaqueBxDF {
        let surface = OpaqueInput(normal, v, base_color, metallic, roughness, dielectric_f0, specular_weight);
        return OpaqueBxDF.new(surface, tables, multiple_scattering);
    }

    func coated_bxdf(OpaqueBxDF base) -> ClearCoatBxDF {
        return ClearCoatBxDF.new(base, ClearCoatInput(coat_normal, coat_weight, coat_roughness));
    }
}
