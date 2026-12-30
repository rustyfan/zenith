use super::*;
use glam::Vec3;
use zenith_asset::{material::Specular, mesh::MeshInstance};

fn center(pixels: &[u8]) -> [u8; 3] {
    pixels[(32 * 64 + 32) * 4..][..3].try_into().unwrap()
}

fn triangle(reverse: bool) -> Mesh {
    let normal = if reverse { Vec3::Y } else { -Vec3::Y };
    Mesh::new(
        [[-0.8, 2.0, -0.8], [0.8, 2.0, -0.8], [0.0, 2.0, 0.8]]
            .into_iter()
            .map(|position| Vertex {
                position,
                normal: normal.to_array(),
                tex_coord: [0.0; 2],
                tangent: [0.0; 4],
            })
            .collect(),
        if reverse {
            vec![0, 2, 1]
        } else {
            vec![0, 1, 2]
        },
    )
}

fn scene(
    assets: &AssetServer,
    mesh: &Handle<Mesh>,
    material: Material,
    model: Mat4,
) -> Handle<Scene> {
    assets.add(Scene {
        nodes: vec![SceneNode {
            source_index: 0,
            parent: None,
            transform: model.to_cols_array(),
        }],
        instances: vec![MeshInstance {
            node: 0,
            mesh: mesh.clone(),
            material: assets.add(material),
            transform: model.to_cols_array(),
        }],
    })
}

#[test]
#[ignore = "requires Vulkan validation, Slang, and ray tracing support"]
fn two_sided_materials_specular_emission_and_local_reflections() -> Result<()> {
    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let instance = Instance::new(&[], true)?;
    anyhow::ensure!(
        instance.validation_enabled(),
        "Vulkan validation is required"
    );
    let gpu = Gpu::new(instance.clone(), None)?;
    {
        let descriptors = Descriptors::new(&gpu, 2048, 32)?;
        let assets = AssetServer::builder().build()?;
        let mut renderer = WorldRenderer::new(&gpu, &descriptors, 64, 64)?;
        let mut cache = ResourceCache::default();
        let mut lighting = renderer.lighting_settings();
        lighting.directional.direction_to_light = -Vec3::Y;
        lighting.sky_intensity = 0.0;
        lighting.ambient_occlusion.enabled = false;
        renderer.set_lighting(lighting)?;
        for mirrored in [false, true] {
            for reverse in [false, true] {
                for double_sided in [false, true] {
                    let mesh = assets.add(triangle(reverse));
                    let scene = scene(
                        &assets,
                        &mesh,
                        Material {
                            double_sided,
                            metallic: 0.0,
                            base_color: [0.5, 0.5, 0.5, 1.0],
                            specular: Specular {
                                weight: 0.0,
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                        Mat4::from_scale(Vec3::new(if mirrored { -1.0 } else { 1.0 }, 1.0, 1.0)),
                    );
                    let index = renderer.resources.scenes.len();
                    renderer.add_scene(&gpu, &descriptors, &scene)?;
                    let pixel = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
                    assert_eq!(pixel[0] > 60, !reverse || double_sided, "mirrored={mirrored}, reversed={reverse}, two_sided={double_sided}: {pixel:?}");
                    renderer.set_scene_visible(index, false)?;
                }
            }
        }
        let mesh = assets.add(triangle(false));
        let sky = assets.add(CpuTexture {
            width: 1,
            height: 1,
            mip_levels: 1,
            is_cubemap: true,
            format: TextureFormat::Rgba8Unorm,
            pixels: [0, 0, 128, 255].repeat(6),
        });
        renderer.set_skybox(&gpu, &descriptors, &sky)?;
        lighting.directional.intensity = 0.0;
        lighting.sky_intensity = 1.0;
        renderer.set_lighting(lighting)?;
        let black = scene(
            &assets,
            &mesh,
            Material {
                base_color: [0.0, 0.0, 0.0, 1.0],
                metallic: 0.0,
                roughness: 0.0,
                specular: Specular {
                    weight: 0.0,
                    ..Default::default()
                },
                ..Default::default()
            },
            Mat4::IDENTITY,
        );
        let index = renderer.resources.scenes.len();
        renderer.add_scene(&gpu, &descriptors, &black)?;
        assert_eq!(
            center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?),
            [0; 3]
        );
        renderer.resources.scenes[index].meshes[0].specular.weight = 1.0;
        assert!(center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?)[2] > 10);
        renderer.set_scene_visible(index, false)?;
        let mirror = scene(
            &assets,
            &mesh,
            Material {
                roughness: 0.0,
                ..Default::default()
            },
            Mat4::IDENTITY,
        );
        renderer.add_scene(&gpu, &descriptors, &mirror)?;
        let emitter = scene(
            &assets,
            &mesh,
            Material {
                double_sided: true,
                base_color: [0.0, 0.0, 0.0, 1.0],
                metallic: 0.0,
                specular: Specular {
                    weight: 0.0,
                    ..Default::default()
                },
                emissive: [4.0, 0.0, 0.0],
                ..Default::default()
            },
            Mat4::from_translation(Vec3::new(0.0, -4.0, 0.0)),
        );
        let emitter_index = renderer.resources.scenes.len();
        renderer.add_scene(&gpu, &descriptors, &emitter)?;
        let red = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
        assert!(
            red[0] > red[2] + 20,
            "local emitter must appear in the reflection: {red:?}"
        );
        renderer.set_scene_visible(emitter_index, false)?;
        let blue = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
        assert!(
            blue[2] > blue[0] + 20,
            "a reflection miss must use the environment: {blue:?}"
        );
        renderer.set_scene_visible(emitter_index, true)?;
        lighting.local_reflections = false;
        renderer.set_lighting(lighting)?;
        let blue = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
        assert!(
            blue[2] > blue[0] + 20,
            "disabled local reflections must use the environment: {blue:?}"
        );
        lighting.local_reflections = true;
        lighting.sky_intensity = 0.0;
        renderer.set_lighting(lighting)?;
        let red = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
        assert!(
            red[0] > red[2] + 20,
            "emission must survive disabling the skylight: {red:?}"
        );
        renderer.set_render_mode(RenderMode::PathTracing)?;
        renderer.set_path_tracing(PathTracingSettings {
            target_spp: 32,
            samples_per_frame: 32,
            max_bounces: 2,
            ..Default::default()
        })?;
        let red = center(&frame(&mut renderer, &gpu, &descriptors, &mut cache)?);
        assert!(
            red[0] > red[2] + 20,
            "path tracing must see emissive reflected geometry: {red:?}"
        );
    }
    gpu.wait_idle()?;
    drop(gpu);
    anyhow::ensure!(
        instance.validation_errors().is_empty(),
        "{:?}",
        instance.validation_errors()
    );
    Ok(())
}

#[test]
#[ignore = "requires Vulkan validation and Slang"]
fn clearcoat_debug_layers_reconstruct_linear_radiance() -> Result<()> {
    use crate::analyze::ImageReadback;
    use zenith_asset::material::{ClearCoat, ShadingModel};

    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let instance = Instance::new(&[], true)?;
    anyhow::ensure!(
        instance.validation_enabled(),
        "Vulkan validation is required"
    );
    let gpu = Gpu::new(
        instance.clone(),
        std::env::var("ZENITH_ADAPTER").ok().as_deref(),
    )?;
    {
        let descriptors = Descriptors::new(&gpu, 512, 32)?;
        let assets = AssetServer::builder().build()?;
        let mut renderer = WorldRenderer::new(&gpu, &descriptors, 64, 64)?;
        renderer
            .set_skybox_blocking(&assets.add(crate::ibl::tests::environment(1, |_| Vec3::ONE)))?;
        let coated = Material {
            base_color: [0.5, 0.25, 0.1, 1.0],
            roughness: 0.6,
            metallic: 0.0,
            shading_model: ShadingModel::ClearCoat,
            clearcoat: ClearCoat {
                weight: 0.8,
                roughness: 0.5,
                ..Default::default()
            },
            ..Default::default()
        };
        renderer.add_scene_blocking(&scene(
            &assets,
            &assets.add(triangle(false)),
            coated,
            Mat4::IDENTITY,
        ))?;
        let mut cache = ResourceCache::default();
        let mut lighting = renderer.lighting_settings();
        lighting.directional.direction_to_light = -Vec3::Y;
        lighting.ambient_occlusion.enabled = false;
        lighting.local_reflections = false;
        for (direct, sky, mode) in [
            (1.0, 0.0, DebugMode::empty()),
            (0.0, 1.0, DebugMode::empty()),
            (0.0, 0.0, DebugMode::WHITE_FURNACE),
        ] {
            lighting.directional.intensity = direct;
            lighting.sky_intensity = sky;
            renderer.set_lighting(lighting)?;
            let mut read = |layer| -> Result<Vec3> {
                renderer.set_debug_mode(mode | layer);
                let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
                let hdr = renderer.render_hdr(&mut graph, &Camera::default(), 64, 64)?;
                let image = ImageReadback::record(&mut graph, hdr)?;
                graph.record()?.submit()?.wait(10_000_000_000)?;
                Ok(Vec3::from_array(image.radiance()?.pixels()[32 * 64 + 32]))
            };
            let combined = read(DebugMode::empty())?;
            let base = read(DebugMode::BASE_ONLY)?;
            let coat = read(DebugMode::COAT_ONLY)?;
            assert!(base.min_element() > 0.0 && coat.min_element() > 0.0);
            // The three readbacks are independently rounded to FP16.
            assert!(
                (combined - base - coat).abs().max_element() < 0.002,
                "direct={direct}, sky={sky}, {mode:?}: {combined:?}, {base:?}, {coat:?}"
            );
        }
    }
    gpu.wait_idle()?;
    drop(gpu);
    anyhow::ensure!(
        instance.validation_errors().is_empty(),
        "{:?}",
        instance.validation_errors()
    );
    Ok(())
}
