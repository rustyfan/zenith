#[path = "support/path_tracing_cli.rs"]
mod cli;

#[path = "support/materials.rs"]
mod materials;

#[path = "support/path_tracing_scene.rs"]
mod path_tracing_scene;

use path_tracing_scene::{room_environment, ExampleScene};

use anyhow::{ensure, Result};
use std::{path::Path, sync::Arc};
use zenith::{
    asset::AssetServer,
    core::{camera::Camera, log},
    renderer::{
        analyze::{rmse, FrameCapture},
        PathTracingSettings, RenderMode, WorldRenderer,
    },
    rendergraph::{RenderGraphBuilder, ResourceCache},
    rhi::{Descriptors, Gpu},
};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn capture(
    renderer: &mut WorldRenderer,
    gpu: &Arc<Gpu>,
    descriptors: &Arc<Descriptors>,
    cache: &mut ResourceCache,
    camera: &Camera,
    directory: &Path,
    name: &str,
) -> Result<Vec<[f32; 3]>> {
    let target = renderer.path_tracing_settings().target_spp;
    loop {
        let mut graph = RenderGraphBuilder::new(gpu, descriptors, cache)?;
        renderer.render_hdr(&mut graph, camera, WIDTH, HEIGHT)?;
        graph.record()?.submit()?.wait(60_000_000_000)?;
        if renderer.path_tracing_spp() >= target {
            break;
        }
    }
    ensure!(renderer.path_tracing_spp() == target, "incorrect final SPP");
    let mut graph = RenderGraphBuilder::new(gpu, descriptors, cache)?;
    let image = renderer.render_hdr(&mut graph, camera, WIDTH, HEIGHT)?;
    let captured = FrameCapture::record(&mut graph, renderer, image)?;
    let (commands, timings) = graph.record_profiled(true)?;
    commands.submit()?.wait(60_000_000_000)?;
    ensure!(
        !timings
            .unwrap()
            .read()?
            .iter()
            .any(|(name, _)| name == "path_tracing"),
        "completed image continued tracing"
    );
    let pixels = captured.save(&directory.join(name))?.into_pixels();
    log::info!("Saved {name}, {target} SPP");
    Ok(pixels)
}

fn mean(pixels: &[[f32; 3]]) -> f64 {
    pixels
        .iter()
        .flatten()
        .map(|value| f64::from(*value))
        .sum::<f64>()
        / (pixels.len() * 3) as f64
}

fn main() -> Result<()> {
    cli::run()
}

fn validate(args: &zenith::Args) -> Result<()> {
    let directory = std::path::PathBuf::from(
        std::env::var_os("ZENITH_PATH_TRACING_DIR")
            .unwrap_or_else(|| "target/path-tracing-validation".into()),
    );
    std::fs::create_dir_all(&directory)?;
    zenith::run_headless(args, true, |gpu| {
        let descriptors = Descriptors::new(gpu, 1024, 64)?;
        let assets = AssetServer::builder().with_builtin_assets().build()?;
        let aspect = WIDTH as f32 / HEIGHT as f32;
        let camera = ExampleScene::Materials.camera(aspect);
        let mut renderer = WorldRenderer::new(gpu, &descriptors, WIDTH, HEIGHT)?;
        renderer.set_render_mode(RenderMode::PathTracing)?;
        let grid = renderer.add_scene_blocking(&ExampleScene::Materials.load(&assets)?)?;
        renderer.set_skybox_blocking(&materials::studio(&assets))?;
        ExampleScene::Materials.set_lighting(&mut renderer)?;
        let mut settings = PathTracingSettings {
            target_spp: 16,
            samples_per_frame: 16,
            max_bounces: 8,
            ..Default::default()
        };
        let mut cache = ResourceCache::default();
        let mut snapshots = Vec::new();
        for spp in [16, 128, 512] {
            settings.target_spp = spp;
            renderer.set_path_tracing(settings)?;
            snapshots.push(capture(
                &mut renderer,
                gpu,
                &descriptors,
                &mut cache,
                &camera,
                &directory,
                &format!("materials-lit-{spp}spp"),
            )?);
        }
        let coarse = rmse(&snapshots[0], &snapshots[2])?;
        let refined = rmse(&snapshots[1], &snapshots[2])?;
        ensure!(
            refined < coarse * 0.6,
            "Lit did not converge: 16 SPP {coarse}, 128 SPP {refined}"
        );
        log::info!("Lit RMSE against 512 SPP: 16 SPP {coarse:.6}, 128 SPP {refined:.6}");

        renderer.set_scene_visible(grid, false)?;
        renderer.add_scene_blocking(&ExampleScene::ColoredRoom.load(&assets)?)?;
        renderer.set_skybox_blocking(&room_environment(&assets))?;
        let camera = ExampleScene::ColoredRoom.camera(aspect);
        ExampleScene::ColoredRoom.set_lighting(&mut renderer)?;
        settings.target_spp = 256;
        settings.max_bounces = 1;
        renderer.set_path_tracing(settings)?;
        let direct = capture(
            &mut renderer,
            gpu,
            &descriptors,
            &mut cache,
            &camera,
            &directory,
            "room-1bounce",
        )?;
        settings.max_bounces = 8;
        renderer.set_path_tracing(settings)?;
        let indirect = capture(
            &mut renderer,
            gpu,
            &descriptors,
            &mut cache,
            &camera,
            &directory,
            "room-8bounces",
        )?;
        ensure!(
            mean(&indirect) > mean(&direct) * 1.01,
            "room is missing indirect light"
        );
        log::info!(
            "Room mean RGB: 1 bounce {:.6}, 8 bounces {:.6}",
            mean(&direct),
            mean(&indirect)
        );
        gpu.wait_idle()
    })?;
    println!(
        "Path tracing reference validation passed; captures in {}",
        directory.display()
    );
    Ok(())
}

#[test]
#[ignore = "requires Vulkan validation, ray tracing and Slang"]
fn lit_light_contributions_and_white_furnace() -> Result<()> {
    use clap::Parser;
    use glam::Vec3;
    use zenith::renderer::{
        analyze::{LinearImage, PathTracingAnalysis},
        PathTracingBatch,
    };

    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    zenith::run_headless(&zenith::Args::parse_from(["path_tracing"]), true, |gpu| {
        let descriptors = Descriptors::new(gpu, 1024, 64)?;
        let assets = AssetServer::builder().with_builtin_assets().build()?;
        let scene = ExampleScene::Materials.load(&assets)?;
        let camera = ExampleScene::Materials.camera(WIDTH as f32 / HEIGHT as f32);
        let mut renderer = WorldRenderer::new(gpu, &descriptors, WIDTH, HEIGHT)?;
        renderer.set_render_mode(RenderMode::PathTracing)?;
        let index = renderer.add_scene_blocking(&scene)?;
        renderer.set_skybox_blocking(&materials::studio(&assets))?;
        ExampleScene::Materials.set_lighting(&mut renderer)?;
        let render = |renderer: &mut WorldRenderer, sample_count| {
            PathTracingAnalysis::new(gpu, &descriptors, renderer, &camera, WIDTH, HEIGHT)?.render(
                PathTracingBatch {
                    first_sample: 0,
                    sample_count,
                    max_bounces: 8,
                    ..Default::default()
                },
            )
        };
        let standard = render(&mut renderer, 16)?;
        let lighting = renderer.lighting_settings();
        let mut sky = lighting;
        sky.directional.intensity = 0.0;
        renderer.set_lighting(sky)?;
        let ibl = render(&mut renderer, 16)?;
        let mut direct = lighting;
        direct.sky_intensity = 0.0;
        renderer.set_lighting(direct)?;
        let sun = render(&mut renderer, 16)?;

        // Probe the same grid under unit radiance without exposing a separate scene.
        let mut white = (*scene.wait()?).clone();
        for instance in &mut white.instances {
            let mut material = (*instance.material.wait()?).clone();
            material.base_color = [1.0; 4];
            instance.material = assets.add(material);
        }
        renderer.set_scene_visible(index, false)?;
        renderer.add_scene_blocking(&assets.add(white))?;
        renderer.set_skybox_blocking(&materials::cubemap(&assets, 1, |_| Vec3::ONE))?;
        renderer.set_lighting(sky)?;
        let furnace = render(&mut renderer, 512)?;
        for cell in materials::grid() {
            let point = camera
                .view_projection()
                .project_point3(Vec3::from_array(cell.center));
            let x = ((point.x * 0.5 + 0.5) * WIDTH as f32) as usize;
            let y = ((0.5 - point.y * 0.5) * HEIGHT as f32) as usize;
            let center = |image: &LinearImage| {
                let mut sum = Vec3::ZERO;
                for dy in y - 1..=y + 1 {
                    for dx in x - 1..=x + 1 {
                        sum += Vec3::from_array(image.pixels()[dy * WIDTH as usize + dx]);
                    }
                }
                sum / 9.0
            };
            let combined = center(&standard);
            ensure!(
                (combined - center(&sun)).max_element() > 0.001,
                "missing studio IBL at ({}, {})",
                cell.row,
                cell.column
            );
            // A mirror can reflect the directional light away from the camera.
            if cell.metallic < 1.0 {
                ensure!(
                    (combined - center(&ibl)).max_element() > 0.001,
                    "missing directional light at ({}, {})",
                    cell.row,
                    cell.column
                );
            }
            if cell.metallic != 0.0 && cell.metallic != 1.0 {
                continue;
            }
            let error = (center(&furnace) - Vec3::ONE).abs().max_element();
            ensure!(
                error < 0.08,
                "white furnace ({}, {}) error {error}",
                cell.row,
                cell.column
            );
        }
        gpu.wait_idle()
    })
}
