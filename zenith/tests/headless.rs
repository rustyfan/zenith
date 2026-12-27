use std::sync::{Arc, Weak};
use zenith::{rhi::GraphicsMode, run_headless, Args};

#[test]
#[ignore = "requires Vulkan and validation"]
fn a_failed_run_releases_its_device_and_does_not_poison_the_next_run() -> anyhow::Result<()> {
    let args = Args {
        log_level: Default::default(),
        graphics_mode: Some("full".into()),
        args: vec![],
    };
    let mut previous = Weak::new();
    let error = run_headless(&args, true, |gpu| -> anyhow::Result<()> {
        previous = Arc::downgrade(gpu);
        anyhow::bail!("experiment failed")
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "experiment failed");
    assert!(previous.upgrade().is_none());

    let mode = run_headless(&args, true, |gpu| {
        previous = Arc::downgrade(gpu);
        assert!(gpu.instance().validation_enabled());
        Ok(gpu.graphics_mode())
    })?;
    assert_eq!(mode, GraphicsMode::Full);
    assert!(previous.upgrade().is_none());
    Ok(())
}
