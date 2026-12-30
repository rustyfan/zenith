import raytracing.sampling;

struct Root {
    uint* directions;
    float4* points;
    uint count;
};
#include "zenith_root.slang"

// Compare each sampling path against a scalar reduction over the direction table.
func check_dimension(SobolPoint point, uint d) -> float {
    uint value = 0;
    for (uint i = 0; i < 32; ++i) {
        if ((point.gray & (1u << i)) != 0) {
            value ^= point.directions[32 * d + i];
        }
    }
    let x = point.scramble(value, d);
    if (d < 2) {
        if (point.jitter()[d] != x) { return -1.0; }
    } else {
        let offset = (d - 2) % 5;
        if (offset < 3) {
            if (point.bxdf((d - 2) / 5)[offset] != x) { return -1.0; }
        } else {
            if (point.environment((d - 2) / 5)[offset - 3] != x) { return -1.0; }
        }
    }
    return x;
}

[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    let d = id.y;
    let sample = SobolPoint.new(root.directions, 19, id.x, 37);
    let other_pixel = SobolPoint.new(root.directions, 20, id.x, 37);
    let other_seed = SobolPoint.new(root.directions, 19, id.x, 38);
    let last = SobolPoint.new(root.directions, 19, ~id.x, 37);
    root.points[d * root.count + id.x] = float4(check_dimension(sample, d),
        check_dimension(other_pixel, d), check_dimension(other_seed, d), check_dimension(last, d));
}
