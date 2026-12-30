use super::{readback::ImageReadback, FrameCapture, ImageMetrics, ImageStatistics, LinearImage};
use crate::{PathSampler, PathSampling, PathTracingBatch, RenderMode, WorldRenderer};
use anyhow::{ensure, Context, Result};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    sync::Arc,
};
use zenith_core::camera::Camera;
use zenith_rendergraph::{RenderGraphBuilder, ResourceCache};
use zenith_rhi::{Descriptors, Gpu};

#[derive(Debug)]
pub struct MeasurementPlan {
    pub spp: Vec<u32>,
    pub trials: u32,
    pub first_sample: u32,
    pub reference_spp: u32,
    pub max_bounces: u32,
    pub sampling: PathSampling,
    pub profile_gpu: bool,
}

impl MeasurementPlan {
    fn batch(&self, first_sample: u32, sample_count: u32) -> PathTracingBatch {
        let mut sampling = self.sampling;
        // Disjoint blocks of one Sobol sequence are still correlated. Give each
        // trial and the reference their own scramble, stable across dispatches.
        if sampling.sampler == PathSampler::OwenSobol {
            sampling.seed = sampling.seed.wrapping_add(first_sample - self.first_sample);
        }
        PathTracingBatch {
            first_sample,
            sample_count,
            max_bounces: self.max_bounces,
            sampling,
        }
    }

    pub fn reference_batch(&self) -> Result<PathTracingBatch> {
        ensure!(
            self.trials >= 2,
            "sample variance requires at least two trials"
        );
        ensure!(!self.spp.is_empty(), "at least one SPP level is required");
        let mut first = self.first_sample;
        for (i, &spp) in self.spp.iter().enumerate() {
            ensure!(
                spp > 0 && !self.spp[..i].contains(&spp),
                "SPP levels must be positive and unique"
            );
            first = spp
                .checked_mul(self.trials)
                .and_then(|n| first.checked_add(n))
                .context("path tracing trial sample range overflow")?;
        }
        let reference = self.batch(first, self.reference_spp);
        reference.validate().context("invalid reference batch")?;
        Ok(reference)
    }
}

pub struct PathTracingAnalysis<'a> {
    gpu: &'a Arc<Gpu>,
    descriptors: &'a Arc<Descriptors>,
    renderer: &'a mut WorldRenderer,
    camera: &'a Camera,
    width: u32,
    height: u32,
    cache: ResourceCache,
}

impl<'a> PathTracingAnalysis<'a> {
    pub fn new(
        gpu: &'a Arc<Gpu>,
        descriptors: &'a Arc<Descriptors>,
        renderer: &'a mut WorldRenderer,
        camera: &'a Camera,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        ensure!(
            renderer.render_mode() == RenderMode::PathTracing,
            "path tracing mode required"
        );
        ensure!(width > 0 && height > 0, "empty capture dimensions");
        Ok(Self {
            gpu,
            descriptors,
            renderer,
            camera,
            width,
            height,
            cache: ResourceCache::default(),
        })
    }

    // Bound the work per GPU dispatch, including for high-SPP reference images.
    fn batch_size(&self) -> u32 {
        const MAX_PATHS: u64 = 8 * 1024 * 1024;
        const MAX_SPP: u64 = 128;
        let pixels = u64::from(self.width) * u64::from(self.height);
        (MAX_PATHS / pixels).clamp(1, MAX_SPP) as u32
    }

    pub fn render(&mut self, batch: PathTracingBatch) -> Result<LinearImage> {
        Ok(self.render_batch(batch, false)?.0)
    }

    fn render_batch(
        &mut self,
        batch: PathTracingBatch,
        profile: bool,
    ) -> Result<(LinearImage, f64)> {
        batch.validate()?;
        let mut gpu_ms = 0.0;
        let mut sum = Vec::<[f64; 3]>::new();
        let mut done = 0;
        while done < batch.sample_count {
            let count = self.batch_size().min(batch.sample_count - done);
            let mut graph = RenderGraphBuilder::new(self.gpu, self.descriptors, &mut self.cache)?;
            let hdr = self.renderer.render_path_tracing_hdr(
                &mut graph,
                self.camera,
                self.width,
                self.height,
                PathTracingBatch {
                    first_sample: batch.first_sample + done,
                    sample_count: count,
                    ..batch
                },
            )?;
            let readback = ImageReadback::record(&mut graph, hdr)?;
            let (commands, timings) = graph.record_profiled(profile)?;
            commands.submit()?.wait(60_000_000_000)?;
            if let Some(timings) = timings {
                let (_, ms) = timings
                    .read()?
                    .into_iter()
                    .find(|(name, _)| name == "path_tracing")
                    .context("missing path tracing GPU timing")?;
                gpu_ms += ms;
            }
            let image = readback.radiance()?;
            if count == batch.sample_count {
                return Ok((image, gpu_ms));
            }
            if done == 0 {
                sum.resize(image.pixels().len(), [0.0; 3]);
            }
            for (total, &x) in sum
                .iter_mut()
                .flatten()
                .zip(image.pixels().iter().flatten())
            {
                *total += f64::from(x) * f64::from(count);
            }
            done += count;
        }
        let pixels = sum
            .into_iter()
            .map(|rgb| rgb.map(|total| (total / f64::from(batch.sample_count)) as f32))
            .collect();
        Ok((LinearImage::new(self.width, self.height, pixels)?, gpu_ms))
    }

    pub fn capture(&mut self, batch: PathTracingBatch, stem: &Path) -> Result<LinearImage> {
        // Only multi-dispatch captures need to send the weighted HDR mean back to post processing.
        let mean = (batch.sample_count > self.batch_size())
            .then(|| self.render(batch))
            .transpose()?;
        let mut graph = RenderGraphBuilder::new(self.gpu, self.descriptors, &mut self.cache)?;
        let hdr = if let Some(image) = mean {
            image.upload(&mut graph)?
        } else {
            self.renderer.render_path_tracing_hdr(
                &mut graph,
                self.camera,
                self.width,
                self.height,
                batch,
            )?
        };
        let capture = FrameCapture::record(&mut graph, self.renderer, hdr)?;
        graph.record()?.submit()?.wait(60_000_000_000)?;
        capture.save(stem)
    }

    pub fn measure(
        &mut self,
        plan: &MeasurementPlan,
        directory: &Path,
    ) -> Result<Vec<ImageMetrics>> {
        let reference_batch = plan.reference_batch()?;
        let mut trials = BufWriter::new(
            File::create(directory.join("trials.csv")).context("creating trials.csv")?,
        );
        let reference = self
            .render(reference_batch)
            .context("rendering reference image")?;
        reference.save_pfm(&directory.join("reference.pfm"))?;
        writeln!(
            trials,
            "spp,trial,first_sample,rmse,image,seed,mean_luminance,gpu_ms"
        )?;
        let mut first_sample = plan.first_sample;
        let mut results = Vec::with_capacity(plan.spp.len());
        for &spp in &plan.spp {
            let mut stats = ImageStatistics::new(&reference);
            for trial in 0..plan.trials {
                let batch = plan.batch(first_sample, spp);
                let (image, gpu_ms) = self
                    .render_batch(batch, plan.profile_gpu)
                    .with_context(|| format!("{spp} SPP trial {trial}"))?;
                let error = stats.add(&image)?;
                let name = format!("spp-{spp}-trial-{trial}.pfm");
                image.save_pfm(&directory.join(&name))?;
                let time = if plan.profile_gpu {
                    gpu_ms.to_string()
                } else {
                    String::new()
                };
                writeln!(
                    trials,
                    "{spp},{trial},{first_sample},{error},{name},{},{},{time}",
                    batch.sampling.seed,
                    image.mean_luminance()
                )?;
                first_sample += spp;
            }
            results.push(stats.metrics()?);
        }
        trials.flush()?;
        debug_assert_eq!(first_sample, reference_batch.first_sample);
        let mut csv = BufWriter::new(
            File::create(directory.join("metrics.csv")).context("creating metrics.csv")?,
        );
        writeln!(csv, "width,height,max_bounces,spp,trials,reference_first_sample,reference_spp,rmse,variance")?;
        for (&spp, row) in plan.spp.iter().zip(&results) {
            writeln!(
                csv,
                "{},{},{},{spp},{},{},{},{},{}",
                self.width,
                self.height,
                plan.max_bounces,
                row.trials,
                reference_batch.first_sample,
                reference_batch.sample_count,
                row.rmse,
                row.variance
            )?;
        }
        csv.flush()?;
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_starts_after_all_trials_and_fits_the_sample_domain() -> Result<()> {
        let mut plan = MeasurementPlan {
            spp: vec![1, 4],
            trials: 3,
            first_sample: u32::MAX - 16,
            reference_spp: 2,
            max_bounces: 8,
            sampling: PathSampling::default(),
            profile_gpu: false,
        };
        assert_eq!(plan.reference_batch()?.first_sample, u32::MAX - 1);
        plan.sampling.seed = u32::MAX;
        assert_eq!(plan.batch(plan.first_sample, 1).sampling.seed, u32::MAX);
        assert_eq!(plan.batch(plan.first_sample + 1, 1).sampling.seed, 0);
        assert_eq!(plan.reference_batch()?.sampling.seed, 14);
        plan.sampling.sampler = PathSampler::Pcg;
        assert_eq!(plan.reference_batch()?.sampling.seed, u32::MAX);
        plan.reference_spp = 3;
        assert!(plan.reference_batch().is_err());
        plan.reference_spp = 0;
        assert!(plan.reference_batch().is_err());
        plan.reference_spp = 1;
        plan.first_sample = 0;
        for levels in [vec![], vec![0], vec![2, 2], vec![u32::MAX]] {
            plan.spp = levels;
            assert!(plan.reference_batch().is_err());
        }
        plan.spp = vec![16];
        plan.trials = 1;
        assert!(plan.reference_batch().is_err());
        Ok(())
    }
}
