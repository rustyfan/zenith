use super::{GpuMesh, WorldRenderer, MATERIAL_TEXTURES};
use crate::{
    gpu_assets::{AssetUploadStats, GpuAssets, UploadTicket},
    ibl::ImageBasedLightingRenderer,
};
use anyhow::{ensure, Context, Result};
use glam::Mat4;
use std::sync::Arc;
use zenith_asset::{
    material::Material, mesh::Scene, texture::Texture as CpuTexture, Asset, AssetError,
    AssetServer, CookedAsset, ErrorKind, Handle, LoadState, Revision,
};
use zenith_rhi::{Descriptors, Gpu, ImageBinding};

pub(super) struct SceneEntry {
    handle: Handle<Scene>,
    pub(super) revision: Option<Revision>,
    pub(super) meshes: Vec<GpuMesh>,
    stream: StreamState,
    visible: bool,
}
struct SkyboxEntry {
    handle: Handle<CpuTexture>,
    revision: Option<Revision>,
    stream: StreamState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneStatus {
    Waiting,
    Uploading,
    Ready { revision: Revision },
    Failed { message: String },
}

#[derive(Default)]
struct StreamState {
    failure: Option<(Option<Revision>, String)>,
    restoring: bool,
}

impl StreamState {
    fn fail<T: Asset>(&mut self, handle: &Handle<T>, error: impl std::fmt::Display) {
        let revision = handle.revision();
        if self
            .failure
            .as_ref()
            .is_none_or(|(failed, _)| *failed != revision)
        {
            let message = error.to_string();
            zenith_core::log::error!("Asset {:?}: {message}", handle.address());
            self.failure = Some((revision, message));
        }
    }

    fn needs_update<T: Asset>(&mut self, handle: &Handle<T>, current: Option<Revision>) -> bool {
        if matches!(
            handle.state(),
            LoadState::Loading | LoadState::Reloading { .. }
        ) {
            self.failure = None;
            return false;
        }
        if let Some(error) = handle.last_error() {
            self.fail(handle, error);
            return false;
        }
        if self
            .failure
            .as_ref()
            .is_some_and(|(revision, _)| *revision == handle.revision())
        {
            return false;
        }
        self.failure = None;
        current.is_none() || current != handle.revision()
    }

    fn schedule<T: CookedAsset>(
        &mut self,
        server: Option<&AssetServer>,
        handle: &Handle<T>,
        prepared: Result<Option<Pending>>,
    ) -> Result<Option<Pending>> {
        match prepared {
            Ok(Some(pending)) => return Ok(Some(pending)),
            Ok(None) => self.restore(server, handle),
            Err(error) if error.is::<AssetError>() => self.fail(handle, error),
            Err(error) => return Err(error),
        }
        Ok(None)
    }

    fn restore<T: CookedAsset>(&mut self, server: Option<&AssetServer>, handle: &Handle<T>) {
        let result = if self.restoring {
            Err(anyhow::anyhow!(
                "required CPU data remains unavailable after restoration"
            ))
        } else {
            restore(server, handle)
        };
        match result {
            Ok(()) => self.restoring = true,
            Err(error) => self.fail(handle, error),
        }
    }
}

fn wait_for_load<T: Asset>(handle: &Handle<T>) -> Result<()> {
    if !matches!(handle.state(), LoadState::CpuReleased { .. }) {
        handle.wait()?;
    }
    Ok(())
}

fn restore<T: CookedAsset>(server: Option<&AssetServer>, handle: &Handle<T>) -> Result<()> {
    let server = server.context(
        "CPU data is unavailable; bind its AssetServer with with_asset_server or reload it explicitly",
    )?;
    server.reload(handle)?;
    Ok(())
}

enum Prepared {
    Scene {
        index: usize,
        revision: Revision,
        meshes: Vec<GpuMesh>,
    },
    Skybox {
        handle: Handle<CpuTexture>,
        revision: Revision,
        binding: Arc<ImageBinding>,
    },
}
struct Pending {
    ticket: UploadTicket,
    value: Prepared,
}

pub(super) struct Resources {
    pub(super) scenes: Vec<SceneEntry>,
    skybox: Option<SkyboxEntry>,
    pub(super) assets: GpuAssets,
    server: Option<AssetServer>,
    pending: Option<Pending>,
}

impl Resources {
    pub(super) fn new(gpu: &Arc<Gpu>, descriptors: &Arc<Descriptors>) -> Self {
        Self {
            scenes: Vec::new(),
            skybox: None,
            assets: GpuAssets::new(gpu, descriptors),
            server: None,
            pending: None,
        }
    }

    pub(super) fn visible_meshes(&self) -> impl Iterator<Item = &GpuMesh> {
        self.scenes
            .iter()
            .filter(|scene| scene.visible)
            .flat_map(|scene| &scene.meshes)
    }

    #[cfg(test)]
    pub(super) fn wait_for_upload(&mut self) -> Result<()> {
        self.pending
            .as_mut()
            .context("no pending upload")?
            .ticket
            .wait()
    }

    #[cfg(test)]
    pub(super) fn skybox_revision(&self) -> Option<Revision> {
        self.skybox.as_ref()?.revision
    }

    fn complete_pending(&mut self, ibl: &mut ImageBasedLightingRenderer, wait: bool) -> Result<()> {
        let Some(mut pending) = self.pending.take() else {
            return Ok(());
        };
        if wait {
            pending.ticket.wait()?;
        } else if !pending.ticket.poll()? {
            self.pending = Some(pending);
            return Ok(());
        }
        self.commit(ibl, pending)?;
        Ok(())
    }

    fn commit(
        &mut self,
        ibl: &mut ImageBasedLightingRenderer,
        mut pending: Pending,
    ) -> Result<bool> {
        let accepted = self.publish(ibl, pending.value);
        if matches!(accepted, Ok(true)) {
            pending.ticket.release_cpu();
        }
        self.assets.recycle(pending.ticket);
        accepted
    }

    fn publish(&mut self, ibl: &mut ImageBasedLightingRenderer, value: Prepared) -> Result<bool> {
        match value {
            Prepared::Scene {
                index,
                revision,
                meshes,
            } => {
                let scene = &mut self.scenes[index];
                if scene.handle.revision() != Some(revision) {
                    return Ok(false);
                }
                scene.meshes = meshes;
                scene.revision = Some(revision);
                scene.stream = StreamState::default();
            }
            Prepared::Skybox {
                handle,
                revision,
                binding,
            } => {
                let Some(skybox) = self.skybox.as_mut().filter(|skybox| {
                    skybox.handle == handle && handle.revision() == Some(revision)
                }) else {
                    return Ok(false);
                };
                ibl.set_skybox(binding)?;
                skybox.revision = Some(revision);
                skybox.stream = StreamState::default();
            }
        }
        Ok(true)
    }

    fn prepare_blocking<T: CookedAsset>(
        &mut self,
        handle: &Handle<T>,
        prepare: impl Fn(&mut GpuAssets, &Handle<T>) -> Result<Option<Pending>>,
        unavailable: &'static str,
    ) -> Result<Pending> {
        let mut pending = if let Some(pending) = prepare(&mut self.assets, handle)? {
            pending
        } else {
            restore(self.server.as_ref(), handle)?;
            handle.wait()?;
            prepare(&mut self.assets, handle)?.context(unavailable)?
        };
        pending.ticket.wait()?;
        Ok(pending)
    }
}

impl WorldRenderer {
    pub fn with_asset_server(mut self, server: &AssetServer) -> Self {
        self.resources.server = Some(server.clone());
        self
    }

    pub fn set_staging_cache_budget(&mut self, bytes: u64) {
        self.resources.assets.set_staging_cache_budget(bytes);
    }

    pub fn scene_status(&self, index: usize) -> Option<SceneStatus> {
        let entry = self.resources.scenes.get(index)?;
        if matches!(
            self.resources.pending.as_ref().map(|pending| &pending.value),
            Some(Prepared::Scene { index: pending, .. }) if *pending == index
        ) {
            return Some(SceneStatus::Uploading);
        }
        if let Some((_, message)) = &entry.stream.failure {
            return Some(SceneStatus::Failed {
                message: message.clone(),
            });
        }
        if let Some(error) = entry.handle.last_error() {
            return Some(SceneStatus::Failed {
                message: error.to_string(),
            });
        }
        Some(match entry.revision {
            Some(revision)
                if Some(revision) == entry.handle.revision()
                    && !matches!(entry.handle.state(), LoadState::Reloading { .. }) =>
            {
                SceneStatus::Ready { revision }
            }
            _ => SceneStatus::Waiting,
        })
    }

    pub fn retry_scene(&mut self, index: usize) -> Result<()> {
        let entry = self
            .resources
            .scenes
            .get_mut(index)
            .context("invalid scene index")?;
        restore(self.resources.server.as_ref(), &entry.handle)?;
        entry.stream = StreamState::default();
        Ok(())
    }

    pub fn upload_stats(&self) -> AssetUploadStats {
        self.resources.assets.stats()
    }

    pub fn queue_scene(&mut self, scene: &Handle<Scene>) -> usize {
        let index = self.resources.scenes.len();
        self.resources.scenes.push(SceneEntry {
            handle: scene.clone(),
            revision: None,
            meshes: Vec::new(),
            stream: StreamState::default(),
            visible: true,
        });
        index
    }

    pub fn set_scene_visible(&mut self, index: usize, visible: bool) -> Result<()> {
        self.resources
            .scenes
            .get_mut(index)
            .context("invalid scene index")?
            .visible = visible;
        Ok(())
    }

    pub fn queue_skybox(&mut self, texture: &Handle<CpuTexture>) {
        self.resources.skybox = Some(SkyboxEntry {
            handle: texture.clone(),
            revision: None,
            stream: StreamState::default(),
        });
    }

    pub fn add_scene(
        &mut self,
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        scene: &Handle<Scene>,
    ) -> Result<()> {
        self.resources.assets.check_device(gpu, descriptors)?;
        self.add_scene_blocking(scene).map(|_| ())
    }

    pub fn add_scene_blocking(&mut self, scene: &Handle<Scene>) -> Result<usize> {
        self.resources.complete_pending(&mut self.ibl, true)?;
        wait_for_load(scene)?;
        self.geometry_ready(true)?;
        let index = self.resources.scenes.len();
        let pending = self.resources.prepare_blocking(
            scene,
            |assets, handle| prepare_scene(assets, index, handle),
            "scene CPU data could not be restored",
        )?;
        self.queue_scene(scene);
        let result = self.resources.commit(&mut self.ibl, pending);
        if !matches!(result, Ok(true)) {
            self.resources.scenes.pop();
        }
        ensure!(result?, "scene changed during upload");
        Ok(index)
    }

    pub fn set_skybox(
        &mut self,
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        texture: &Handle<CpuTexture>,
    ) -> Result<()> {
        self.resources.assets.check_device(gpu, descriptors)?;
        self.set_skybox_blocking(texture)
    }

    pub fn set_skybox_blocking(&mut self, texture: &Handle<CpuTexture>) -> Result<()> {
        self.resources.complete_pending(&mut self.ibl, true)?;
        wait_for_load(texture)?;
        let pending = self.resources.prepare_blocking(
            texture,
            prepare_skybox,
            "skybox CPU data could not be restored",
        )?;
        let previous = self.resources.skybox.take();
        self.queue_skybox(texture);
        let result = self.resources.commit(&mut self.ibl, pending);
        if !matches!(result, Ok(true)) {
            self.resources.skybox = previous;
        }
        ensure!(result?, "skybox changed during upload");
        Ok(())
    }

    pub(super) fn update_assets(&mut self) -> Result<()> {
        zenith_core::profile::scope!("Scene asset update");
        self.resources.complete_pending(&mut self.ibl, false)?;
        if self.resources.pending.is_some() {
            return Ok(());
        }
        for index in 0..self.resources.scenes.len() {
            let entry = &mut self.resources.scenes[index];
            if !entry.stream.needs_update(&entry.handle, entry.revision)
                || !self.geometry_ready(false)?
            {
                continue;
            }
            let resources = &mut self.resources;
            let entry = &mut resources.scenes[index];
            let prepared = prepare_scene(&mut resources.assets, index, &entry.handle);
            resources.pending =
                entry
                    .stream
                    .schedule(resources.server.as_ref(), &entry.handle, prepared)?;
            if resources.pending.is_some() {
                return Ok(());
            }
        }
        let resources = &mut self.resources;
        if let Some(skybox) = &mut resources.skybox {
            if skybox.stream.needs_update(&skybox.handle, skybox.revision) {
                let prepared = prepare_skybox(&mut resources.assets, &skybox.handle);
                resources.pending =
                    skybox
                        .stream
                        .schedule(resources.server.as_ref(), &skybox.handle, prepared)?;
            }
        }
        Ok(())
    }
}

fn material_textures(material: &Material) -> [&Option<Handle<CpuTexture>>; MATERIAL_TEXTURES] {
    [
        &material.base_color_tex,
        &material.mra_tex,
        &material.normal_tex,
        &material.clearcoat_tex,
        &material.clearcoat_roughness_tex,
        &material.clearcoat_normal_tex,
        &material.emissive_tex,
    ]
}

fn prepare_scene(
    assets: &mut GpuAssets,
    index: usize,
    handle: &Handle<Scene>,
) -> Result<Option<Pending>> {
    handle.with_snapshot(|snapshot| {
        let Some(scene) = snapshot else {
            return Ok(None);
        };
        for instance in &scene.instances {
            if Mat4::from_cols_array(&instance.transform)
                .determinant()
                .abs()
                < 1e-12
            {
                continue;
            }
            let Some(material) = instance.material.get() else {
                return Ok(None);
            };
            if assets.cached_mesh(&instance.mesh).is_none() {
                let Some(mesh) = instance.mesh.get() else {
                    return Ok(None);
                };
                mesh.validate()?;
            }
            material
                .shading_model
                .validate(material.clearcoat, material.hair)?;
            material.specular.validate(material.transmission)?;
            for texture in material_textures(&material).into_iter().flatten() {
                if assets.cached_texture(texture).is_none() {
                    let Some(texture) = texture.get() else {
                        return Ok(None);
                    };
                    texture.validate()?;
                }
            }
        }
        let mut upload = assets.begin()?;
        let mut meshes = Vec::with_capacity(scene.instances.len());
        for instance in &scene.instances {
            let model = Mat4::from_cols_array(&instance.transform);
            let determinant = model.determinant();
            if determinant.abs() < 1e-12 {
                continue;
            }
            let material = instance
                .material
                .snapshot()
                .context("material is not loaded")?;
            if material.is_null_surface() {
                continue;
            }
            let mut textures = std::array::from_fn(|_| None);
            for (slot, texture) in textures.iter_mut().zip(material_textures(&material)) {
                if let Some(texture) = texture {
                    *slot = Some(assets.texture(&mut upload, texture)?);
                }
            }
            let geometry = assets.mesh(&mut upload, &instance.mesh)?;
            if material.hair.is_some() && !geometry.has_tangents {
                return Err(AssetError::new(
                    ErrorKind::InvalidData,
                    "hair geometry requires root-to-tip tangents",
                )
                .into());
            }
            meshes.push(GpuMesh {
                geometry,
                model: model.to_cols_array(),
                normal_matrix: model.inverse().transpose().to_cols_array(),
                mirrored: determinant < 0.0,
                double_sided: material.double_sided,
                specular: material.specular,
                emissive: material.emissive,
                base_color: material.base_color,
                metallic: material.metallic,
                roughness: material.roughness,
                shading_model: material.shading_model,
                clearcoat: material.clearcoat,
                hair: material.hair,
                textures,
            });
            upload.consumed(&instance.material, &material);
        }
        upload.consumed(handle, &scene);
        Ok(Some(Pending {
            ticket: assets.submit(upload)?,
            value: Prepared::Scene {
                index,
                revision: scene.revision,
                meshes,
            },
        }))
    })
}

fn prepare_skybox(assets: &mut GpuAssets, handle: &Handle<CpuTexture>) -> Result<Option<Pending>> {
    handle.with_snapshot(|snapshot| {
        let cube = if let Some(binding) = assets.cached_texture(handle) {
            binding.view().texture().desc().cube
        } else if let Some(texture) = snapshot {
            texture.validate()?;
            texture.is_cubemap
        } else {
            return Ok(None);
        };
        if !cube {
            return Err(AssetError::new(ErrorKind::InvalidData, "skybox must be a cubemap").into());
        }
        let mut upload = assets.begin()?;
        let binding = assets.texture(&mut upload, handle)?;
        let revision = handle.revision().context("skybox has no revision")?;
        Ok(Some(Pending {
            ticket: assets.submit(upload)?,
            value: Prepared::Skybox {
                handle: handle.clone(),
                revision,
                binding,
            },
        }))
    })
}
