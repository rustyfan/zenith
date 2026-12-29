use super::LinearImage;
use anyhow::{ensure, Context, Result};
use half::f16;
use std::sync::Arc;
use zenith_rendergraph::{ImageId, RenderGraphBuilder, ResourceCache};
use zenith_rhi::{vk, Access, Descriptors, Gpu, Memory, MemoryDomain, Submission, Texture};

type LinearRgb = Vec<[f32; 3]>;

/// Read the pixels only after the graph submission has completed.
pub struct ImageReadback {
    buffer: Arc<Memory>,
    extent: vk::Extent3D,
    format: vk::Format,
}

impl ImageReadback {
    pub fn record(graph: &mut RenderGraphBuilder<'_>, source: ImageId) -> Result<Self> {
        let desc = graph.image_desc(source)?;
        ensure!(
            desc.kind == vk::ImageType::TYPE_2D
                && desc.layers == 1
                && desc.mip_levels == 1
                && desc.samples == vk::SampleCountFlags::TYPE_1
                && desc.usage.contains(vk::ImageUsageFlags::TRANSFER_SRC),
            "readback requires a transferable single-sample 2D image"
        );
        let format = desc.format;
        let stride = if format == vk::Format::R8G8B8A8_UNORM {
            4
        } else {
            hdr_pixel_size(format)?
        };
        let extent = desc.extent;
        let size = (u64::from(extent.width) * u64::from(extent.height))
            .checked_mul(stride as u64)
            .context("readback image too large")?;
        let buffer = graph.gpu().allocate(size, MemoryDomain::Readback)?;
        let destination = graph.import_buffer(buffer.clone());
        graph.pass(
            "analyze_readback",
            vec![
                source.read(Access::COPY_READ),
                destination.write(Access::COPY_WRITE),
            ],
            move |ctx| {
                let region = vk::BufferImageCopy::default()
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    )
                    .image_extent(extent);
                unsafe {
                    ctx.commands.read_image(
                        &ctx.image(source)?,
                        &ctx.buffer(destination)?,
                        &[region],
                    )
                }
            },
        )?;
        graph.pass(
            "analyze_host_read",
            vec![destination.read(Access::HOST_READ)],
            |_| Ok(()),
        )?;
        Ok(Self {
            buffer,
            extent,
            format,
        })
    }

    pub fn bytes(&self) -> Result<Vec<u8>> {
        let mut bytes =
            vec![0; usize::try_from(self.buffer.size()).context("readback image too large")?];
        self.buffer.read(0, &mut bytes)?;
        Ok(bytes)
    }

    pub fn linear_rgb(&self) -> Result<LinearImage> {
        LinearImage::new(
            self.extent.width,
            self.extent.height,
            decode(&self.bytes()?, self.format)?,
        )
    }

    pub fn radiance(&self) -> Result<LinearImage> {
        let image = self.linear_rgb()?;
        ensure!(
            image.pixels().iter().flatten().all(|&v| v >= 0.0),
            "negative radiance"
        );
        Ok(image)
    }
}

pub(super) struct Readback {
    submission: Submission,
    images: [ImageReadback; 2],
}

impl Readback {
    pub fn new(
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        images: [&Arc<Texture>; 2],
    ) -> Result<Self> {
        ensure!(
            images[0].desc().extent == images[1].desc().extent,
            "RMSE requires matching image dimensions"
        );
        let mut cache = ResourceCache::default();
        let mut graph = RenderGraphBuilder::new(gpu, descriptors, &mut cache)?;
        let mut copy = |texture: &Arc<Texture>| {
            hdr_pixel_size(texture.desc().format)?;
            let source = graph.import_image(texture.clone())?;
            ImageReadback::record(&mut graph, source)
        };
        let images = [copy(images[0])?, copy(images[1])?];
        Ok(Self {
            submission: graph.record()?.submit()?,
            images,
        })
    }

    pub fn ready(&mut self) -> Result<bool> {
        self.submission.poll()
    }

    pub fn read(&self) -> Result<[LinearImage; 2]> {
        Ok([self.images[0].linear_rgb()?, self.images[1].linear_rgb()?])
    }
}

pub(super) fn hdr_pixel_size(format: vk::Format) -> Result<usize> {
    match format {
        vk::Format::R16G16B16A16_SFLOAT => Ok(8),
        vk::Format::R32G32B32A32_SFLOAT => Ok(16),
        _ => anyhow::bail!("HDR readback requires linear RGBA16F or RGBA32F images"),
    }
}

fn decode(bytes: &[u8], format: vk::Format) -> Result<LinearRgb> {
    let stride = hdr_pixel_size(format)?;
    let pixels = bytes.chunks_exact(stride);
    ensure!(pixels.remainder().is_empty(), "invalid HDR readback size");
    Ok(pixels
        .map(|pixel| {
            std::array::from_fn(|channel| {
                if stride == 8 {
                    let start = channel * 2;
                    f16::from_le_bytes(pixel[start..start + 2].try_into().unwrap()).to_f32()
                } else {
                    let start = channel * 4;
                    f32::from_le_bytes(pixel[start..start + 4].try_into().unwrap())
                }
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readback_rejects_partial_pixels_and_display_formats() {
        assert!(decode(&[0; 9], vk::Format::R16G16B16A16_SFLOAT).is_err());
        assert!(decode(&[0; 15], vk::Format::R32G32B32A32_SFLOAT).is_err());
        assert!(decode(&[0; 4], vk::Format::R8G8B8A8_SRGB).is_err());
    }

    #[test]
    fn hdr_formats_decode_rgb_and_ignore_alpha() -> Result<()> {
        let half: Vec<_> = [1.0, -2.0, 4.0, f32::NAN]
            .into_iter()
            .flat_map(|value| f16::from_f32(value).to_le_bytes())
            .collect();
        let full: Vec<_> = [1.0f32, -2.0, 4.0, f32::NAN]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        assert_eq!(
            decode(&half, vk::Format::R16G16B16A16_SFLOAT)?,
            vec![[1.0, -2.0, 4.0]]
        );
        assert_eq!(
            decode(&full, vk::Format::R32G32B32A32_SFLOAT)?,
            vec![[1.0, -2.0, 4.0]]
        );
        Ok(())
    }
}
