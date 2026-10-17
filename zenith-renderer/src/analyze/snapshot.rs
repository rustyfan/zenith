use anyhow::{ensure, Result};
use std::sync::Arc;
use zenith_core::camera::ViewData;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::{vk, Access, Texture};

use crate::RenderMode;

pub struct SnapshotMetadata {
    pub camera: ViewData,
    pub render_mode: RenderMode,
    pub samples_per_pixel: u32,
    pub exposure: f32,
}

pub struct Snapshot {
    pub id: u64,
    pub metadata: SnapshotMetadata,
    pub(crate) hdr: Arc<Texture>,
    pub(crate) display: Arc<Texture>,
}

impl Snapshot {
    pub fn hdr(&self) -> &Arc<Texture> {
        &self.hdr
    }

    pub fn display(&self) -> &Arc<Texture> {
        &self.display
    }

    pub fn extent(&self) -> vk::Extent2D {
        let extent = self.hdr.desc().extent;
        vk::Extent2D {
            width: extent.width,
            height: extent.height,
        }
    }
}

pub(super) fn copy_image(
    builder: &mut RenderGraphBuilder<'_>,
    source: ImageId,
) -> Result<Arc<Texture>> {
    let mut desc = builder.image_desc(source)?;
    ensure!(
        desc.kind == vk::ImageType::TYPE_2D
            && desc.layers == 1
            && desc.mip_levels == 1
            && desc.samples == vk::SampleCountFlags::TYPE_1
            && desc.usage.contains(vk::ImageUsageFlags::TRANSFER_SRC),
        "snapshots require a transferable single-sample 2D image"
    );
    desc.usage = vk::ImageUsageFlags::TRANSFER_DST
        | vk::ImageUsageFlags::TRANSFER_SRC
        | vk::ImageUsageFlags::SAMPLED;
    let target = builder.create_image(desc)?;
    builder.pass(
        "analyze_snapshot",
        vec![
            source.read(Access::COPY_READ),
            target.write(Access::COPY_WRITE),
        ],
        move |ctx| {
            ctx.commands
                .copy_texture(&ctx.image(source)?, &ctx.image(target)?)
        },
    )?;
    builder.export_image(target)
}
