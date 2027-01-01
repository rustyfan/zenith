use super::integration::{add_plane, frame, plane};
use super::progressive::progressive_frame;
use super::*;
use crate::{analyze::PathTracingAnalysis, ibl::tests::environment};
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
fn progressive_sobol_replays_indirect_light_across_unequal_batches() -> Result<()> {
    with_gpu(|gpu, descriptors, assets| {
        let mut renderer = diffuse_plane(gpu, descriptors, assets, 8)?;
        let camera = Camera::new(Degree::new(2.0), 1.0, 0.1);
        let sky = assets.add(environment(16, |d| Vec3::splat(d.y.max(0.0))));
        renderer.set_skybox(gpu, descriptors, &sky)?;
        // The receiver faces away from the bright sky. The back plane exercises the second scatter.
        add_plane(
            &mut renderer,
            gpu,
            descriptors,
            assets,
            plane(-1.0, 0.0, 32.0, 32.0, Vec3::Y),
            Material {
                base_color: [1.0; 4],
                metallic: 0.0,
                roughness: 1.0,
                ..Default::default()
            },
        )?;
        let mut cache = ResourceCache::default();
        let mut settings = PathTracingSettings::default();
        settings.sampling.seed = 37;
        for target in [3, 15, 17, 31] {
            settings.samples_per_frame = target - renderer.path_tracing_spp();
            settings.target_spp = target;
            renderer.set_path_tracing(settings)?;
            let (pixels, _, _) =
                progressive_frame(&mut renderer, gpu, descriptors, &mut cache, &camera, [8, 8])?;
            assert_eq!(renderer.path_tracing_spp(), target);
            let reference = frame(
                &mut renderer,
                gpu,
                descriptors,
                &mut cache,
                &camera,
                PathTracingBatch {
                    sample_count: target,
                    max_bounces: settings.max_bounces,
                    sampling: settings.sampling,
                    ..Default::default()
                },
            )?;
            assert!(
                reference.iter().any(|p| p[0] > 0.1),
                "missing indirect light"
            );
            for (actual, expected) in pixels.iter().flatten().zip(reference.iter().flatten()) {
                assert!(
                    (actual - expected).abs() <= 32.0 * f32::EPSILON * expected.abs().max(1.0),
                    "{target} SPP, progressive {actual}, single batch {expected}"
                );
            }
        }
        Ok(())
    })
}

#[test]
#[ignore = "requires Vulkan validation, Slang and ray tracing"]
fn occluded_sky_leaves_only_the_emissive_surface() -> Result<()> {
    with_gpu(|gpu, descriptors, assets| {
        let mut renderer = diffuse_plane(gpu, descriptors, assets, 8)?;
        let camera = Camera::new(Degree::new(2.0), 1.0, 0.1);
        let render = |renderer: &mut WorldRenderer| {
            PathTracingAnalysis::new(gpu, descriptors, renderer, &camera, 8, 8)?.render(
                PathTracingBatch {
                    sample_count: 64,
                    max_bounces: 1,
                    sampling: PathSampling {
                        sampler: PathSampler::Pcg,
                        seed: 17,
                    },
                    ..Default::default()
                },
            )
        };
        let black = assets.add(environment(16, |_| Vec3::ZERO));
        renderer.set_skybox(gpu, descriptors, &black)?;
        assert_eq!(render(&mut renderer)?.mean_luminance(), 0.0);
        let sky = assets.add(environment(16, |d| {
            if d.y < -0.9 {
                Vec3::splat(10.0)
            } else {
                Vec3::ZERO
            }
        }));
        renderer.set_skybox(gpu, descriptors, &sky)?;
        assert!(render(&mut renderer)?.mean_luminance() > 1.0);
        let mut lighting = renderer.lighting_settings();
        lighting.sky_intensity = 0.0;
        renderer.set_lighting(lighting)?;
        assert_eq!(render(&mut renderer)?.mean_luminance(), 0.0);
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
        let occluded = render(&mut renderer)?;
        assert!(occluded.mean_luminance() > 0.1);
        renderer.set_skybox(gpu, descriptors, &black)?;
        assert_eq!(render(&mut renderer)?.rmse(&occluded)?, 0.0);
        Ok(())
    })
}
