#[cfg(feature = "ui")]
#[path = "support/neural_material_app.rs"]
mod app;
#[path = "support/neural_material_compare.rs"]
mod compare;
#[path = "support/neural_material_validation.rs"]
mod validation;

use anyhow::Result;
use clap::{Arg, Command, CommandFactory, FromArgMatches};
use serde::Serialize;
use serde_json::{json, Value};
use std::{io::Write, process::ExitCode, time::SystemTime};
use zenith::{rhi::UnsupportedHardware, Args};

fn command() -> Command {
    Args::command()
        .about("Neural material inference")
        .mut_arg("args", |arg| arg.hide(true))
        .subcommand(Command::new("validate")
            .about("Check every backend with Vulkan validation and save CSV and BMP files to target/neural-material"))
        .subcommand(Command::new("compare")
            .about("Compare scalar FP32 against one backend at 1x1, 19x7 and 256x256 texels")
            .arg(Arg::new("candidate").required(true)
                .value_parser(compare::CANDIDATES.map(|(id, _)| id)))
            .after_help("Prints one JSON v1 result. GPU times cover inference only (ms). Errors use normalized RGB and roughness [0, 1].\n\
                Exit codes: 0 success, 1 run failed, 2 invalid arguments, 3 missing input, 4 unsupported hardware.\n\
                Schema: zenith-sandbox/schemas/neural-material-compare.v1.json\n\
                Example: neural_material compare cooperative-vector"))
        .after_help("Run from the workspace root with Slang and a compatible Vulkan adapter.\n\
            Put engine options before the command. Omit the command for the viewer (requires ui).")
}

fn main() -> Result<ExitCode> {
    let matches = match command().try_get_matches() {
        Ok(matches) => matches,
        Err(error) if !error.use_stderr() => {
            error.print()?;
            return Ok(ExitCode::SUCCESS);
        }
        Err(error) => return Failure::InvalidArguments.report(&error.to_string()),
    };
    let args = Args::from_arg_matches(&matches)?;
    if !args.args.is_empty() {
        return Failure::InvalidArguments
            .report("Expected 'validate' or 'compare <candidate>'. See --help.");
    }
    match matches.subcommand() {
        Some(("compare", params)) => {
            let name = params.get_one::<String>("candidate").unwrap();
            let candidate = compare::CANDIDATES
                .into_iter()
                .find(|(id, _)| id == name)
                .unwrap();
            return match zenith::run_headless(&args, false, |gpu| compare::run(gpu, candidate)) {
                Ok(comparison) => emit(0, json!({"status": "ok", "result": comparison.report()})),
                Err(error) => Failure::classify(&error).report(&format!("{error:#}")),
            };
        }
        Some(("validate", _)) => {
            let directory = zenith::run_headless(&args, true, validation::run)?;
            println!(
                "Neural material validation passed. Captures: {}",
                directory.display()
            );
        }
        None => {
            #[cfg(feature = "ui")]
            {
                zenith::core::profile::begin_startup();
                zenith::launch_with_args::<app::NeuralMaterialApp>(&args)?;
            }
            #[cfg(not(feature = "ui"))]
            anyhow::bail!("use 'validate' or 'compare' for a windowless run or enable the 'ui' feature for interactive mode")
        }
        _ => unreachable!(),
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Failure {
    RunFailed = 1,
    InvalidArguments = 2,
    MissingInput = 3,
    UnsupportedHardware = 4,
}

impl Failure {
    fn classify(error: &anyhow::Error) -> Self {
        if error.is::<UnsupportedHardware>() {
            Self::UnsupportedHardware
        } else if error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|cause| cause.kind() == std::io::ErrorKind::NotFound)
        {
            Self::MissingInput
        } else {
            Self::RunFailed
        }
    }

    fn report(self, message: &str) -> Result<ExitCode> {
        eprintln!("{message}");
        emit(
            self as u8,
            json!({"status": "error", "error": {"code": self, "message": message}}),
        )
    }
}

fn emit(exit: u8, mut document: Value) -> Result<ExitCode> {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    document["schema_version"] = json!(1);
    document["command"] = json!("neural_material.compare");
    document["run_id"] = json!(format!("{nanos}-{}", std::process::id()));
    writeln!(std::io::stdout().lock(), "{document}")?;
    Ok(ExitCode::from(exit))
}
