use anyhow::{ensure, Result};
use std::sync::Arc;
use zenith_core::camera::ViewData;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::{vk, Access, Texture};

use super::SNAPSHOT_CAPACITY;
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
    hdr: Arc<Texture>,
    display: Arc<Texture>,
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

#[derive(Default)]
pub(super) struct Snapshots {
    slots: [Option<Snapshot>; SNAPSHOT_CAPACITY],
    captured: u64,
}

impl Snapshots {
    pub fn get(&self, slot: usize) -> Option<&Snapshot> {
        self.slots.get(slot)?.as_ref()
    }

    pub fn matches(&self, slots: [usize; 2], ids: [u64; 2]) -> bool {
        slots
            .into_iter()
            .zip(ids)
            .all(|(slot, id)| self.get(slot).is_some_and(|snapshot| snapshot.id == id))
    }

    pub fn capture(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        hdr: ImageId,
        display: ImageId,
        metadata: SnapshotMetadata,
    ) -> Result<usize> {
        ensure!(
            builder.image_desc(hdr)?.extent == builder.image_desc(display)?.extent,
            "snapshot HDR and display images must have matching dimensions"
        );
        ensure!(
            builder.image_desc(display)?.format == vk::Format::R8G8B8A8_UNORM,
            "snapshot display images must contain sRGB-encoded RGBA8 UNORM pixels"
        );
        let hdr = copy_image(builder, hdr)?;
        let display = copy_image(builder, display)?;
        let slot = (self.captured % SNAPSHOT_CAPACITY as u64) as usize;
        hdr.set_debug_name(&format!("Analyze/Snapshot{slot}/HDR"))?;
        display.set_debug_name(&format!("Analyze/Snapshot{slot}/Display"))?;
        self.captured += 1;
        self.slots[slot] = Some(Snapshot {
            id: self.captured,
            metadata,
            hdr,
            display,
        });
        Ok(slot)
    }
}

fn copy_image(builder: &mut RenderGraphBuilder<'_>, source: ImageId) -> Result<Arc<Texture>> {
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
