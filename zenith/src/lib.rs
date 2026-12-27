use crate::main_loop::EngineLoop;
use anyhow::Result;
use std::sync::OnceLock;
use zenith_core::log;

mod app;
mod engine;
mod headless;
mod main_loop;

pub use app::{App, RenderContext, RenderableApp};
pub use engine::Engine;
pub use headless::run_headless;
pub use zenith_core::cli::EngineArgs as Args;

pub use zenith_asset as asset;
pub use zenith_core as core;
pub use zenith_renderer as renderer;
pub use zenith_rendergraph as rendergraph;
pub use zenith_rhi as rhi;
#[cfg(feature = "ui")]
pub use zenith_ui as ui;

/// Launch main engine loop with specific App.
pub fn launch<A: RenderableApp>() -> Result<()> {
    zenith_core::profile::begin_startup();
    launch_with_args::<A>(&Args::parse_args())
}

pub fn launch_with_args<A: RenderableApp>(args: &Args) -> Result<()> {
    let mode = initialize(args)?;
    EngineLoop::new(A::new(args)?, mode)?.run()
}

fn initialize(args: &Args) -> Result<rhi::GraphicsMode> {
    static LOGGER: OnceLock<Result<log::LevelFilter>> = OnceLock::new();
    let level = args.log_level.into();
    let active = LOGGER.get_or_init(|| log::initialize(level).map(|()| level));
    match active {
        Ok(initial) => anyhow::ensure!(*initial == level, "log level already set to {initial}"),
        Err(error) => anyhow::bail!("{error:#}"),
    }
    zenith_core::profile::initialize()?;
    match args.graphics_mode.as_deref() {
        Some("capture") => Ok(rhi::GraphicsMode::Capture),
        Some("full") => Ok(rhi::GraphicsMode::Full),
        None => rhi::GraphicsMode::from_env(),
        Some(mode) => anyhow::bail!("unknown graphics mode {mode:?}"),
    }
}

fn validation_from_env() -> Result<bool> {
    match std::env::var("ZENITH_VALIDATION").as_deref() {
        Ok("0") => Ok(false),
        Ok("1") => Ok(true),
        Err(std::env::VarError::NotPresent) => Ok(cfg!(debug_assertions)),
        _ => anyhow::bail!("ZENITH_VALIDATION must be 0 or 1"),
    }
}
