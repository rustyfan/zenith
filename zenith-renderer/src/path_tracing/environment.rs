use anyhow::{ensure, Result};
use bytemuck::{Pod, Zeroable};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Weak,
};
use zenith_rendergraph::{BufferId, ImageId, RenderGraphBuilder};
use zenith_rhi::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DistributionRoot {
    cdf: GpuAddress,
    skybox: u32,
    sampler: u32,
    size: u32,
    padding: u32,
}

struct Distribution {
    skybox: Weak<Texture>,
    generations: [u64; 2],
    buffer: Arc<Memory>,
    submitted: Arc<AtomicBool>,
}

pub(super) struct EnvironmentSampler {
    columns: Arc<ComputePipeline>,
    rows: Arc<ComputePipeline>,
    distribution: Option<Distribution>,
}

impl EnvironmentSampler {
    pub(super) fn new(gpu: &Arc<Gpu>) -> Result<Self> {
        let path = "content/shaders/environment_cdf.slang";
        let [columns, rows] = gpu.compile_shaders([
            (path, "columns", ShaderStage::Compute),
            (path, "rows", ShaderStage::Compute),
        ])?;
        Ok(Self {
            columns: gpu.compute(&columns)?,
            rows: gpu.compute(&rows)?,
            distribution: None,
        })
    }

    pub(super) fn prepare(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        skybox: ImageId,
        sampler: &Arc<Sampler>,
    ) -> Result<BufferId> {
        let texture = builder.export_image(skybox)?;
        let generations = [self.columns.generation(), self.rows.generation()];
        let source = Arc::downgrade(&texture);
        if let Some(cached) = &self.distribution {
            if cached.skybox.ptr_eq(&source)
                && cached.generations == generations
                && cached.submitted.load(Ordering::Acquire)
            {
                return Ok(builder.import_buffer(cached.buffer.clone()));
            }
        }
        let size = texture.desc().extent.width;
        // One marginal CDF over all face rows, then a conditional CDF per row.
        let entries = 1 + 6 * u64::from(size) * (u64::from(size) + 2);
        ensure!(
            entries <= u64::from(u32::MAX),
            "skybox CDF exceeds 32-bit indexing"
        );
        let cdf = builder.create_buffer(entries * 4, MemoryDomain::Device)?;
        let columns = self.columns.clone();
        let sampler = sampler.clone();
        builder.pass(
            "environment_columns",
            vec![
                skybox.read(Access::COMPUTE_READ),
                cdf.write(Access::COMPUTE_WRITE),
            ],
            move |ctx| {
                let buffer = ctx.buffer(cdf)?;
                let data = DistributionRoot {
                    cdf: buffer.address(),
                    skybox: ctx.sampled(skybox)?,
                    sampler: ctx.sampler(&sampler)?,
                    size,
                    padding: 0,
                };
                let args = ctx.arguments(&data)?;
                unsafe {
                    ctx.commands
                        .dispatch(&columns, &args, [size.div_ceil(32), 6, 1], &[buffer])
                }
            },
        )?;
        let rows = self.rows.clone();
        let submitted = Arc::new(AtomicBool::new(false));
        let ready = submitted.clone();
        builder.pass(
            "environment_rows",
            vec![cdf.read_write(Access {
                stages: Access::COMPUTE_WRITE.stages,
                access: Access::COMPUTE_READ.access | Access::COMPUTE_WRITE.access,
            })],
            move |ctx| {
                let buffer = ctx.buffer(cdf)?;
                let args = ctx.arguments(&DistributionRoot {
                    cdf: buffer.address(),
                    size,
                    ..DistributionRoot::zeroed()
                })?;
                unsafe { ctx.commands.dispatch(&rows, &args, [1, 1, 1], &[buffer])? };
                // Discarded graphs must never publish an uninitialized CDF.
                ctx.commands
                    .on_submit(move || ready.store(true, Ordering::Release));
                Ok(())
            },
        )?;
        self.distribution = Some(Distribution {
            skybox: source,
            generations,
            buffer: builder.export_buffer(cdf)?,
            submitted,
        });
        Ok(cdf)
    }
}
