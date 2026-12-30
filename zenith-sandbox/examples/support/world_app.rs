#[path = "materials.rs"]
mod materials;

#[path = "path_tracing_scene.rs"]
mod path_tracing_scene;

#[cfg(feature = "ui")]
#[path = "world_ui.rs"]
mod ui;
#[cfg(feature = "ui")]
pub use ui::InteractiveWorld;

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;

#[cfg(test)]
use glam::Vec3;
use path_tracing_scene::{frame_cerberus, ExampleScene, HDR_MAP};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::event::{DeviceEvent, WindowEvent};
use winit::keyboard::KeyCode;
use winit::window::Window;

use zenith::asset::mesh::{Mesh, Scene};
use zenith::asset::{texture::Texture, AssetServer, CpuRetention, FileSource, Handle};
use zenith::core::camera::{Camera, CameraController};
use zenith::core::input::InputActionMapper;
use zenith::core::log;
#[cfg(test)]
use zenith::renderer::RenderMode;
use zenith::renderer::{DebugMode, PathTracingSettings, SceneStatus, WorldRenderer};
use zenith::rendergraph::RenderGraphBuilder;
use zenith::rhi::{Descriptors, Gpu};
use zenith::{App, Args, RenderContext, RenderableApp};

impl ExampleScene {
    const ALL: [Self; 4] = [
        Self::Cerberus,
        Self::Materials,
        Self::ColoredRoom,
        Self::LivingRoom2,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Cerberus => "Cerberus",
            Self::Materials => "Materials · Lit",
            Self::ColoredRoom => "Colored room",
            Self::LivingRoom2 => "Living Room 2",
        }
    }
}

pub struct WorldApp {
    world_renderer: Option<WorldRenderer>,
    input: InputActionMapper,
    cameras: [Camera; ExampleScene::ALL.len()],
    aspect: f32,
    controller: CameraController,
    assets: AssetServer,
    skybox: Handle<Texture>,
    room_skybox: Handle<Texture>,
    studio: Handle<Texture>,
    first_frame_rendered: bool,
    model_requested: bool,
    model_to_frame: Option<Handle<Scene>>,
    model_index: Option<usize>,
    scene_indices: [Option<usize>; ExampleScene::ALL.len()],
    scene: ExampleScene,
    debug_mode: DebugMode,
}

impl WorldApp {
    fn toggle_scene(&mut self) -> anyhow::Result<()> {
        self.select_scene(ExampleScene::ALL[(self.scene as usize + 1) % ExampleScene::ALL.len()])
    }

    fn select_scene(&mut self, scene: ExampleScene) -> anyhow::Result<()> {
        if scene == self.scene {
            return Ok(());
        }
        if self.world_renderer.is_none() {
            return Ok(());
        }
        self.request_scene(scene)?;
        let renderer = self.world_renderer.as_mut().unwrap();
        // The first accumulated sample of the standard scene must use its own IBL.
        match scene {
            ExampleScene::Materials => renderer.set_skybox_blocking(&self.studio)?,
            ExampleScene::Cerberus | ExampleScene::LivingRoom2 => {
                renderer.queue_skybox(&self.skybox)
            }
            ExampleScene::ColoredRoom => renderer.queue_skybox(&self.room_skybox),
        }
        for option in ExampleScene::ALL {
            if let Some(index) = self.scene_indices[option as usize] {
                renderer.set_scene_visible(index, option == scene)?;
            }
        }
        scene.set_lighting(renderer)?;
        if scene == ExampleScene::Materials {
            self.debug_mode = DebugMode::empty();
            renderer.set_debug_mode(self.debug_mode);
        }
        renderer.reset_path_tracing();
        self.scene = scene;
        self.controller
            .set_move_speed(if scene == ExampleScene::Cerberus {
                70.0
            } else {
                5.0
            });
        log::info!("{} (T: cycle scenes)", scene.label());
        Ok(())
    }

    fn reset_materials(&mut self) -> anyhow::Result<()> {
        let renderer = self.world_renderer.as_mut().unwrap();
        self.cameras[ExampleScene::Materials as usize] = materials::camera(self.aspect);
        self.debug_mode = DebugMode::empty();
        renderer.set_debug_mode(self.debug_mode);
        materials::set_standard(renderer)?;
        let mut settings = renderer.path_tracing_settings();
        settings.max_bounces = PathTracingSettings::default().max_bounces;
        renderer.set_path_tracing(settings)?;
        renderer.reset_path_tracing();
        Ok(())
    }

    fn request_scene(&mut self, scene: ExampleScene) -> anyhow::Result<()> {
        if self.scene_indices[scene as usize].is_some() {
            return Ok(());
        }
        let handle = scene.load(&self.assets)?;
        let renderer = self.world_renderer.as_mut().unwrap();
        let index = if scene == ExampleScene::Materials {
            renderer.add_scene_blocking(&handle)?
        } else {
            renderer.queue_scene(&handle)
        };
        renderer.set_scene_visible(index, self.scene == scene)?;
        self.scene_indices[scene as usize] = Some(index);
        if scene == ExampleScene::Cerberus {
            self.model_to_frame = Some(handle);
        }
        if matches!(scene, ExampleScene::Cerberus | ExampleScene::LivingRoom2) {
            self.model_index = Some(index);
        }
        Ok(())
    }
}

impl App for WorldApp {
    fn new(_args: &Args) -> Result<Self, anyhow::Error> {
        let assets = AssetServer::builder()
            .source(FileSource::new(
                std::env::var_os("ZENITH_CONTENT").unwrap_or_else(|| "content".into()),
            ))
            .cache_dir(std::env::var_os("ZENITH_ASSET_CACHE").unwrap_or_else(|| "asset".into()))
            .with_builtin_assets()
            .cpu_retention::<Mesh>(CpuRetention::ReleaseAfterUpload)
            .cpu_retention::<Texture>(CpuRetention::ReleaseAfterUpload)
            .build()?;
        let skybox = assets.load::<Texture>(HDR_MAP)?;
        let generated_assets = AssetServer::builder().build()?;
        let room_skybox = path_tracing_scene::room_environment(&generated_assets);
        let mut controller = CameraController::new(0.3);
        controller.set_move_speed(5.0);
        Ok(Self {
            world_renderer: None,
            input: InputActionMapper::new(),
            cameras: ExampleScene::ALL.map(|scene| scene.camera(16.0 / 9.0)),
            aspect: 16.0 / 9.0,
            controller,
            first_frame_rendered: false,
            model_requested: false,
            model_to_frame: None,
            model_index: None,
            scene_indices: [None; ExampleScene::ALL.len()],
            scene: ExampleScene::LivingRoom2,
            debug_mode: DebugMode::empty(),
            assets,
            skybox,
            room_skybox,
            studio: materials::studio(&generated_assets),
        })
    }

    fn on_window_event(&mut self, event: &WindowEvent, window: &Window) {
        self.input.on_window_event(event);
        self.controller.on_window_event(event, window);
    }

    fn on_device_event(&mut self, event: &DeviceEvent) {
        self.controller.on_device_event(event);
    }

    fn tick(&mut self, delta_time: f32) {
        self.update_scene(delta_time, false, true);
    }
}

impl WorldApp {
    fn update_scene(&mut self, delta_time: f32, keyboard_captured: bool, camera_active: bool) {
        if self.first_frame_rendered && !self.model_requested {
            self.model_requested = true;
            if let Err(error) = self.request_scene(ExampleScene::LivingRoom2) {
                log::error!("Living Room 2 request failed: {error}");
            }
        }
        self.input.tick(delta_time);

        let keyboard_captured = keyboard_captured || !camera_active;
        let forward = if keyboard_captured {
            0.0
        } else {
            self.input.get_axis("walk")
        };
        let right = if keyboard_captured {
            0.0
        } else {
            self.input.get_axis("strafe")
        };
        let up = if keyboard_captured {
            0.0
        } else {
            self.input.get_axis("lift")
        };

        self.controller.update_cameras(
            delta_time,
            forward,
            right,
            up,
            std::iter::once(&mut self.cameras[self.scene as usize]).filter(|_| camera_active),
        );
        if keyboard_captured {
            return;
        }
        if self.input.is_action_just_pressed("toggle_scene") {
            if let Err(error) = self.toggle_scene() {
                log::error!("Scene switch: {error}");
            }
        }

        if self.input.is_action_just_pressed("toggle_diffuse_sh") {
            self.debug_mode.toggle(DebugMode::DIFFUSE_SH);
        }
        if self.input.is_action_just_pressed("debug_ao") {
            self.debug_mode.toggle(DebugMode::AMBIENT_OCCLUSION);
        }
        let toggle_furnace = self.input.is_action_just_pressed("toggle_furnace");
        let toggle_multiple_scattering = self
            .input
            .is_action_just_pressed("toggle_multiple_scattering");
        if toggle_furnace {
            self.debug_mode.toggle(DebugMode::WHITE_FURNACE);
            log::info!(
                "White furnace: {}",
                self.debug_mode.contains(DebugMode::WHITE_FURNACE)
            );
        }
        if let Some(renderer) = &mut self.world_renderer {
            renderer.set_debug_mode(self.debug_mode);
            let mut lighting = renderer.lighting_settings();
            if toggle_multiple_scattering {
                lighting.multiple_scattering = !lighting.multiple_scattering;
                log::info!("Multiple scattering: {}", lighting.multiple_scattering);
            }
            if self.input.is_action_just_pressed("toggle_ao") {
                lighting.ambient_occlusion.enabled = !lighting.ambient_occlusion.enabled;
                log::info!("Ambient occlusion: {}", lighting.ambient_occlusion.enabled);
            }
            if self.input.is_action_just_pressed("toggle_shadows") {
                lighting.shadows.enabled = !lighting.shadows.enabled;
                log::info!("Directional shadows: {}", lighting.shadows.enabled);
            }
            if self.input.is_action_just_pressed("toggle_directional") {
                lighting.directional.intensity = if lighting.directional.intensity > 0.0 {
                    0.0
                } else {
                    1.0
                };
            }
            if self.input.is_action_just_pressed("toggle_skylight") {
                lighting.sky_intensity = if lighting.sky_intensity > 0.0 {
                    0.0
                } else {
                    1.0
                };
            }
            if let Err(error) = renderer.set_lighting(lighting) {
                log::error!("Lighting settings: {error}");
            }
        }
    }
}

impl RenderableApp for WorldApp {
    fn prepare(
        &mut self,
        render_device: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        window: Arc<Window>,
    ) -> anyhow::Result<()> {
        let prepare_start = Instant::now();

        self.input
            .register_axis("walk", [KeyCode::KeyW], [KeyCode::KeyS], 0.2);
        self.input
            .register_axis("strafe", [KeyCode::KeyD], [KeyCode::KeyA], 0.2);
        self.input
            .register_axis("lift", [KeyCode::KeyE], [KeyCode::KeyQ], 0.2);
        self.input
            .register_action("toggle_diffuse_sh", [KeyCode::KeyM]);
        self.input
            .register_action("toggle_directional", [KeyCode::KeyL]);
        self.input
            .register_action("toggle_skylight", [KeyCode::KeyI]);
        self.input.register_action("toggle_scene", [KeyCode::KeyT]);
        self.input.register_action("toggle_ao", [KeyCode::KeyO]);
        self.input.register_action("debug_ao", [KeyCode::KeyN]);
        self.input
            .register_action("toggle_shadows", [KeyCode::KeyH]);
        self.input
            .register_action("toggle_furnace", [KeyCode::KeyF]);
        self.input
            .register_action("toggle_multiple_scattering", [KeyCode::KeyC]);
        log::info!("O: ambient occlusion; N: AO debug view; H: directional shadows");
        log::info!(
            "F: white furnace debug view; C: multiple-scattering compensation; T: switch scene"
        );

        let size = window.inner_size();
        let aspect = if size.height == 0 {
            1.0
        } else {
            (size.width as f32) / (size.height as f32)
        };
        self.aspect = aspect;
        self.cameras = ExampleScene::ALL.map(|scene| scene.camera(aspect));

        let skybox = &self.skybox;
        let renderer_start = Instant::now();
        let mut renderer = WorldRenderer::new(render_device, descriptors, size.width, size.height)?
            .with_asset_server(&self.assets);
        renderer.set_staging_cache_budget(0);

        let wait_start = Instant::now();
        skybox.wait()?;
        let upload_start = Instant::now();
        renderer.set_skybox(render_device, descriptors, skybox)?;
        log::info!("Asset CPU counters: {:?}", self.assets.stats());
        log::info!("Asset GPU counters: {:?}", renderer.upload_stats());
        self.assets.watch(Some(Duration::from_secs(1)));
        let upload_end = Instant::now();

        self.world_renderer = Some(renderer);
        let ms = |duration: Duration| duration.as_secs_f64() * 1_000.0;
        log::info!(
            "WorldApp prepare timings: prepare={:.3}ms, renderer_and_asset_wait={:.3}ms, asset_wait_after_renderer={:.3}ms, world_renderer_new={:.3}ms, gpu_upload={:.3}ms",
            ms(prepare_start.elapsed()),
            ms(upload_start - renderer_start),
            ms(upload_start - wait_start),
            ms(wait_start - renderer_start),
            ms(upload_end - upload_start)
        );
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let standard = &mut self.cameras[ExampleScene::Materials as usize];
        let aspect = width as f32 / height as f32;
        if standard.position() == materials::camera(self.aspect).position() {
            standard.set_position(materials::camera(aspect).position());
        }
        self.aspect = aspect;
        for camera in &mut self.cameras {
            camera.set_aspect_ratio(aspect);
        }
        self.world_renderer.as_mut().unwrap().resize(width, height);
    }

    fn render(
        &mut self,
        builder: &mut RenderGraphBuilder,
        context: RenderContext,
    ) -> anyhow::Result<()> {
        self.frame_model();
        let renderer = self.world_renderer.as_mut().unwrap();
        renderer.render(builder, &self.cameras[self.scene as usize], context.output)?;
        self.finish_frame();
        Ok(())
    }
}

impl WorldApp {
    fn frame_model(&mut self) {
        if let Some(handle) = &self.model_to_frame {
            let camera = &mut self.cameras[ExampleScene::Cerberus as usize];
            let framed = handle
                .with_snapshot(|scene| scene.is_some_and(|scene| frame_cerberus(&scene, camera)));
            if framed || handle.last_error().is_some() {
                self.model_to_frame = None;
            }
        }
    }

    fn finish_frame(&mut self) {
        let renderer = self.world_renderer.as_ref().unwrap();
        self.first_frame_rendered = true;
        if let Some(index) = self.model_index {
            match renderer.scene_status(index) {
                Some(SceneStatus::Ready { .. }) => {
                    log::info!(
                        "Streamed model ready; CPU: {:?}; GPU: {:?}",
                        self.assets.stats(),
                        renderer.upload_stats()
                    );
                    self.model_index = None;
                }
                Some(SceneStatus::Failed { .. }) => self.model_index = None,
                _ => {}
            }
        }
    }
}
