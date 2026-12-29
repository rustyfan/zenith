use super::{readback::ImageReadback, LinearImage};
use crate::WorldRenderer;
use anyhow::{ensure, Context, Result};
use std::io::{self, Write};
use std::path::Path;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::{vk, Access, MemoryDomain, TextureDesc};

pub struct FrameCapture {
    hdr: ImageReadback,
    display: ImageReadback,
}

impl FrameCapture {
    pub fn record(
        graph: &mut RenderGraphBuilder<'_>,
        renderer: &mut WorldRenderer,
        hdr: ImageId,
    ) -> Result<Self> {
        let desc = graph.image_desc(hdr)?;
        super::readback::hdr_pixel_size(desc.format)?;
        let output = graph.create_image(TextureDesc::color(
            desc.extent.width,
            desc.extent.height,
            vk::Format::R8G8B8A8_UNORM,
        ))?;
        renderer.post_process(graph, hdr, output)?;
        Ok(Self {
            hdr: ImageReadback::record(graph, hdr)?,
            display: ImageReadback::record(graph, output)?,
        })
    }

    /// Call after the graph completes. Both files come from the same HDR image.
    pub fn save(self, stem: &Path) -> Result<LinearImage> {
        let image = self.hdr.radiance()?;
        let (width, height) = image.dimensions();
        let pixels = self.display.bytes()?;
        image.save_pfm(&stem.with_extension("pfm"))?;
        let path = stem.with_extension("bmp");
        save_rgba8(&path, width, height, pixels)
            .with_context(|| format!("saving {}", path.display()))?;
        Ok(image)
    }
}

impl LinearImage {
    pub(super) fn upload(&self, graph: &mut RenderGraphBuilder<'_>) -> Result<ImageId> {
        let (width, height) = self.dimensions();
        let desc = TextureDesc::color(width, height, vk::Format::R32G32B32A32_SFLOAT);
        let image = graph.create_image(desc)?;
        let rgba: Vec<_> = self
            .pixels()
            .iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect();
        let bytes = bytemuck::cast_slice(&rgba);
        let staging = graph
            .gpu()
            .allocate(bytes.len() as u64, MemoryDomain::Upload)?;
        staging.write(0, bytes)?;
        let source = graph.import_buffer(staging);
        graph.pass(
            "upload_hdr_mean",
            vec![
                source.read(Access::COPY_READ),
                image.write(Access::COPY_WRITE),
            ],
            move |ctx| {
                let region = vk::BufferImageCopy::default()
                    .image_extent(desc.extent)
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    );
                unsafe {
                    ctx.commands
                        .upload_image(&ctx.buffer(source)?, &ctx.image(image)?, &[region])
                }
            },
        )?;
        Ok(image)
    }

    /// Read the little-endian, unit-scale RGB format emitted by save_pfm.
    pub fn load_pfm(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Self::decode_pfm(&bytes).with_context(|| format!("decoding {}", path.display()))
    }

    fn decode_pfm(bytes: &[u8]) -> Result<Self> {
        let mut parts = bytes.splitn(4, |&b| b == b'\n');
        ensure!(parts.next() == Some(b"PF"), "expected RGB PFM");
        let dimensions = std::str::from_utf8(parts.next().context("missing PFM dimensions")?)?;
        let (w, h) = dimensions
            .split_once(' ')
            .context("invalid PFM dimensions")?;
        let (width, height) = (w.parse::<u32>()?, h.parse::<u32>()?);
        ensure!(
            parts.next() == Some(b"-1.0"),
            "expected Zenith PFM scale -1.0"
        );
        let data = parts.next().context("missing PFM pixels")?;
        let count = u64::from(width) * u64::from(height);
        ensure!(
            count > 0 && count.checked_mul(12) == Some(data.len() as u64),
            "invalid PFM pixel count"
        );
        let mut pixels = Vec::with_capacity(count as usize);
        for row in data.chunks_exact(width as usize * 12).rev() {
            for rgb in row.chunks_exact(12) {
                pixels.push(std::array::from_fn(|i| {
                    f32::from_le_bytes(rgb[i * 4..][..4].try_into().unwrap())
                }));
            }
        }
        Self::new(width, height, pixels)
    }

    pub fn save_pfm(&self, path: &Path) -> Result<()> {
        let mut writer = io::BufWriter::new(
            std::fs::File::create(path).with_context(|| format!("creating {}", path.display()))?,
        );
        self.write_pfm(&mut writer)
            .with_context(|| format!("writing {}", path.display()))
    }

    fn write_pfm(&self, out: &mut impl Write) -> io::Result<()> {
        let (width, height) = self.dimensions();
        write!(out, "PF\n{width} {height}\n-1.0\n")?;
        // PFM rows start at the bottom. Negative scale indicates little-endian samples.
        for row in self.pixels().chunks_exact(width as usize).rev() {
            for value in row.iter().flatten() {
                out.write_all(&value.to_le_bytes())?;
            }
        }
        out.flush()
    }
}

pub fn save_rgba8(path: &Path, width: u32, height: u32, mut pixels: Vec<u8>) -> io::Result<()> {
    let size = u64::from(width) * u64::from(height);
    if size == 0 || size > (u64::from(u32::MAX) - 54) / 4 || size * 4 != pixels.len() as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid BMP dimensions or pixel count",
        ));
    }
    let mut header = [0u8; 54];
    header[..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&width.to_le_bytes());
    // A negative BMP height keeps the readback rows in top-to-bottom order.
    header[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes());
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&32u16.to_le_bytes());
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(&header)?;
    file.write_all(&pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfm_encodes_bottom_up_linear_rgb() -> Result<()> {
        let image = LinearImage::new(1, 2, vec![[4., 5., 6.], [1., 2., 3.]])?;
        let mut buffer = vec![];
        image.write_pfm(&mut buffer)?;
        let decoded = LinearImage::decode_pfm(&buffer)?;
        assert_eq!(decoded.dimensions(), image.dimensions());
        assert_eq!(decoded.pixels(), image.pixels());
        assert!(LinearImage::decode_pfm(&buffer[..buffer.len() - 1]).is_err());
        assert!(LinearImage::decode_pfm(b"PF\n4294967295 4294967295\n-1.0\n").is_err());
        assert!(LinearImage::decode_pfm(b"Pf\n1 1\n-1.0\n").is_err());
        let header = b"PF\n1 2\n-1.0\n";
        assert!(buffer.starts_with(header));
        assert_eq!(
            &buffer[header.len()..],
            [1f32, 2., 3., 4., 5., 6.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>()
        );
        Ok(())
    }
}
