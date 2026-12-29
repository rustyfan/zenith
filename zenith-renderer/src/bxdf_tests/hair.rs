use super::*;
use crate::{
    analyze::{rmse, ImageReadback, LinearImage},
    DebugMode, WorldRenderer,
};
use glam::{Mat4, Vec3};
use zenith_asset::{
    material::{Hair, Material, ShadingModel},
    mesh::{Mesh, MeshInstance, Scene, SceneNode, Vertex},
    AssetServer,
};
use zenith_core::{
    camera::{Camera, NEAR_PLANE},
    math::Degree,
};

fn ribbon(x: f32, radius: f32) -> Mesh {
    let vertices = [1.0, -1.0]
        .into_iter()
        .flat_map(|z| {
            [0.0, 1.0].into_iter().map(move |edge| Vertex {
                position: [x, (edge * 2.0 - 1.0) * radius, z],
                normal: [1.0, 0.0, 0.0],
                tex_coord: [edge, (1.0 - z) * 0.5],
                tangent: [0.0, 0.0, -1.0, 1.0],
            })
        })
        .collect();
    Mesh::new(vertices, vec![0, 1, 2, 1, 3, 2])
}

fn strands(curved: bool) -> Mesh {
    let count = 24;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for strand in 0..count {
        let base = vertices.len() as u32;
        let phase = strand as f32 * 2.399963;
        let position = |u: f32| {
            Vec3::new(
                (strand as f32 / (count - 1) as f32 - 0.5) * 1.1
                    + if curved {
                        0.3 * (u * 6.0 + phase * 0.15).sin()
                    } else {
                        0.08 * (u * 4.0 + phase).sin()
                    },
                0.12 * (phase + u * 3.0).sin(),
                -u * 2.9,
            )
        };
        for segment in 0..=32 {
            let u = segment as f32 / 32.0;
            let tangent = (position(u + 0.001) - position(u - 0.001)).normalize();
            let side = tangent.cross(-Vec3::Y).normalize();
            for edge in 0..2 {
                let p = position(u) + side * (edge as f32 - 0.5) * 0.045;
                vertices.push(Vertex {
                    position: p.to_array(),
                    normal: [0.0, -1.0, 0.0],
                    tex_coord: [edge as f32, u],
                    tangent: tangent.extend(1.0).to_array(),
                });
            }
            if segment < 32 {
                let a = base + segment * 2;
                indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }
    }
    Mesh::new(vertices, indices)
}

#[test]
#[ignore = "requires Vulkan validation and Slang"]
fn subpixel_strand_coverage_and_hair_integration() -> Result<()> {
    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let instance = Instance::new(&[], true)?;
    ensure!(
        instance.validation_enabled(),
        "Vulkan validation is required"
    );
    let gpu = Gpu::new(instance.clone(), None)?;
    {
        let descriptors = Descriptors::new(&gpu, 512, 32)?;
        let assets = AssetServer::builder().build()?;
        let mut renderer = WorldRenderer::new(&gpu, &descriptors, 240, 160)?;
        renderer.set_skybox_blocking(&assets.add(crate::ibl::tests::environment(
            32,
            |direction| {
                let strip = (direction
                    .dot(Vec3::new(-0.5, -0.7, 0.5).normalize())
                    .max(0.0))
                .powf(80.0);

                Vec3::new(0.08, 0.12, 0.2)
                    + Vec3::new(0.35, 0.3, 0.23) * direction.z.max(0.0)
                    + Vec3::new(6.0, 5.0, 3.5) * strip
            },
        )))?;
        let mut camera = Camera::new(Degree::new(60.0), 1.5, NEAR_PLANE);
        camera.set_position(Vec3::new(0.0, -5.5, 0.0));
        camera.look_at(Vec3::ZERO);
        let mut cache = ResourceCache::default();
        let mut render = |renderer: &mut WorldRenderer, camera: &Camera| -> Result<LinearImage> {
            let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
            let hdr = renderer.render_hdr(&mut graph, camera, 240, 160)?;
            let readback = ImageReadback::record(&mut graph, hdr)?;
            graph.record()?.submit()?.wait(10_000_000_000)?;
            readback.radiance()
        };
        let strand = |mesh, hair| MeshInstance {
            node: 0,
            mesh: assets.add(mesh),
            material: assets.add(Material {
                shading_model: ShadingModel::Hair,
                hair: Some(hair),
                ..Default::default()
            }),
            transform: Mat4::IDENTITY.to_cols_array(),
        };
        let fixture = |instances| {
            assets.add(Scene {
                nodes: vec![SceneNode {
                    source_index: 0,
                    parent: None,
                    transform: Mat4::IDENTITY.to_cols_array(),
                }],
                instances,
            })
        };
        let mut settings = renderer.hair_settings();
        settings.self_shadows = false;
        renderer.set_hair_settings(settings)?;
        renderer.set_debug_mode(DebugMode::HAIR_TANGENT);
        let baseline = render(&mut renderer, &camera)?;
        let pixel_width = 2.0 * 5.5 * 30.0f32.to_radians().tan() / 240.0;
        let mut coverage = [0.0f32; 8];
        for (phase, energy) in coverage.iter_mut().enumerate() {
            let x = phase as f32 * pixel_width / 8.0;
            let scene = fixture(vec![strand(ribbon(x, 0.001), Hair::default())]);
            let index = renderer.add_scene_blocking(&scene)?;
            let image = render(&mut renderer, &camera)?;
            *energy = image
                .pixels()
                .iter()
                .flatten()
                .zip(baseline.pixels().iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .sum();
            ensure!(
                *energy > 0.01,
                "subpixel strand disappeared at phase {phase}"
            );
            renderer.set_scene_visible(index, false)?;
        }
        let minimum = coverage.iter().copied().fold(f32::INFINITY, f32::min);
        let maximum = coverage.iter().copied().fold(0.0, f32::max);
        ensure!(
            maximum / minimum < 1.15,
            "strand coverage varied with phase: {coverage:?}"
        );

        renderer.set_debug_mode(DebugMode::empty());
        camera.set_position(Vec3::new(-0.3, -17.5, -0.5));
        camera.look_at(Vec3::new(-0.3, 0.0, -0.5));
        settings.self_shadows = true;
        settings.environment_samples = 16;
        renderer.set_hair_settings(settings)?;
        let mut lighting = renderer.lighting_settings();
        lighting.ambient_occlusion.enabled = false;
        lighting.directional.direction_to_light = Vec3::new(-0.5, -0.8, 0.35).normalize();
        lighting.directional.intensity = 3.0;
        lighting.sky_intensity = 0.4;
        renderer.set_lighting(lighting)?;
        let empty = render(&mut renderer, &camera)?;
        let mut instances = Vec::new();
        for row in 0..2 {
            for column in 0..3 {
                let absorption = [[0.08, 0.18, 0.45], [0.4, 0.8, 1.5], [1.6, 2.4, 3.5]][column];
                let hair = Hair {
                    absorption,
                    longitudinal_roughness: if row == 0 { 0.2 } else { 0.35 },
                    ..Default::default()
                };
                let mut instance = strand(strands(row != 0), hair);
                instance.transform = Mat4::from_translation(Vec3::new(
                    1.6 + column as f32 * 1.7,
                    0.0,
                    2.8 - row as f32 * 3.8,
                ))
                .to_cols_array();
                instances.push(instance);
            }
        }

        let first = renderer.add_scene_blocking(&fixture(instances.clone()))?;
        let fast = render(&mut renderer, &camera)?;
        renderer.set_scene_visible(first, false)?;
        instances.reverse();
        renderer.add_scene_blocking(&fixture(instances))?;
        let reverse = render(&mut renderer, &camera)?;
        ensure!(
            rmse(fast.pixels(), reverse.pixels())? < 0.001,
            "hair depends on draw order"
        );
        settings.environment_samples = 128;
        renderer.set_hair_settings(settings)?;
        let refined = render(&mut renderer, &camera)?;
        settings.environment_samples = 256;
        settings.reference_quadrature = true;
        renderer.set_hair_settings(settings)?;
        let reference = render(&mut renderer, &camera)?;
        let region = |image: &LinearImage| {
            image
                .pixels()
                .chunks_exact(240)
                .skip(30)
                .take(105)
                .flat_map(|row| row[135..].iter().copied())
                .collect::<Vec<_>>()
        };
        let reference = region(&reference);
        let energy = rmse(&reference, &vec![[0.0; 3]; reference.len()])?;
        ensure!(
            energy > 0.0 && rmse(&reference, &region(&empty))? > 0.01,
            "missing hair response"
        );
        let fast_error = rmse(&region(&fast), &reference)? / energy;
        let refined_error = rmse(&region(&refined), &reference)? / energy;
        println!("Hair HDR relative RMSE at 16 samples {fast_error}, 128 samples {refined_error}");
        ensure!(
            fast_error < 0.2 && refined_error < 0.1,
            "relative hair RMSE at 16 samples {fast_error}, 128 samples {refined_error}"
        );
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
