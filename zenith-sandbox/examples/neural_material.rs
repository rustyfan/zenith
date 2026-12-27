#[cfg(feature = "ui")]
#[path = "support/neural_material_app.rs"]
mod app;
#[path = "support/neural_material_validation.rs"]
mod validation;

fn main() -> anyhow::Result<()> {
    if std::env::args().any(|arg| arg == "validate") {
        return validation::run();
    }
    #[cfg(feature = "ui")]
    return zenith::launch::<app::NeuralMaterialApp>();

    #[cfg(not(feature = "ui"))]
    anyhow::bail!(
        "use 'validate' for a windowless run or enable the 'ui' feature for interactive mode"
    )
}
