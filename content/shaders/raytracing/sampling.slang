// PCG RXS-M-XS permutation and LCG constants (Jarzynski and Olano, 2020).
func path_hash(uint value) -> uint {
    let state = value * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

func path_random(inout uint state) -> float {
    state = state * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return float(((word >> 22u) ^ word) >> 8u) / 16777216.0;
}

func path_random3(inout uint state) -> float3 {
    float3 result;
    result.x = path_random(state);
    result.y = path_random(state);
    result.z = path_random(state);
    return result;
}

// Burley (2020). Reversing bits makes each binary permutation depend only on
// more significant input bits, preserving every power-of-two stratum.
func owen_scramble(uint value, uint key) -> uint {
    uint x = reversebits(value) + key;
    x ^= x * 0x6c50b47cu;
    x ^= x * 0xb82f1e52u;
    x ^= x * 0xc7afe638u;
    x ^= x * 0x8d22f6e6u;
    return reversebits(x);
}

struct SobolPoint {
    uint* directions;
    uint gray;
    uint pixel_key;

    static func new(uint* directions, uint pixel, uint index, uint seed) -> SobolPoint {
        return SobolPoint(directions, index ^ (index >> 1u), path_hash(path_hash(pixel) ^ seed));
    }

    func scramble(uint value, uint dimension) -> float {
        let key = path_hash(pixel_key + dimension * 0x9e3779b9u);
        return float(owen_scramble(value, key) >> 8u) / 16777216.0;
    }

    func jitter() -> float2 {
        // The first two generating matrices are the identity and the binary
        // Pascal matrix. Apply the latter with five XOR stages, without loads.
        uint y = gray;
        y ^= (y & 0xaaaaaaaau) >> 1;
        y ^= (y & 0xccccccccu) >> 2;
        y ^= (y & 0xf0f0f0f0u) >> 4;
        y ^= (y & 0xff00ff00u) >> 8;
        y ^= y >> 16;
        return float2(scramble(reversebits(gray), 0), scramble(reversebits(y), 1));
    }

    func bxdf(uint bounce) -> float3 {
        let d = 2u + 5u * bounce;
        uint3 v = 0;
        for (uint bits = gray; bits != 0; bits &= bits - 1u) {
            let i = d * 32u + firstbitlow(bits);
            v ^= uint3(directions[i], directions[i + 32u], directions[i + 64u]);
        }
        return float3(scramble(v.x, d), scramble(v.y, d + 1u), scramble(v.z, d + 2u));
    }

    func environment(uint bounce) -> float2 {
        let d = 5u + 5u * bounce;
        uint2 v = 0;
        for (uint bits = gray; bits != 0; bits &= bits - 1u) {
            let i = d * 32u + firstbitlow(bits);
            v ^= uint2(directions[i], directions[i + 32u]);
        }
        return float2(scramble(v.x, d), scramble(v.y, d + 1u));
    }
};

func offset_path_origin(float3 position, float3 normal, float minimum_bias) -> float3 {
    let scale = max(max(abs(position.x), abs(position.y)), abs(position.z));
    // Scale the offset by float32 precision away from the world origin.
    return position + normal * max(minimum_bias, scale * (8.0 / 8388608.0));
}
