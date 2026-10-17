mod present;
mod rmse;
mod snapshot;

pub use rmse::rmse;
pub use snapshot::{Snapshot, SnapshotMetadata};

use anyhow::{ensure, Context, Result};
use std::sync::Arc;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::{vk, Descriptors, Gpu, Texture, TextureDesc};

pub const SNAPSHOT_CAPACITY: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageSource {
    #[default]
    Live,
    Snapshot(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct RmseResult {
    pub baseline: usize,
    pub candidate: usize,
    pub value: f64,
}

struct PendingRmse {
    slots: [usize; 2],
    ids: [u64; 2],
    readback: rmse::Readback,
}

#[derive(Default)]
pub struct Analyzer {
    snapshots: [Option<Snapshot>; SNAPSHOT_CAPACITY],
    next_slot: usize,
    next_id: u64,
    live: Option<Arc<Texture>>,
    presenter: Option<present::Presenter>,
    pending_rmse: Option<PendingRmse>,
    rmse_result: Option<RmseResult>,
}

impl Analyzer {
    pub fn snapshot(&self, slot: usize) -> Option<&Snapshot> {
        self.snapshots.get(slot)?.as_ref()
    }

    pub fn image(&self, source: ImageSource) -> Option<&Arc<Texture>> {
        match source {
            ImageSource::Live => self.live.as_ref(),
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
        if let Some(live) = &self.live {
            if live.desc() == desc {
                return builder.import_image(live.clone());
            }
        }
        let target = builder.create_image(desc)?;
        let texture = builder.export_image(target)?;
        texture.set_debug_name("Analyze/Live")?;
        self.live = Some(texture);
        Ok(target)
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
        let hdr = snapshot::copy_image(builder, hdr)?;
        let display = snapshot::copy_image(builder, display)?;
        let slot = self.next_slot;
        self.next_id += 1;
        hdr.set_debug_name(&format!("Analyze/Snapshot{slot}/HDR"))?;
        display.set_debug_name(&format!("Analyze/Snapshot{slot}/Display"))?;
        self.snapshots[slot] = Some(Snapshot {
            id: self.next_id,
            metadata,
            hdr,
            display,
        });
        self.next_slot = (slot + 1) % SNAPSHOT_CAPACITY;
        if self
            .rmse_result
            .is_some_and(|result| result.baseline == slot || result.candidate == slot)
        {
            self.rmse_result = None;
        }
        Ok(slot)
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
        if self.presenter.is_none() {
            self.presenter = Some(present::Presenter::new(builder.gpu())?);
        }
        self.presenter.as_mut().unwrap().render(
            builder,
            output,
            a,
            b,
            right.is_some(),
            split.clamp(0.0, 1.0),
        )
    }

    pub fn request_rmse(
        &mut self,
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        baseline: usize,
        candidate: usize,
    ) -> Result<()> {
        ensure!(
            self.pending_rmse.is_none(),
            "RMSE readback is already pending"
        );
        if self
            .rmse_result
            .is_some_and(|result| result.baseline == baseline && result.candidate == candidate)
        {
            return Ok(());
        }
        let a = self
            .snapshot(baseline)
            .context("baseline snapshot is unavailable")?;
        let b = self
            .snapshot(candidate)
            .context("candidate snapshot is unavailable")?;
        let ids = [a.id, b.id];
        let readback = rmse::Readback::new(gpu, descriptors, [&a.hdr, &b.hdr])?;
        self.pending_rmse = Some(PendingRmse {
            slots: [baseline, candidate],
            ids,
            readback,
        });
        self.rmse_result = None;
        Ok(())
    }

    pub fn poll_rmse(&mut self) -> Result<()> {
        let Some(pending) = &mut self.pending_rmse else {
            return Ok(());
        };
        let value = match pending.readback.poll() {
            Ok(None) => return Ok(()),
            Ok(Some(value)) => value,
            Err(error) => {
                self.pending_rmse = None;
                return Err(error);
            }
        };
        let pending = self.pending_rmse.take().unwrap();
        if pending.slots.iter().zip(pending.ids).all(|(&slot, id)| {
            self.snapshot(slot)
                .is_some_and(|snapshot| snapshot.id == id)
        }) {
            self.rmse_result = Some(RmseResult {
                baseline: pending.slots[0],
                candidate: pending.slots[1],
                value,
            });
        }
        Ok(())
    }

    pub fn rmse_pending(&self) -> bool {
        self.pending_rmse.is_some()
    }

    pub fn rmse_result(&self) -> Option<RmseResult> {
        self.rmse_result
    }
}

#[cfg(test)]
mod tests;
