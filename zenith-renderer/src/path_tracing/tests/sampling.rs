use super::integration::{add_plane, plane};
use super::*;
use crate::analyze::{ImageStatistics, LinearImage, PathTracingAnalysis};
use zenith_core::{camera::Camera, math::Degree};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SampleRoot {
    directions: GpuAddress,
    points: GpuAddress,
    count: u32,
    padding: u32,
}

#[test]
#[ignore = "requires Vulkan validation, Slang and ray tracing"]
fn sobol_integrates_a_half_covered_pixel_at_two_spp() -> Result<()> {
    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let instance = Instance::new(&[], true)?;
    ensure!(
        instance.validation_enabled(),
        "test requires Vulkan validation"
    );
    let gpu = Gpu::new(
        instance.clone(),
        std::env::var("ZENITH_ADAPTER").ok().as_deref(),
    )?;
    {
        let descriptors = Descriptors::new(&gpu, 512, 32)?;
        let assets = AssetServer::builder().with_builtin_assets().build()?;
        let mut renderer = WorldRenderer::new(&gpu, &descriptors, 8, 8)?;
        renderer.set_render_mode(RenderMode::PathTracing)?;
        let mut lighting = renderer.lighting_settings();
        lighting.directional.intensity = 0.0;
        lighting.sky_intensity = 0.0;
        renderer.set_lighting(lighting)?;
        // At y=2 the camera spans [-2, 2]. The edge at x=0.25 bisects column 4.
        let camera = Camera::new(Degree::new(90.0), 1.0, 0.1);
        add_plane(
            &mut renderer,
            &gpu,
            &descriptors,
            &assets,
            plane(2.0, 2.25, 2.0, 4.0, -Vec3::Y),
            Material {
                emissive: [1.0; 3],
                ..Default::default()
            },
        )?;
        let reference = LinearImage::new(
            8,
            8,
            (0..64)
                .map(|i| {
                    [match i % 8 {
                        0..=3 => 0.0,
                        4 => 0.5,
                        _ => 1.0,
                    }; 3]
                })
                .collect(),
        )?;
        let mut analysis =
            PathTracingAnalysis::new(&gpu, &descriptors, &mut renderer, &camera, 8, 8)?;
        for sampler in [PathSampler::Pcg, PathSampler::OwenSobol] {
            let mut stats = ImageStatistics::new(&reference);
            for seed in [0, 1, 2, u32::MAX] {
                stats.add(&analysis.render(PathTracingBatch {
                    sample_count: 2,
                    max_bounces: 1,
                    sampling: PathSampling { sampler, seed },
                    ..Default::default()
                })?)?;
            }
            let metrics = stats.metrics()?;
            eprintln!("{sampler:?} edge at 2 SPP: {metrics:?}");
            match sampler {
                PathSampler::Pcg => assert!(metrics.rmse > 0.0 && metrics.variance > 0.0),
                PathSampler::OwenSobol => assert_eq!((metrics.rmse, metrics.variance), (0.0, 0.0)),
            }
        }
    }
    gpu.wait_idle()?;
    drop(gpu);
    ensure!(
        instance.validation_errors().is_empty(),
        "{:?}",
        instance.validation_errors()
    );
    Ok(())
}

#[test]
#[ignore = "requires Vulkan validation and Slang"]
fn sobol_stratifies_all_dimensions_at_both_ends_of_the_sample_range() -> Result<()> {
    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let instance = Instance::new(&[], true)?;
    ensure!(
        instance.validation_enabled(),
        "test requires Vulkan validation"
    );
    let gpu = Gpu::new(
        instance.clone(),
        std::env::var("ZENITH_ADAPTER").ok().as_deref(),
    )?;
    {
        let descriptors = Descriptors::new(&gpu, 64, 16)?;
        let shader = gpu.compile_shader(
            "content/shaders/sobol_validation.slang",
            "main",
            ShaderStage::Compute,
        )?;
        let pipeline = gpu.compute(&shader)?;
        let directions = sobol::upload(&gpu)?;
        const N: usize = 256;
        const D: usize = sobol::DIMENSIONS;
        let mut samples = vec![[0.0_f32; 4]; D * N];
        let output = gpu.allocate((samples.len() * 16) as u64, MemoryDomain::Readback)?;
        let mut arguments = Arguments::new(&gpu, 1024)?;
        let root = arguments.push(&SampleRoot {
            directions: directions.address(),
            points: output.address(),
            count: N as u32,
            padding: 0,
        })?;
        let mut commands = gpu.commands()?;
        commands.bind_descriptors(&descriptors)?;
        unsafe {
            commands.dispatch(
                &pipeline,
                &root,
                [N as u32 / 64, D as u32, 1],
                &[directions.whole(), output.whole()],
            )?;
        }
        commands.barrier(Access::COMPUTE_WRITE, Access::HOST_READ)?;
        commands.submit()?.wait(10_000_000_000)?;
        output.read(0, bytemuck::cast_slice_mut(&mut samples))?;

        for (d, row) in samples.chunks_exact(N).enumerate() {
            assert!(
                row.iter().flatten().all(|v| (0.0..1.0).contains(v)),
                "dimension {d}"
            );
            for variant in 0..4 {
                for n in [2, 4, 8, 16, 32, 64, 128, N] {
                    let mut seen = [false; N];
                    for point in &row[..n] {
                        let bin = (point[variant] * n as f32) as usize;
                        assert!(
                            !seen[bin],
                            "dimension {d}, variant {variant}, {n} samples, bin {bin}"
                        );
                        seen[bin] = true;
                    }
                }
            }
            for other in [1, 2] {
                assert!(
                    row.iter().any(|p| p[0] != p[other]),
                    "identical scramble for dimension {d}"
                );
            }
        }
        // The first two Sobol dimensions also stratify every dyadic camera grid.
        for width in [2, 4, 8, 16, 32, 64, 128] {
            let mut seen = [false; N];
            for i in 0..N {
                let x = (samples[i][0] * width as f32) as usize;
                let y = (samples[N + i][0] * (N / width) as f32) as usize;
                assert!(!seen[y * width + x], "camera grid width {width}");
                seen[y * width + x] = true;
            }
        }

        // Compare the second direction pair (5, 6) with the previous pair (7, 8).
        // Dimension 5 and horizontal jitter share their leading bit before scrambling.
        for (x, y, side, visits) in [(5, 6, 4, 1), (7, 8, 4, 4), (0, 5, 2, 8), (0, 7, 2, 4)] {
            for variant in 0..4 {
                for start in (0..N).step_by(16) {
                    let mut bins = [0; 16];
                    for i in start..start + 16 {
                        let bin = |d: usize| (samples[d * N + i][variant] * side as f32) as usize;
                        bins[bin(y) * side + bin(x)] += 1;
                    }
                    assert!(
                        bins.iter().all(|&count| count == 0 || count == visits),
                        "dimensions ({x}, {y}), variant {variant}, block {start}: {bins:?}"
                    );
                }
            }
        }
    }
    gpu.wait_idle()?;
    drop(gpu);
    ensure!(
        instance.validation_errors().is_empty(),
        "{:?}",
        instance.validation_errors()
    );
    Ok(())
}
