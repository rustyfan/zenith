mod export;
mod metrics;
mod path_tracing;
mod present;
mod readback;
mod rmse;
mod snapshot;

pub use export::{save_rgba8, FrameCapture};
pub use metrics::{ImageMetrics, ImageStatistics, LinearImage};
pub use path_tracing::{MeasurementPlan, PathTracingAnalysis};
pub use readback::ImageReadback;
pub use rmse::rmse;
pub use snapshot::{Snapshot, SnapshotMetadata};

use anyhow::{ensure, Context, Result};
use std::sync::Arc;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::{Descriptors, Gpu};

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

enum Measurement {
    Pending(Box<readback::Readback>),
    Ready(f64),
}

struct Comparison {
    slots: [usize; 2],
    ids: [u64; 2],
    measurement: Measurement,
}

#[derive(Default)]
pub struct Analyzer {
    snapshots: snapshot::Snapshots,
    display: present::Display,
    comparison: Option<Comparison>,
}

impl Analyzer {
    pub fn snapshot(&self, slot: usize) -> Option<&Snapshot> {
        self.snapshots.get(slot)
    }

    pub fn capture(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        hdr: ImageId,
        display: ImageId,
        metadata: SnapshotMetadata,
    ) -> Result<usize> {
        self.snapshots.capture(builder, hdr, display, metadata)
    }

    pub fn request_rmse(
        &mut self,
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        baseline: usize,
        candidate: usize,
    ) -> Result<()> {
        ensure!(!self.rmse_pending(), "RMSE readback is already pending");
        if self
            .rmse_result()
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
        let readback = readback::Readback::new(gpu, descriptors, [a.hdr(), b.hdr()])?;
        self.comparison = Some(Comparison {
            slots: [baseline, candidate],
            ids: [a.id, b.id],
            measurement: Measurement::Pending(Box::new(readback)),
        });
        Ok(())
    }

    pub fn poll_rmse(&mut self) -> Result<()> {
        let Some(mut pair) = self.comparison.take() else {
            return Ok(());
        };
        if let Measurement::Pending(readback) = &mut pair.measurement {
            if readback.ready()? {
                if !self.snapshots.matches(pair.slots, pair.ids) {
                    return Ok(());
                }
                let [baseline, candidate] = readback.read()?;
                pair.measurement = Measurement::Ready(rmse(baseline.pixels(), candidate.pixels())?);
            }
        }
        self.comparison = Some(pair);
        Ok(())
    }

    pub fn rmse_pending(&self) -> bool {
        self.comparison
            .as_ref()
            .is_some_and(|pair| matches!(pair.measurement, Measurement::Pending(_)))
    }

    pub fn rmse_result(&self) -> Option<RmseResult> {
        let pair = self.comparison.as_ref()?;
        let Measurement::Ready(value) = pair.measurement else {
            return None;
        };
        self.snapshots
            .matches(pair.slots, pair.ids)
            .then_some(RmseResult {
                baseline: pair.slots[0],
                candidate: pair.slots[1],
                value,
            })
    }
}

#[cfg(test)]
mod tests;
