use super::{
    materials,
    path_tracing_scene::{frame_cerberus, room_environment, ExampleScene as Scene, HDR_MAP},
    HEIGHT, WIDTH,
};
use anyhow::{ensure, Context, Result};
use clap::{CommandFactory, FromArgMatches, Subcommand};
use serde_json::json;
use std::{fs, path::PathBuf, time::SystemTime};
use zenith::{
    asset::{texture::Texture, AssetServer, FileSource},
    renderer::{
        analyze::{LinearImage, MeasurementPlan, PathTracingAnalysis},
        PathSampler, PathSampling, PathTracingBatch, RenderMode, WorldRenderer,
    },
    rhi::{Descriptors, ShaderOptions},
    Args,
};

#[derive(Debug, clap::Args)]
struct Options {
    /// Built-in scene with a fixed camera and lighting
    #[arg(long, value_enum, default_value_t = Scene::Materials)]
    scene: Scene,
    /// Material page (materials only). Lit is currently the entire set.
    #[arg(long, value_parser = ["lit", "all"])]
    model: Option<String>,
    /// Image width in pixels
    #[arg(long, default_value_t = WIDTH, value_parser = clap::value_parser!(u32).range(1..))]
    width: u32,
    /// Image height in pixels
    #[arg(long, default_value_t = HEIGHT, value_parser = clap::value_parser!(u32).range(1..))]
    height: u32,
    /// Maximum path bounces, from 1 to 8
    #[arg(long, default_value_t = PathTracingBatch::default().max_bounces, value_parser = clap::value_parser!(u32).range(1..=8))]
    max_bounces: u32,
    /// First zero-based sample index. All indices in the run must fit in u32.
    #[arg(long, default_value_t = 0)]
    first_sample: u32,
    /// Owen-scrambled Sobol or the original PCG path sampler
    #[arg(long, value_parser = ["sobol", "pcg"], default_value = "sobol")]
    sampler: String,
    /// Sample the sky explicitly and combine it with BxDF sampling. Use off for BxDF-only replay.
    #[arg(long, value_parser = ["on", "off"], default_value = "on")]
    environment_mis: String,
    /// Capture seed, or the initial seed for a measurement
    #[arg(long, default_value_t = 0)]
    seed: u32,
    /// New or empty output directory [default: target/path-tracing/<run-id>]
    #[arg(long, value_name = "DIR")]
    output: Option<PathBuf>,
}

impl Options {
    fn sampling(&self) -> PathSampling {
        PathSampling {
            sampler: if self.sampler == "pcg" {
                PathSampler::Pcg
            } else {
                PathSampler::OwenSobol
            },
            seed: self.seed,
            environment_mis: self.environment_mis == "on",
        }
    }
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Save the same frame as linear HDR capture.pfm and display-ready capture.bmp
    #[command(
        after_long_help = "Example: path_tracing capture --scene materials --model lit --spp 16 --output target/lit"
    )]
    Capture {
        #[command(flatten)]
        options: Options,
        /// Samples per pixel
        #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..))]
        spp: u32,
    },
    /// Export linear HDR RMSE and sample variance for independent trials
    #[command(
        after_long_help = "Writes metrics.csv, trials.csv, reference.pfm and one PFM per trial.\n\
        Trials occupy disjoint sample ranges in SPP list order. The reference follows all trials.\n\
        Sobol trials and the reference use separate scrambles. Match sampler and environment MIS in\n\
        run.json, then use each image's first_sample, spp and seed from trials.csv or run.json.\n\
        RMSE pools squared RGB errors over pixels and trials. Variance averages the per-channel,\n\
        per-pixel sample variance across trials (denominator N-1). No exposure or tone mapping.\n\n\
        Example: path_tracing measure --scene materials --model all --spp 16,64 --trials 8 --reference-spp 4096"
    )]
    Measure {
        #[command(flatten)]
        options: Options,
        /// Comma-separated, distinct positive sample counts per pixel
        #[arg(long, value_delimiter = ',', default_value = "16,32,64,128", value_parser = clap::value_parser!(u32).range(1..))]
        spp: Vec<u32>,
        /// Independent renders per SPP level (at least 2)
        #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u32).range(2..))]
        trials: u32,
        /// Samples per pixel in the independent reference image
        #[arg(long, default_value_t = 4096, value_parser = clap::value_parser!(u32).range(1..))]
        reference_spp: u32,
        /// Record path tracing pass milliseconds per trial (requires GPU timestamps)
        #[arg(long)]
        gpu_time: bool,
    },
    /// Compare two Zenith PFM files on linear HDR RGB without a GPU. Print RMSE as JSON.
    Compare {
        #[arg(long)]
        baseline: PathBuf,
        #[arg(long)]
        candidate: PathBuf,
    },
    /// Run the reference checks (also the default without arguments)
    Validate,
}

fn command() -> clap::Command {
    Action::augment_subcommands(Args::command())
        .name("path_tracing")
        .mut_arg("args", |arg| arg.hide(true))
        .about("Capture, measure or compare path-traced images without opening a window.")
        .after_help("Run from the workspace root with Slang and Vulkan ray tracing in full mode.\n\
            With no command, validates reference scenes in ZENITH_PATH_TRACING_DIR or target/path-tracing-validation.\n\
            Capture and measure save run.json and print it to stdout. Use 'help capture' or 'help measure'.")
}

pub(super) fn run() -> Result<()> {
    execute(command().get_matches())
}

fn execute(matches: clap::ArgMatches) -> Result<()> {
    let args = Args::from_arg_matches(&matches)?;
    ensure!(
        args.args.is_empty(),
        "unknown arguments, see path_tracing --help"
    );
    let action = if matches.subcommand().is_none() {
        Action::Validate
    } else {
        Action::from_arg_matches(&matches)?
    };
    let (options, plan, batch) = match action {
        Action::Validate => return super::validate(&args),
        Action::Compare {
            baseline,
            candidate,
        } => {
            let reference = LinearImage::load_pfm(&baseline)?;
            let image = LinearImage::load_pfm(&candidate)?;
            let (width, height) = reference.dimensions();
            let report = json!({
                "schema_version": 1, "command": "path_tracing.compare",
                "baseline": baseline, "candidate": candidate, "width": width, "height": height,
                "color_space": "linear HDR RGB", "rmse": reference.rmse(&image)?,
                "baseline_mean_luminance": reference.mean_luminance(),
                "candidate_mean_luminance": image.mean_luminance(),
            });
            println!("{report}");
            return Ok(());
        }
        Action::Capture { options, spp } => {
            let batch = PathTracingBatch {
                first_sample: options.first_sample,
                sample_count: spp,
                max_bounces: options.max_bounces,
                sampling: options.sampling(),
            };
            batch.validate()?;
            (options, None, batch)
        }
        Action::Measure {
            options,
            spp,
            trials,
            reference_spp,
            gpu_time,
        } => {
            let plan = MeasurementPlan {
                spp,
                trials,
                first_sample: options.first_sample,
                reference_spp,
                max_bounces: options.max_bounces,
                sampling: options.sampling(),
                profile_gpu: gpu_time,
            };
            let reference = plan.reference_batch()?;
            (options, Some(plan), reference)
        }
    };
    let Options {
        scene,
        model,
        width,
        height,
        max_bounces,
        first_sample,
        sampler,
        environment_mis: _,
        seed,
        output,
    } = options;
    ensure!(
        scene == Scene::Materials || model.is_none(),
        "--model is only valid with --scene materials"
    );
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let id = format!("{nanos}-{}", std::process::id());
    let directory = output.unwrap_or_else(|| PathBuf::from("target/path-tracing").join(&id));
    fs::create_dir_all(&directory).with_context(|| format!("creating {}", directory.display()))?;
    ensure!(
        fs::read_dir(&directory)?.next().is_none(),
        "output directory must be empty: {}",
        directory.display()
    );

    let report = zenith::run_headless(&args, false, |gpu| {
        let descriptors = Descriptors::new(gpu, 1024, 64)?;
        let assets = AssetServer::builder()
            .source(FileSource::new(std::env::var_os("ZENITH_CONTENT").unwrap_or_else(|| "content".into())))
            .cache_dir(std::env::var_os("ZENITH_ASSET_CACHE").unwrap_or_else(|| "asset".into()))
            .with_builtin_assets().build()?;
        let content = scene.load(&assets)?;
        let (sky, ibl) = match scene {
            Scene::Materials => (materials::studio(&assets), "studio-v1"),
            Scene::ColoredRoom => (room_environment(&assets), "room-v1"),
            Scene::Cerberus | Scene::LivingRoom2 => (assets.load_blocking::<Texture>(HDR_MAP)?, HDR_MAP),
        };
        let mut camera = scene.camera(width as f32 / height as f32);
        let geometry = content.wait()?;
        if scene == Scene::Cerberus {
            ensure!(frame_cerberus(&geometry, &mut camera), "cannot frame Cerberus geometry");
        }
        let mut renderer = WorldRenderer::new(gpu, &descriptors, width, height)?;
        renderer.set_render_mode(RenderMode::PathTracing)?;
        renderer.set_skybox(gpu, &descriptors, &sky)?;
        renderer.add_scene(gpu, &descriptors, &content)?;
        scene.set_lighting(&mut renderer)?;
        let lighting = renderer.lighting_settings();
        let light = lighting.directional;
        let mut report = json!({
            "schema_version": 1, "run_id": id, "output": directory,
            "device": gpu.info.name, "driver": gpu.info.driver_info,
            "vulkan_validation": gpu.instance().validation_enabled(),
            "shader_debug": ShaderOptions::debug_from_env()?,
            "scene": scene, "width": width, "height": height, "max_bounces": max_bounces,
            "first_sample": first_sample, "multiple_scattering": lighting.multiple_scattering,
            "sampler": sampler, "seed": seed, "environment_mis": batch.sampling.environment_mis,
            "camera": {"position": camera.position().to_array(), "forward": camera.forward().to_array(),
                "projection": camera.projection().to_cols_array()},
            "directional": {"direction_to_light": light.direction_to_light.to_array(),
                "color": light.color.to_array(), "intensity": light.intensity},
            "ibl": {"source": ibl, "intensity": lighting.sky_intensity},
            "exposure": renderer.post_processing_settings().exposure,
            "tone_mapping": "ACES", "color_space": "linear HDR RGB",
        });
        if scene == Scene::Materials {
            report["model"] = json!("lit");
            report["grid"] = json!({
                "base_color": materials::BASE_COLOR, "radius": materials::sphere_mesh::RADIUS,
                "cells": materials::grid().collect::<Vec<_>>(),
            });
        }
        let mut analysis = PathTracingAnalysis::new(gpu, &descriptors, &mut renderer, &camera, width, height)?;
        if let Some(plan) = &plan {
            let rows = analysis.measure(plan, &directory)?;
            report["command"] = json!("path_tracing.measure");
            report["gpu_time"] = json!(plan.profile_gpu);
            report["reference"] = json!({
                "first_sample": batch.first_sample, "spp": batch.sample_count, "image": "reference.pfm",
                "seed": batch.sampling.seed
            });
            report["metrics"] = json!("metrics.csv");
            report["trials"] = json!("trials.csv");
            report["results"] = plan.spp.iter().zip(rows).map(|(spp, row)| json!({
                "spp": spp, "trials": row.trials, "rmse": row.rmse, "variance": row.variance,
            })).collect();
        } else {
            analysis.capture(batch, &directory.join("capture"))?;
            report["command"] = json!("path_tracing.capture");
            report["spp"] = json!(batch.sample_count);
            report["hdr"] = json!("capture.pfm");
            report["display"] = json!("capture.bmp");
            report["display_encoding"] = json!("sRGB");
        }
        Ok(report)
    }).with_context(|| format!("path tracing in {}", directory.display()))?;
    let manifest = directory.join("run.json");
    fs::write(&manifest, serde_json::to_vec_pretty(&report)?)
        .with_context(|| format!("writing {}", manifest.display()))?;
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_covers_every_pair_in_view() -> Result<()> {
        use glam::{Mat4, Vec3};
        use zenith::asset::material::ShadingModel;

        let assets = AssetServer::builder().build()?;
        let scene = Scene::Materials.load(&assets)?.wait()?;
        assert_eq!(scene.instances.len(), 18);
        for (index, instance) in scene.instances.iter().enumerate() {
            let material = instance.material.wait()?;
            assert_eq!(material.shading_model, ShadingModel::Opaque);
            assert_eq!(material.metallic, [0.0, 0.5, 1.0][index / 6]);
            assert_eq!(material.roughness, (index % 6) as f32 / 5.0);
            assert_eq!(material.base_color, materials::BASE_COLOR);
            let transform = Mat4::from_cols_array(&instance.transform);
            for aspect in [1.0, 16.0 / 9.0, 32.0 / 9.0, 9.0 / 16.0] {
                let mvp = Scene::Materials.camera(aspect).view_projection() * transform;
                for vertex in &instance.mesh.wait()?.vertices {
                    let point = mvp.project_point3(Vec3::from_array(vertex.position));
                    assert!(point.x.abs() < 1.0 && point.y.abs() < 1.0 && point.z > 0.0);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn help_and_parameter_limits_are_available_without_a_gpu() {
        for args in [
            &["--help"][..],
            &["help", "capture"],
            &["help", "measure"],
            &["help", "compare"],
        ] {
            let error = command()
                .no_binary_name(true)
                .try_get_matches_from(args)
                .unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        }
        for args in [
            ["capture", "--width", "0"],
            ["capture", "--height", "0"],
            ["capture", "--scene", "unknown"],
            ["capture", "--scene", "spheres"],
            ["measure", "--scene", "furnace"],
            ["capture", "--model", "hair"],
            ["measure", "--model", "clearcoat"],
            ["capture", "--max-bounces", "9"],
            ["capture", "--spp", "0"],
            ["capture", "--sampler", "random"],
            ["measure", "--environment-mis", "maybe"],
            ["measure", "--seed", "4294967296"],
            ["measure", "--spp", "4,0"],
            ["measure", "--trials", "1"],
            ["measure", "--reference-spp", "0"],
            ["compare", "--baseline", "before.pfm"],
            ["compare", "--candidate", "after.pfm"],
        ] {
            assert!(
                command()
                    .no_binary_name(true)
                    .try_get_matches_from(args)
                    .is_err(),
                "{args:?}"
            );
        }
    }

    #[test]
    fn model_is_specific_to_materials() {
        let args = ["capture", "--scene", "room", "--model", "lit"];
        let matches = command()
            .no_binary_name(true)
            .try_get_matches_from(args)
            .unwrap();
        assert!(execute(matches)
            .unwrap_err()
            .to_string()
            .contains("--model"));
    }

    #[test]
    #[ignore = "requires Vulkan ray tracing and Slang"]
    fn lit_and_complete_sweep_share_parameters_and_hdr() -> Result<()> {
        std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos();
        let root = format!("target/validation/path-tracing-test-{stamp}");
        let run = |name: &str, model: &str, extra: &[&str]| -> Result<serde_json::Value> {
            let path = format!("{root}/{name}");
            let args = [name, "--model", model, "--spp", "16", "--output", &path];
            execute(
                command()
                    .no_binary_name(true)
                    .try_get_matches_from(args.into_iter().chain(extra.iter().copied()))?,
            )?;
            Ok(serde_json::from_slice(&fs::read(format!(
                "{path}/run.json"
            ))?)?)
        };
        let lit = run("capture", "lit", &[])?;
        let sweep = run(
            "measure",
            "all",
            &["--trials", "2", "--reference-spp", "4096", "--gpu-time"],
        )?;
        for key in [
            "scene",
            "model",
            "grid",
            "camera",
            "directional",
            "ibl",
            "exposure",
            "tone_mapping",
            "multiple_scattering",
            "max_bounces",
            "sampler",
            "environment_mis",
            "seed",
        ] {
            assert_eq!(lit[key], sweep[key], "{key}");
        }
        assert_eq!(lit["scene"], "materials");
        assert_eq!(lit["model"], "lit");
        assert_eq!(lit["grid"]["cells"].as_array().unwrap().len(), 18);
        assert_eq!(lit["directional"]["intensity"], 1.0);
        assert_eq!(lit["ibl"]["intensity"], 1.0);
        assert_eq!(lit["exposure"], 1.0);
        assert_eq!(lit["tone_mapping"], "ACES");
        assert_eq!(lit["multiple_scattering"], true);
        assert_eq!(lit["max_bounces"], 4);
        assert_eq!(lit["environment_mis"], true);
        assert!(sweep["results"][0]["variance"].as_f64().unwrap() > 0.0);
        assert!(
            fs::read(format!("{root}/capture/capture.pfm"))?
                == fs::read(format!("{root}/measure/spp-16-trial-0.pfm"))?
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires Vulkan ray tracing, Slang and the included render assets"]
    fn capture_replays_measurement_trials_and_reference() -> Result<()> {
        std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_nanos();
        let run = |name: &str, args: &[&str]| -> Result<PathBuf> {
            let path = format!("target/validation/path-tracing-test-{stamp}/{name}");
            let common = [
                "--scene", "room", "--width", "31", "--height", "17", "--output", &path,
            ];
            execute(
                command()
                    .no_binary_name(true)
                    .try_get_matches_from(args.iter().copied().chain(common))?,
            )?;
            Ok(path.into())
        };
        let measure = run(
            "measure",
            &[
                "measure",
                "--first-sample",
                "11",
                "--spp",
                "129,3",
                "--trials",
                "2",
                "--reference-spp",
                "257",
                "--seed",
                "19",
                "--environment-mis",
                "off",
                "--gpu-time",
            ],
        )?;
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(measure.join("run.json"))?)?;
        assert_eq!(manifest["reference"]["first_sample"], 275);
        assert_eq!(manifest["sampler"], "sobol");
        assert_eq!(manifest["environment_mis"], false);
        assert_eq!(manifest["reference"]["seed"], 283);
        assert_eq!(manifest["gpu_time"], true);
        let rows = fs::read_to_string(measure.join("trials.csv"))?;
        let reference = LinearImage::load_pfm(&measure.join("reference.pfm"))?;
        for row in rows.lines().skip(1) {
            let fields: Vec<_> = row.split(',').collect();
            let image = LinearImage::load_pfm(&measure.join(fields[4]))?;
            assert_eq!(reference.rmse(&image)?, fields[3].parse::<f64>()?);
            assert_eq!(
                fields[5].parse::<u32>()?,
                19 + fields[2].parse::<u32>()? - 11
            );
            assert_eq!(fields[6].parse::<f64>()?, image.mean_luminance());
            assert!(fields[7].parse::<f64>()? > 0.0);
        }
        let starts: Vec<_> = rows
            .lines()
            .skip(1)
            .map(|r| r.split(',').nth(2).unwrap())
            .collect();
        assert_eq!(starts, ["11", "140", "269", "272"]);
        let metrics = fs::read_to_string(measure.join("metrics.csv"))?;
        assert_eq!(metrics.lines().count(), 3);
        for (i, row) in metrics.lines().skip(1).enumerate() {
            let fields: Vec<_> = row.split(',').collect();
            let result = &manifest["results"][i];
            assert_eq!(fields[3].parse::<u32>()?, result["spp"]);
            for (field, key) in [(7, "rmse"), (8, "variance")] {
                let value = fields[field].parse::<f64>()?;
                assert!(value > 0.0 && (value - result[key].as_f64().unwrap()).abs() < 1e-12);
            }
        }
        for (first, seed, spp, file) in [
            ("11", "19", "129", "spp-129-trial-0.pfm"),
            ("272", "280", "3", "spp-3-trial-1.pfm"),
            ("275", "283", "257", "reference.pfm"),
        ] {
            let capture = run(
                first,
                &[
                    "capture",
                    "--first-sample",
                    first,
                    "--spp",
                    spp,
                    "--seed",
                    seed,
                    "--environment-mis",
                    "off",
                ],
            )?;
            let hdr = fs::read(capture.join("capture.pfm"))?;
            assert!(hdr.starts_with(b"PF\n31 17\n-1.0\n"));
            assert_eq!(hdr, fs::read(measure.join(file))?);
            let bmp = fs::read(capture.join("capture.bmp"))?;
            assert_eq!(&bmp[18..22], &31i32.to_le_bytes());
            assert_eq!(&bmp[22..26], &(-17i32).to_le_bytes());
            assert_eq!(bmp.len(), 54 + 31 * 17 * 4);
        }
        Ok(())
    }
}
