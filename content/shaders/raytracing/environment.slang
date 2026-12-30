import brdf.ibl_sampling;

func environment_columns_offset(uint size, uint row) -> uint {
    return 6u * size + 1u + row * (size + 1u);
}

struct EnvironmentSample {
    float3 direction;
    float pdf;
};

struct EnvironmentDistribution {
    float* cdf;
    uint size;

    func available() -> bool {
        if (size == 0) { return false; }
        let total = cdf[6u * size];
        return total > 0.0 && isfinite(total);
    }

    // Upper bound skips empty intervals. Reuse the residual as a uniform
    // coordinate inside the selected texel, without consuming more dimensions.
    func draw(uint start, uint count, inout float u) -> uint {
        let sum = cdf[start + count];
        let target = min(u * sum, asfloat(asuint(sum) - 1u));
        uint lo = 0;
        uint hi = count;
        while (hi > lo + 1u) {
            let mid = lo + ((hi - lo) >> 1u);
            if (cdf[start + mid] <= target) { lo = mid; }
            else { hi = mid; }
        }
        let a = cdf[start + lo];
        u = (target - a) / (cdf[start + hi] - a);
        return lo;
    }

    func density(uint row, uint x, float major) -> float {
        let start = environment_columns_offset(size, row);
        let sum = cdf[start + size];
        if (sum <= 0.0) { return 0.0; }
        let pr = (cdf[row + 1u] - cdf[row]) / cdf[6u * size];
        let px = (cdf[start + x + 1u] - cdf[start + x]) / sum;
        // Uniform face coordinates on [-1,1]^2 have dOmega = major^3 dx dy.
        let scale = 0.5 * float(size);
        return pr * px * scale * scale / (major * major * major);
    }

    func sample(float2 u) -> EnvironmentSample {
        float v = u.y;
        float h = u.x;
        let row = draw(0, 6u * size, v);
        let x = draw(environment_columns_offset(size, row), size, h);
        let cell = float2(x, row % size);
        // Leave room for rounding through normalization and the inverse cube map.
        // An endpoint can otherwise round into a neighboring zero-density texel.
        let inset = 1.0 / 8388608.0;
        let uv = clamp((cell + float2(h, v)) / float(size),
                       cell / float(size) + inset, (cell + 1.0) / float(size) - inset);
        let wi = cubemap_direction(row / size, uv);
        let a = abs(wi);
        return EnvironmentSample(wi, density(row, x, max(a.x, max(a.y, a.z))));
    }

    // Invert cubemap_direction using the same face orientation as TextureCube.
    func pdf(float3 wi) -> float {
        let a = abs(wi);
        let major = max(a.x, max(a.y, a.z));
        uint face;
        float2 p;
        if (a.x == major) {
            face = wi.x > 0.0 ? 0u : 1u;
            p = float2(wi.x > 0.0 ? -wi.z : wi.z, -wi.y);
        } else if (a.y == major) {
            face = wi.y > 0.0 ? 2u : 3u;
            p = float2(wi.x, wi.y > 0.0 ? wi.z : -wi.z);
        } else {
            face = wi.z > 0.0 ? 4u : 5u;
            p = float2(wi.z > 0.0 ? wi.x : -wi.x, -wi.y);
        }
        let xy = min(uint2(saturate(0.5 * (p / major + 1.0)) * float(size)), size - 1u);
        return density(face * size + xy.y, xy.x, major);
    }
};

func power_heuristic(float p, float q) -> float {
    if (p <= 0.0) { return 0.0; }
    let ratio = q / p;
    return 1.0 / (1.0 + ratio * ratio);
}
