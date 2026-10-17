use anyhow::{ensure, Context, Result};
use half::f16;
use std::sync::Arc;
use zenith_rendergraph::{RenderGraphBuilder, ResourceCache};
use zenith_rhi::{vk, Access, Descriptors, Gpu, Memory, MemoryDomain, Submission, Texture};

pub fn rmse(baseline: &[[f32; 3]], candidate: &[[f32; 3]]) -> Result<f64> {
    ensure!(
        !baseline.is_empty() && baseline.len() == candidate.len(),
        "RMSE requires nonempty images with matching pixel counts"
    );
    let mut error = 0.0;
    for (a, b) in baseline.iter().flatten().zip(candidate.iter().flatten()) {
        ensure!(
            a.is_finite() && b.is_finite(),
            "RMSE requires finite RGB values"
        );
        error += (f64::from(*a) - f64::from(*b)).powi(2);
    }
    Ok((error / (baseline.len() as f64 * 3.0)).sqrt())
}

pub(super) struct Readback {
    submission: Submission,
    buffers: [Arc<Memory>; 2],
    formats: [vk::Format; 2],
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
        let formats = images.map(|image| image.desc().format);
        let sizes = [pixel_size(formats[0])?, pixel_size(formats[1])?];
        let extent = images[0].desc().extent;
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        let buffers = [
            gpu.allocate(pixels * sizes[0] as u64, MemoryDomain::Readback)?,
            gpu.allocate(pixels * sizes[1] as u64, MemoryDomain::Readback)?,
        ];
        let mut cache = ResourceCache::default();
        let mut graph = RenderGraphBuilder::new(gpu, descriptors, &mut cache)?;
        for (image, buffer) in images.into_iter().zip(&buffers) {
            let source = graph.import_image(image.clone())?;
            let destination = graph.import_buffer(buffer.clone());
            graph.pass(
                "analyze_rmse_readback",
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
        }
        Ok(Self {
            submission: graph.record()?.submit()?,
            buffers,
            formats,
        })
    }

    pub fn poll(&mut self) -> Result<Option<f64>> {
        if !self.submission.poll()? {
            return Ok(None);
        }
        let mut images = Vec::with_capacity(2);
        for (buffer, format) in self.buffers.iter().zip(self.formats) {
            let mut bytes =
                vec![0; usize::try_from(buffer.size()).context("RMSE image too large")?];
            buffer.read(0, &mut bytes)?;
            images.push(decode(&bytes, format)?);
        }
        Ok(Some(rmse(&images[0], &images[1])?))
    }
}

fn pixel_size(format: vk::Format) -> Result<usize> {
    match format {
        vk::Format::R16G16B16A16_SFLOAT => Ok(8),
        vk::Format::R32G32B32A32_SFLOAT => Ok(16),
        _ => anyhow::bail!("RMSE requires linear RGBA16F or RGBA32F images"),
    }
}

fn decode(bytes: &[u8], format: vk::Format) -> Result<Vec<[f32; 3]>> {
    let stride = pixel_size(format)?;
    ensure!(bytes.len() % stride == 0, "invalid HDR readback size");
    Ok(bytes
        .chunks_exact(stride)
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
    fn linear_rgb_error_uses_all_channels_and_f64_accumulation() -> Result<()> {
        assert_eq!(rmse(&[[1.0, 2.0, 3.0]], &[[1.0, 2.0, 3.0]])?, 0.0);
        assert_eq!(rmse(&[[0.0; 3]; 2], &[[2.0; 3]; 2])?, 2.0);
        let error = rmse(&[[0.0; 3]], &[[3.0, 0.0, 0.0]])?;
        assert!((error - 3.0f64.sqrt()).abs() < 1e-12);
        assert!(rmse(&[[f32::MAX; 3]], &[[-f32::MAX; 3]])?.is_finite());
        Ok(())
    }

    #[test]
    fn invalid_images_are_rejected() {
        assert!(rmse(&[], &[]).is_err());
        assert!(rmse(&[[0.0; 3]], &[[0.0; 3]; 2]).is_err());
        assert!(rmse(&[[f32::NAN; 3]], &[[0.0; 3]]).is_err());
        assert!(rmse(&[[0.0; 3]], &[[f32::INFINITY; 3]]).is_err());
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
