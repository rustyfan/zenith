#[path = "bmp.rs"]
mod bmp;

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use zenith::{
    renderer::{NeuralBackend, NeuralMaterialRenderer},
    rendergraph::{RenderGraphBuilder, ResourceCache},
    rhi::{vk, Access, Descriptors, Gpu, MemoryDomain, TextureDesc},
};

pub const SIZES: [(u32, u32); 3] = [(1, 1), (19, 7), (256, 256)];
pub const CPU_RMSE_LIMIT: f64 = 0.003;
pub const MAX_CPU_ERROR_LIMIT: f64 = 0.025;
pub const REFERENCE_RMSE_LIMIT: f64 = 0.035;

#[derive(Debug, Serialize)]
pub struct Measurement {
    pub gpu_ms: f64,
    cpu_rmse: f64,
    reference_rmse: f64,
    max_cpu_error: f32,
}

impl Measurement {
    pub fn check(&self, backend: NeuralBackend) -> Result<()> {
        ensure!(
            self.cpu_rmse < CPU_RMSE_LIMIT && f64::from(self.max_cpu_error) < MAX_CPU_ERROR_LIMIT,
            "{} differs from CPU reference (RMSE {}, maximum {})",
            backend.label(),
            self.cpu_rmse,
            self.max_cpu_error
        );
        ensure!(
            self.reference_rmse < REFERENCE_RMSE_LIMIT,
            "{} material reconstruction quality regressed (RMSE {})",
            backend.label(),
            self.reference_rmse
        );
        Ok(())
    }
}

pub struct Inference<'a> {
    gpu: &'a Arc<Gpu>,
    descriptors: Arc<Descriptors>,
    renderer: NeuralMaterialRenderer,
    cache: ResourceCache,
}

impl<'a> Inference<'a> {
    pub fn new(gpu: &'a Arc<Gpu>, candidate: Option<NeuralBackend>) -> Result<Self> {
        Ok(Self {
            gpu,
            descriptors: Descriptors::new(gpu, 256, 16)?,
            renderer: NeuralMaterialRenderer::with_candidate(gpu, candidate)?,
            cache: ResourceCache::default(),
        })
    }

    pub fn measure(
        &mut self,
        backend: NeuralBackend,
        width: u32,
        height: u32,
    ) -> Result<Measurement> {
        self.renderer.settings.backend = backend;
        let readback = self
            .gpu
            .allocate(width as u64 * height as u64 * 16, MemoryDomain::Readback)?;
        let mut graph = RenderGraphBuilder::new(self.gpu, &self.descriptors, &mut self.cache)?;
        let output = self.renderer.reconstruct(&mut graph, width, height)?;
        let destination = graph.import_buffer(readback.clone());
        graph.pass(
            "readback",
            vec![
                output.read(Access::COPY_READ),
                destination.write(Access::COPY_WRITE),
            ],
            move |ctx| {
                ctx.commands
                    .copy(&ctx.buffer(output)?, &ctx.buffer(destination)?)
            },
        )?;
        graph.pass(
            "host",
            vec![destination.read(Access::HOST_READ)],
            |_| Ok(()),
        )?;
        let (commands, timings) = graph.record_profiled(true)?;
        commands.submit()?.wait(10_000_000_000)?;
        let gpu_ms = timings
            .context("GPU timestamps were not recorded")?
            .read()?
            .into_iter()
            .find(|(name, _)| name.starts_with("neural_material_"))
            .context("missing neural material inference timing")?
            .1;
        let mut bytes = vec![0u8; (width * height * 16) as usize];
        readback.read(0, &mut bytes)?;
        analyze(&bytes, width, height, gpu_ms, |uv| {
            self.renderer.evaluate(uv)
        })
    }

    fn capture(&mut self, backend: NeuralBackend, directory: &Path) -> Result<()> {
        self.renderer.settings.backend = backend;
        let (width, height) = (1280, 720);
        let readback = self
            .gpu
            .allocate(width as u64 * height as u64 * 4, MemoryDomain::Readback)?;
        let mut graph = RenderGraphBuilder::new(self.gpu, &self.descriptors, &mut self.cache)?;
        let mut desc = TextureDesc::color(width, height, vk::Format::R8G8B8A8_UNORM);
        desc.usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
        let image = graph.create_image(desc)?;
        self.renderer.render(&mut graph, image)?;
        let destination = graph.import_buffer(readback.clone());
        graph.pass(
            "capture",
            vec![
                image.read(Access::COPY_READ),
                destination.write(Access::COPY_WRITE),
            ],
            move |ctx| {
                let texture = ctx.image(image)?;
                let buffer = ctx.buffer(destination)?;
                unsafe {
                    ctx.commands.read_image(
                        &texture,
                        &buffer,
                        &[vk::BufferImageCopy::default()
                            .image_subresource(
                                vk::ImageSubresourceLayers::default()
                                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                                    .layer_count(1),
                            )
                            .image_extent(vk::Extent3D {
                                width,
                                height,
                                depth: 1,
                            })],
                    )
                }
            },
        )?;
        graph.pass(
            "capture_host",
            vec![destination.read(Access::HOST_READ)],
            |_| Ok(()),
        )?;
        graph.record()?.submit()?.wait(10_000_000_000)?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        readback.read(0, &mut pixels)?;
        bmp::save_rgba8(
            &directory.join(format!("{backend:?}.bmp")),
            width,
            height,
            pixels,
        )?;
        Ok(())
    }
}

fn analyze(
    bytes: &[u8],
    width: u32,
    height: u32,
    gpu_ms: f64,
    evaluate: impl Fn([f32; 2]) -> [f32; 4],
) -> Result<Measurement> {
    ensure!(
        gpu_ms.is_finite() && gpu_ms >= 0.0,
        "invalid GPU pass duration"
    );
    let pixels = bytes.chunks_exact(16);
    ensure!(
        !bytes.is_empty()
            && pixels.remainder().is_empty()
            && u64::from(width) * u64::from(height) == pixels.len() as u64,
        "invalid neural material readback size"
    );
    let mut cpu_error = 0.0f64;
    let mut reference_error = 0.0f64;
    let mut maximum = 0.0f32;
    for (index, pixel) in pixels.enumerate() {
        let uv = [
            ((index as u32 % width) as f32 + 0.5) / width as f32,
            ((index as u32 / width) as f32 + 0.5) / height as f32,
        ];
        let expected = evaluate(uv);
        let reference = NeuralMaterialRenderer::reference(uv);
        for channel in 0..4 {
            let actual = f32::from_le_bytes(pixel[channel * 4..channel * 4 + 4].try_into()?);
            ensure!(
                actual.is_finite() && (0.0..=1.0).contains(&actual),
                "invalid output at {index}:{channel}"
            );
            let error = (actual - expected[channel]).abs();
            maximum = maximum.max(error);
            cpu_error += (error as f64).powi(2);
            reference_error += ((actual - reference[channel]) as f64).powi(2);
        }
    }
    let samples = (bytes.len() / 4) as f64;
    let cpu_rmse = (cpu_error / samples).sqrt();
    let reference_rmse = (reference_error / samples).sqrt();
    Ok(Measurement {
        gpu_ms,
        cpu_rmse,
        reference_rmse,
        max_cpu_error: maximum,
    })
}

pub fn run(gpu: &Arc<Gpu>) -> Result<PathBuf> {
    let mut inference = Inference::new(gpu, None)?;
    let backends: Vec<_> = inference.renderer.backends().collect();
    let directory = PathBuf::from("target/neural-material");
    std::fs::create_dir_all(&directory)?;
    let mut report = std::fs::File::create(directory.join("validation.csv"))?;
    writeln!(
        report,
        "backend,width,height,cpu_rmse,reference_rmse,max_cpu_error,gpu_ms"
    )?;
    for backend in backends {
        for (width, height) in SIZES {
            let measurement = inference.measure(backend, width, height)?;
            let Measurement {
                cpu_rmse,
                reference_rmse,
                max_cpu_error,
                gpu_ms,
            } = measurement;
            println!(
                "{} {width}x{height}: CPU RMSE {cpu_rmse:.6}, max {max_cpu_error:.6}, reference RMSE {reference_rmse:.6}, {gpu_ms:.4} ms",
                backend.label()
            );
            writeln!(
                report,
                "{backend:?},{width},{height},{cpu_rmse},{reference_rmse},{max_cpu_error},{gpu_ms}"
            )?;
            measurement.check(backend)?;
        }
        inference.capture(backend, &directory)?;
    }
    Ok(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_and_material_errors_use_the_same_texel_centers_and_all_four_channels() -> Result<()> {
        let samples = [[0.25, 0.5], [0.75, 0.5]];
        let bytes: Vec<_> = samples
            .into_iter()
            .flat_map(NeuralMaterialRenderer::reference)
            .flat_map(f32::to_le_bytes)
            .collect();
        let measurement = analyze(&bytes, 2, 1, 0.125, |uv| {
            let mut value = NeuralMaterialRenderer::reference(uv);
            value[3] += 0.125;
            value
        })?;
        assert_eq!(measurement.reference_rmse, 0.0);
        assert!((measurement.cpu_rmse - 0.0625).abs() < 1e-7);
        assert!((measurement.max_cpu_error - 0.125).abs() < 1e-7);
        assert_eq!(measurement.gpu_ms, 0.125);
        assert!(measurement.check(NeuralBackend::Scalar).is_err());
        Ok(())
    }

    #[test]
    fn malformed_readbacks_and_invalid_durations_cannot_be_reported() {
        let sample = |bytes: &[u8], ms| analyze(bytes, 1, 1, ms, |_| [0.0; 4]);
        for len in [0, 15, 17, 32] {
            assert!(sample(&vec![0; len], 1.0).is_err());
        }
        for value in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            let mut pixel = [0; 16];
            pixel[12..].copy_from_slice(&value.to_le_bytes());
            assert!(sample(&pixel, 1.0).is_err());
        }
        for duration in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(sample(&[0; 16], duration).is_err());
        }
    }

    #[test]
    fn quality_limits_are_exclusive() {
        let accepts = |cpu_rmse, max_cpu_error, reference_rmse| {
            Measurement {
                gpu_ms: 0.0,
                cpu_rmse,
                max_cpu_error,
                reference_rmse,
            }
            .check(NeuralBackend::Scalar)
            .is_ok()
        };
        assert!(accepts(0.0029, 0.024, 0.034));
        assert!(!accepts(0.003, 0.0, 0.0));
        assert!(!accepts(0.0, 0.025, 0.0));
        assert!(!accepts(0.0, 0.0, 0.035));
    }
}
