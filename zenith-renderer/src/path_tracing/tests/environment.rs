use super::integration::{add_plane, plane};
use super::*;
use crate::{
    analyze::{LinearImage, MeasurementPlan, PathTracingAnalysis},
    gpu_assets::GpuAssets,
    ibl::tests::environment,
    path_tracing::environment::EnvironmentSampler,
};
use zenith_core::{camera::Camera, math::Degree};
use zenith_rendergraph::ResourceCache;

fn with_gpu(
    test: impl FnOnce(&Arc<Gpu>, &Arc<Descriptors>, &AssetServer) -> Result<()>,
) -> Result<()> {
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
        test(&gpu, &descriptors, &assets)?;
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

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PdfRoot {
    cdf: GpuAddress,
    results: GpuAddress,
    size: u32,
    padding: u32,
}

fn diffuse_plane(
    gpu: &Arc<Gpu>,
    descriptors: &Arc<Descriptors>,
    assets: &AssetServer,
    size: u32,
) -> Result<WorldRenderer> {
    let mut renderer = WorldRenderer::new(gpu, descriptors, size, size)?;
    renderer.set_render_mode(RenderMode::PathTracing)?;
    let mut lighting = renderer.lighting_settings();
    lighting.directional.intensity = 0.0;
    lighting.sky_intensity = 1.0;
    lighting.multiple_scattering = true;
    renderer.set_lighting(lighting)?;
    add_plane(
        &mut renderer,
        gpu,
        descriptors,
        assets,
        plane(2.0, 0.0, 4.0, 4.0, -Vec3::Y),
        Material {
            base_color: [1.0; 4],
            metallic: 0.0,
            roughness: 1.0,
            specular: zenith_asset::material::Specular {
                weight: 0.0,
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    Ok(renderer)
}

#[test]
#[ignore = "requires Vulkan validation, Slang and ray tracing"]
fn environment_respects_occlusion_and_leaves_emission_and_background_unweighted() -> Result<()> {
    with_gpu(|gpu, descriptors, assets| {
        let mut renderer = diffuse_plane(gpu, descriptors, assets, 8)?;
        let camera = Camera::new(Degree::new(2.0), 1.0, 0.1);
        let render = |renderer: &mut WorldRenderer, environment_mis| {
            PathTracingAnalysis::new(gpu, descriptors, renderer, &camera, 8, 8)?.render(
                PathTracingBatch {
                    sample_count: 64,
                    max_bounces: 1,
                    sampling: PathSampling {
                        environment_mis,
                        sampler: PathSampler::Pcg,
                        seed: 17,
                    },
                    ..Default::default()
                },
            )
        };
        let black = assets.add(environment(16, |_| Vec3::ZERO));
        renderer.set_skybox(gpu, descriptors, &black)?;
        assert_eq!(render(&mut renderer, true)?.mean_luminance(), 0.0);
        let sky = assets.add(environment(16, |d| {
            if d.y < -0.9 {
                Vec3::splat(10.0)
            } else {
                Vec3::ZERO
            }
        }));
        renderer.set_skybox(gpu, descriptors, &sky)?;
        assert!(render(&mut renderer, true)?.mean_luminance() > 1.0);
        let mut lighting = renderer.lighting_settings();
        lighting.sky_intensity = 0.0;
        renderer.set_lighting(lighting)?;
        assert_eq!(render(&mut renderer, true)?.mean_luminance(), 0.0);
        lighting.sky_intensity = 1.0;
        renderer.set_lighting(lighting)?;
        // Behind the camera, this emitter blocks the bright cap without obscuring the receiver.
        add_plane(
            &mut renderer,
            gpu,
            descriptors,
            assets,
            plane(-1.0, 0.0, 3.0, 3.0, Vec3::Y),
            Material {
                emissive: [0.25, 0.5, 0.75],
                ..Default::default()
            },
        )?;
        let control = render(&mut renderer, false)?;
        assert!(control.mean_luminance() > 0.1);
        assert!(render(&mut renderer, true)?.rmse(&control)? < 1e-6);
        renderer.set_scene_visible(0, false)?;
        let background = assets.add(environment(16, |d| Vec3::ONE + d * 0.5));
        renderer.set_skybox(gpu, descriptors, &background)?;
        assert_eq!(
            render(&mut renderer, true)?.rmse(&render(&mut renderer, false)?)?,
            0.0
        );
        Ok(())
    })
}

#[test]
#[ignore = "requires Vulkan validation, Slang and ray tracing"]
fn environment_mis_reduces_error_for_a_bright_light_on_a_cube_seam() -> Result<()> {
    with_gpu(|gpu, descriptors, assets| {
        let mut renderer = diffuse_plane(gpu, descriptors, assets, 32)?;
        let camera = Camera::new(Degree::new(45.0), 1.0, 0.1);
        let center = Vec3::new(1.0, -1.0, 0.25).normalize();
        let sky = assets.add(environment(32, |d| {
            Vec3::splat(0.025 + 80.0 * d.dot(center).max(0.0).powi(128))
        }));
        renderer.set_skybox(gpu, descriptors, &sky)?;
        let mut analysis =
            PathTracingAnalysis::new(gpu, descriptors, &mut renderer, &camera, 32, 32)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory =
            std::path::PathBuf::from(format!("target/validation/environment-mis-{stamp}"));
        eprintln!("Environment measurements: {}", directory.display());
        let mut measure = |environment_mis| -> Result<_> {
            let path = directory.join(if environment_mis { "on" } else { "off" });
            std::fs::create_dir_all(&path)?;
            let plan = MeasurementPlan {
                spp: vec![16, 64, 4096],
                trials: 8,
                first_sample: 0,
                reference_spp: 16384,
                max_bounces: 1,
                sampling: PathSampling {
                    environment_mis,
                    ..Default::default()
                },
                profile_gpu: true,
            };
            let results = analysis.measure(&plan, &path)?;
            let capture = analysis.capture(
                PathTracingBatch {
                    sample_count: plan.spp[0],
                    max_bounces: plan.max_bounces,
                    sampling: plan.sampling,
                    ..Default::default()
                },
                &path.join("capture"),
            )?;
            let first = LinearImage::load_pfm(&path.join("spp-16-trial-0.pfm"))?;
            assert_eq!(capture.rmse(&first)?, 0.0);
            let reference = LinearImage::load_pfm(&path.join("reference.pfm"))?;
            eprintln!(
                "MIS {environment_mis}: {results:?}, reference Y {}",
                reference.mean_luminance()
            );
            Ok((results, reference.mean_luminance()))
        };
        let (before, y0) = measure(false)?;
        let (after, y1) = measure(true)?;
        assert!(
            y0 > 0.8 && (y1 / y0 - 1.0).abs() < 0.001,
            "mean luminance: {y0} vs {y1}"
        );
        for (control, mis) in before.iter().zip(after) {
            assert!(
                mis.variance < control.variance && mis.rmse < control.rmse,
                "control {control:?}, MIS {mis:?}"
            );
        }
        Ok(())
    })
}

#[test]
#[ignore = "requires Vulkan validation and Slang"]
fn cubemap_pdf_integrates_to_one_and_matches_sampled_directions() -> Result<()> {
    with_gpu(|gpu, descriptors, assets| {
        let mut distribution = EnvironmentSampler::new(gpu)?;
        let validation = gpu.compute(&gpu.compile_shader(
            "content/shaders/environment_validation.slang",
            "main",
            ShaderStage::Compute,
        )?)?;
        let sampler =
            descriptors.sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::CLAMP_TO_EDGE)?;
        let mut uploads = GpuAssets::new(gpu, descriptors);
        let mut cache = ResourceCache::default();
        for (n, kind) in [
            (1, "white"),
            (17, "gradient"),
            (32, "sparse"),
            (32, "black"),
        ] {
            let sky = environment(n, |d| match kind {
                "white" => Vec3::ONE,
                "gradient" => Vec3::ONE + 0.75 * d,
                "sparse" if d.z > 0.95 => Vec3::splat(100.0),
                _ => Vec3::ZERO,
            });
            let texels: Vec<[f32; 4]> = sky
                .pixels
                .chunks_exact(16)
                .map(bytemuck::pod_read_unaligned)
                .collect();
            let mut upload = uploads.begin()?;
            let binding = uploads.texture(&mut upload, &assets.add(sky))?;
            uploads.submit(upload)?.wait()?;
            let mut graph = RenderGraphBuilder::new(gpu, descriptors, &mut cache)?;
            let source = graph.import_sampled(binding)?;
            let cdf = distribution.prepare(&mut graph, source, &sampler)?;
            let output = gpu.allocate(texels.len() as u64 * 16, MemoryDomain::Readback)?;
            let results = graph.import_buffer(output.clone());
            let pipeline = validation.clone();
            graph.pass(
                "validate_environment_pdf",
                vec![
                    cdf.read(Access::COMPUTE_READ),
                    results.write(Access::COMPUTE_WRITE),
                ],
                move |ctx| {
                    let data = ctx.buffer(cdf)?;
                    let values = ctx.buffer(results)?;
                    let args = ctx.arguments(&PdfRoot {
                        cdf: data.address(),
                        results: values.address(),
                        size: n,
                        padding: 0,
                    })?;
                    unsafe {
                        ctx.commands.dispatch(
                            &pipeline,
                            &args,
                            [n.div_ceil(8), n.div_ceil(8), 6],
                            &[data, values],
                        )
                    }
                },
            )?;
            graph.pass(
                "read_pdf",
                vec![results.read(Access::HOST_READ)],
                |_| Ok(()),
            )?;
            graph.record()?.submit()?.wait(10_000_000_000)?;
            let mut pdfs = vec![[0.0f32; 4]; texels.len()];
            output.read(0, bytemuck::cast_slice_mut(&mut pdfs))?;
            if kind == "black" {
                assert!(pdfs.iter().flatten().all(|&p| p == 0.0));
                continue;
            }
            let mut integral = 0.0;
            let step = 2.0 / f64::from(n);
            for (i, [pdf, sampled, queried, total]) in pdfs.iter().copied().enumerate() {
                assert!(
                    sampled > 0.0 && (queried / sampled - 1.0).abs() < 1e-4,
                    "{kind} {i}: sampled {sampled}, queried {queried}"
                );
                let [r, g, b, _] = texels[i];
                let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let x = f64::from(i as u32 % n) * step - 1.0;
                let y = f64::from(i as u32 / n % n) * step - 1.0;
                let area = |u: f64, v: f64| (u * v / (1.0 + u * u + v * v).sqrt()).atan();
                let omega =
                    area(x, y) + area(x + step, y + step) - area(x + step, y) - area(x, y + step);
                // The face-space density is constant within a texel.
                let jacobian =
                    (1.0 + (x + step * 0.5).powi(2) + (y + step * 0.5).powi(2)).powf(-1.5);
                let mass = f64::from(pdf) * step * step * jacobian;
                let expected = f64::from(luminance / total) * omega;
                assert!(
                    (mass - expected).abs() < 1e-6,
                    "{kind} {i}: {mass} vs {expected}"
                );
                integral += mass;
            }
            eprintln!("{kind} {n}x{n}: PDF integral {integral}");
            assert!((integral - 1.0).abs() < 0.001);
        }
        Ok(())
    })
}
