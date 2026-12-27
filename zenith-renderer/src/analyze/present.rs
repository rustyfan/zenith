use super::{Analyzer, ImageSource};
use crate::helpers::{raster, viewport, COLOR_WRITE, FRAGMENT_READ};
use anyhow::{ensure, Context, Result};
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Root {
    left: u32,
    right: u32,
    sampler: u32,
    decode_srgb: u32,
    output_size: [f32; 2],
    image_size: [f32; 2],
    split: f32,
    comparison: u32,
}

#[derive(Default)]
pub(super) struct Display {
    live: Option<Arc<Texture>>,
    presenter: Option<Presenter>,
}

impl Analyzer {
    pub fn image(&self, source: ImageSource) -> Option<&Arc<Texture>> {
        match source {
            ImageSource::Live => self.display.live.as_ref(),
            ImageSource::Snapshot(slot) => Some(self.snapshot(slot)?.display()),
        }
    }

    pub fn live_target(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        width: u32,
        height: u32,
    ) -> Result<ImageId> {
        let desc = TextureDesc::color(width, height, vk::Format::R8G8B8A8_UNORM);
        if let Some(live) = &self.display.live {
            if live.desc() == desc {
                return builder.import_image(live.clone());
            }
        }
        let target = builder.create_image(desc)?;
        let texture = builder.export_image(target)?;
        texture.set_debug_name("Analyze/Live")?;
        self.display.live = Some(texture);
        Ok(target)
    }

    pub fn comparison_available(&self, left: ImageSource, right: ImageSource) -> bool {
        match (self.image(left), self.image(right)) {
            (Some(left), Some(right)) => left.desc().extent == right.desc().extent,
            _ => false,
        }
    }

    pub fn present(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        output: ImageId,
        left: ImageSource,
        right: Option<ImageSource>,
        split: f32,
    ) -> Result<()> {
        ensure!(split.is_finite(), "comparison divider must be finite");
        if let Some(right) = right {
            ensure!(
                self.comparison_available(left, right),
                "comparison requires matching image dimensions"
            );
        }
        let a = self
            .image(left)
            .context("analysis image is unavailable")?
            .clone();
        let b = self
            .image(right.unwrap_or(left))
            .context("analysis image is unavailable")?
            .clone();
        if self.display.presenter.is_none() {
            self.display.presenter = Some(Presenter::new(builder.gpu())?);
        }
        self.display.presenter.as_mut().unwrap().render(
            builder,
            output,
            a,
            b,
            right.is_some(),
            split.clamp(0.0, 1.0),
        )
    }
}

struct Presenter {
    shaders: [Shader; 2],
    pipeline: Option<(vk::Format, Arc<RasterPipeline>)>,
}

impl Presenter {
    fn new(gpu: &Arc<Gpu>) -> Result<Self> {
        Ok(Self {
            shaders: gpu.compile_shaders([
                (
                    "content/shaders/screen_quad.slang",
                    "vsmain",
                    ShaderStage::Vertex,
                ),
                (
                    "content/shaders/analyze.slang",
                    "main",
                    ShaderStage::Fragment,
                ),
            ])?,
            pipeline: None,
        })
    }

    fn render(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        output: ImageId,
        left: Arc<Texture>,
        right: Arc<Texture>,
        comparison: bool,
        split: f32,
    ) -> Result<()> {
        let desc = builder.image_desc(output)?;
        if self
            .pipeline
            .as_ref()
            .is_none_or(|(format, _)| *format != desc.format)
        {
            self.pipeline = Some((
                desc.format,
                raster(
                    builder.gpu(),
                    &self.shaders[0],
                    &self.shaders[1],
                    &[desc.format],
                    vk::Format::UNDEFINED,
                )?,
            ));
        }
        let pipeline = self.pipeline.as_ref().unwrap().1.clone();
        let size = left.desc().extent;
        let left = builder.import_image(left)?;
        let right = builder.import_image(right)?;
        let sampler = builder
            .descriptors()
            .sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::CLAMP_TO_EDGE)?;
        let extent = vk::Extent2D {
            width: desc.extent.width,
            height: desc.extent.height,
        };
        builder.pass(
            "analyze_present",
            vec![
                left.read(FRAGMENT_READ),
                right.read(FRAGMENT_READ),
                output.write(COLOR_WRITE),
            ],
            move |ctx| {
                let data = Root {
                    left: ctx.sampled(left)?,
                    right: ctx.sampled(right)?,
                    sampler: ctx.sampler(&sampler)?,
                    decode_srgb: u32::from(matches!(
                        desc.format,
                        vk::Format::R8G8B8A8_SRGB
                            | vk::Format::B8G8R8A8_SRGB
                            | vk::Format::A8B8G8R8_SRGB_PACK32
                    )),
                    output_size: [extent.width as f32, extent.height as f32],
                    image_size: [size.width as f32, size.height as f32],
                    split,
                    comparison: u32::from(comparison),
                };
                let root = ctx.arguments(&data)?;
                let target = ctx.view(output)?;
                ctx.commands.begin_rendering(
                    &[Attachment {
                        view: &target,
                        clear: None,
                        store: true,
                        resolve: None,
                    }],
                    None,
                    extent,
                )?;
                viewport(ctx.commands, extent)?;
                unsafe {
                    ctx.commands
                        .draw(&pipeline, &root, &root, 0..3, 0..1, &[])?;
                }
                ctx.commands.end_rendering()
            },
        )
    }
}
