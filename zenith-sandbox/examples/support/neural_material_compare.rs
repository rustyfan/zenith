use super::validation::{self, Inference, Measurement, SIZES};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
use zenith::{
    renderer::NeuralBackend,
    rhi::{Gpu, GraphicsMode, ShaderOptions},
};

pub const CANDIDATES: [(&str, NeuralBackend); 3] = [
    ("cooperative-vector", NeuralBackend::CooperativeVector),
    ("cooperative-matrix", NeuralBackend::CooperativeMatrix),
    ("cooperative-matrix2", NeuralBackend::CooperativeMatrix2),
];

#[derive(Serialize)]
struct Pair {
    width: u32,
    height: u32,
    baseline: Measurement,
    candidate: Measurement,
    gpu_delta_ms: f64,
}

pub struct Comparison {
    candidate: &'static str,
    device: String,
    driver: String,
    mode: GraphicsMode,
    validation: bool,
    shader_debug: bool,
    cases: Vec<Pair>,
}

pub fn run(gpu: &Arc<Gpu>, (name, candidate): (&'static str, NeuralBackend)) -> Result<Comparison> {
    let shader_debug = ShaderOptions::debug_from_env()?;
    let mut inference = Inference::new(gpu, Some(candidate))?;
    let mut cases = Vec::with_capacity(SIZES.len());
    for (width, height) in SIZES {
        let mut measure = |backend: NeuralBackend| -> Result<Measurement> {
            let sample = inference.measure(backend, width, height)?;
            sample.check(backend)?;
            Ok(sample)
        };
        let baseline = measure(NeuralBackend::Scalar)
            .with_context(|| format!("baseline at {width}x{height}"))?;
        let candidate =
            measure(candidate).with_context(|| format!("candidate at {width}x{height}"))?;
        cases.push(Pair {
            width,
            height,
            gpu_delta_ms: candidate.gpu_ms - baseline.gpu_ms,
            baseline,
            candidate,
        });
    }
    Ok(Comparison {
        candidate: name,
        device: gpu.info.name.clone(),
        driver: gpu.info.driver_info.clone(),
        mode: gpu.graphics_mode(),
        validation: gpu.instance().validation_enabled(),
        shader_debug,
        cases,
    })
}

impl Comparison {
    pub fn report(&self) -> Value {
        json!({
            "evidence": "exploratory",
            "build": {
                "debug_assertions": cfg!(debug_assertions),
                "shader_debug": self.shader_debug,
            },
            "device": {
                "name": self.device,
                "driver": self.driver,
                "graphics_mode": match self.mode {
                    GraphicsMode::Full => "full",
                    GraphicsMode::Capture => "capture",
                },
                "vulkan_validation": self.validation,
            },
            "baseline": "scalar-fp32",
            "candidate": self.candidate,
            "controls": {
                "uv": "texel_center",
                "channels": ["r", "g", "b", "roughness"],
                "timing": "gpu_inference_pass",
                "delta": "candidate_minus_baseline",
                "samples_per_backend_per_size": 1,
            },
            "limits_exclusive": {
                "cpu_rmse": validation::CPU_RMSE_LIMIT,
                "max_cpu_error": validation::MAX_CPU_ERROR_LIMIT,
                "reference_rmse": validation::REFERENCE_RMSE_LIMIT,
            },
            "cases": self.cases,
        })
    }
}
