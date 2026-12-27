use crate::rhi::{Gpu, Instance};
use crate::Args;
use anyhow::{ensure, Result};
use std::sync::Arc;

pub fn run_headless<T>(
    args: &Args,
    require_validation: bool,
    run: impl FnOnce(&Arc<Gpu>) -> Result<T>,
) -> Result<T> {
    let mode = crate::initialize(args)?;
    let instance = Instance::new(&[], require_validation || crate::validation_from_env()?)?;
    ensure!(
        !require_validation || instance.validation_enabled(),
        "Vulkan validation layers are required"
    );
    let adapter = std::env::var("ZENITH_ADAPTER").ok();
    let gpu = Gpu::new_headless(instance.clone(), adapter.as_deref(), mode)?;
    let result = run(&gpu);
    drop(gpu);
    let errors = instance.validation_errors();
    ensure!(
        errors.is_empty(),
        "Vulkan validation reported errors: {errors:?}"
    );
    result
}
