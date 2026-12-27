#[cfg(feature = "ui")]
#[path = "support/neural_material_app.rs"]
mod app;
#[path = "support/neural_material_compare.rs"]
mod compare;
#[path = "support/neural_material_validation.rs"]
mod validation;

use anyhow::Result;
use clap::{builder::PossibleValue, Arg, Command, CommandFactory, FromArgMatches};
use serde::Serialize;
use serde_json::{json, Value};
use std::{io::Write, process::ExitCode, time::SystemTime};
use zenith::{rhi::UnsupportedHardware, Args};

fn command() -> Command {
    let guide = "See docs/cli.md for usage and examples.";
    let compare = Command::new("compare")
        .about("Compare one GPU backend with scalar FP32 and print JSON v1")
        .arg(
            Arg::new("candidate")
                .value_name("BACKEND")
                .help("Select one candidate supported by the device")
                .required(true)
                .value_parser(compare::CANDIDATES.map(|(id, backend)| {
                    PossibleValue::new(id).help(backend.label())
                })),
        )
        .after_help(guide)
        .after_long_help(
            "Requires full mode and GPU timestamps. Both backends run once per size\n\
             (1x1, 19x7 and 256x256 texels). Errors combine RGB and roughness in [0, 1].\n\
             gpu_delta_ms is candidate minus baseline, in milliseconds of GPU inference.\n\n\
             stdout carries one JSON v1 document. Diagnostics go to stderr.\n\
             Exit codes\n  0 success, 1 run failed, 2 invalid arguments\n  3 missing input, 4 unsupported hardware\n\n\
             cargo run -q -p zenith-sandbox --example neural_material -- compare cooperative-vector\n\n\
             See docs/cli.md and zenith-sandbox/schemas/neural-material-compare.v1.json.",
        );
    let validate = Command::new("validate")
        .about("Check every enabled backend and save a CSV report and BMP captures")
        .after_help(guide)
        .after_long_help(
            "Requires the Vulkan validation layer and GPU timestamps. Runs without a window.\n\
             Overwrites target/neural-material/validation.csv and one 1280x720 BMP\n\
             per enabled backend in the same directory.\n\n\
             cargo run -q -p zenith-sandbox --example neural_material -- validate\n\n\
             See docs/cli.md for the quality limits.",
        );
    Args::command()
        .name("neural_material")
        .version(env!("CARGO_PKG_VERSION"))
        .override_usage((!cfg!(feature = "ui")).then_some("neural_material [OPTIONS] <COMMAND>"))
        .about(if cfg!(feature = "ui") {
            "View a neural material by default, or run a headless inference check."
        } else {
            "Run a headless neural material check. The viewer requires the ui feature."
        })
        .mut_arg("args", |arg| arg.hide(true))
        .subcommand(compare)
        .subcommand(validate)
        .after_help(guide)
        .after_long_help(
            "Run inference from the workspace root with Slang and a compatible Vulkan adapter.\n\
             Put engine options before the command. Use 'help compare' or 'help validate'.\n\n\
             cargo run -q -p zenith-sandbox --example neural_material -- compare cooperative-vector\n\n\
             See docs/cli.md for setup, environment variables and output formats.",
        )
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

#[test]
fn help_and_guide_cover_the_public_cli() {
    let guide = include_str!("../../docs/cli.md");
    let mut cli = command();
    cli.build();
    let commands = cli.get_subcommands().filter(|cmd| cmd.get_name() != "help");
    for cmd in std::iter::once(&cli).chain(commands) {
        let help = cmd.clone().render_long_help().to_string();
        assert!(help.contains("docs/cli.md"));
        let check = |name: &str| {
            for (source, text) in [("docs/cli.md", guide), (cmd.get_name(), help.as_str())] {
                let mut words =
                    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
                assert!(words.any(|word| word == name), "missing {name} in {source}");
            }
        };
        check(cmd.get_name());
        for arg in cmd.get_arguments().filter(|arg| !arg.is_hide_set()) {
            if let Some(short) = arg.get_short() {
                check(&format!("-{short}"));
            }
            if let Some(long) = arg.get_long() {
                check(&format!("--{long}"));
            }
            for value in arg.get_possible_values() {
                check(value.get_name());
            }
        }
    }
}
