use super::integration::{add_plane, plane};
use super::*;
use crate::{analyze::PathTracingAnalysis, ibl::tests::environment};
use zenith_core::{camera::Camera, math::Degree};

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
