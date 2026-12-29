import debug.bxdf_validation;
struct Root { BxdfCase* cases; float4* output; uint count; };
#include "zenith_root.slang"
[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x < root.count) {
        root.output[2 * id.x] = validate_bxdf(root.cases[id.x]);
        root.output[2 * id.x + 1] = validate_fiber(root.cases[id.x]);
    }
}
