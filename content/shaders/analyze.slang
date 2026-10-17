import common.images;

struct Root {
    tex left;
    tex right;
    sampler sampler_index;
    uint decode_srgb;
    float2 output_size;
    float2 image_size;
    float split;
    uint comparison;
};
#include "zenith_root.slang"

[shader("fragment")]
float4 main(float4 position : SV_Position) : SV_Target {
    float scale = min(root.output_size.x / root.image_size.x, root.output_size.y / root.image_size.y);
    float2 size = root.image_size * scale;
    float2 origin = (root.output_size - size) * 0.5;
    float2 uv = (position.xy - origin) / size;
    if (any(uv < 0.0) || any(uv >= 1.0)) {
        return float4(0.0, 0.0, 0.0, 1.0);
    }
    if (root.comparison != 0) {
        float divider_x = clamp(origin.x + root.split * size.x, origin.x + 2.5, origin.x + max(2.5, size.x - 2.5));
        float2 grip = abs(position.xy - float2(divider_x, root.output_size.y * 0.5));
        if (size.x >= 64.0 && size.y >= 64.0 && grip.x < 10.0 && grip.y < 23.0) {
            bool border = grip.x >= 8.0 || grip.y >= 21.0;
            bool groove = grip.y < 8.0 && (grip.x < 1.0 || abs(grip.x - 4.0) < 1.0);
            return float4((border || groove) ? float3(0.0) : float3(1.0), 1.0);
        }
        if (grip.x < 2.5) {
            return float4(grip.x < 1.0 ? float3(1.0) : float3(0.0), 1.0);
        }
    }
    tex source = root.comparison != 0 && uv.x >= root.split ? root.right : root.left;
    float3 color = sample_image(source, root.sampler_index, uv).rgb;
    if (root.decode_srgb != 0) {
        color = select(color <= 0.04045, color / 12.92, pow((color + 0.055) / 1.055, 2.4));
    }
    return float4(color, 1.0);
}
