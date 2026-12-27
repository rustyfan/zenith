#[cfg(feature = "ui")]
#[path = "support/bxdf_lab_app.rs"]
mod app;
#[path = "support/einar_scene.rs"]
mod einar;
#[path = "support/bxdf_scene.rs"]
mod scene;
#[path = "support/bxdf_validation.rs"]
mod validation;

fn main() -> anyhow::Result<()> {
    if std::env::args().any(|arg| arg == "validate") {
        return validation::run();
    }
    #[cfg(feature = "ui")]
    return zenith::launch::<app::BxdfLab>();

    #[cfg(not(feature = "ui"))]
    anyhow::bail!(
        "use 'validate' for a windowless run or enable the 'ui' feature for interactive mode"
    )
}
