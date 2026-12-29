#[path = "analyze.rs"]
mod analyze;

use super::{ExampleScene, WorldApp};
use std::{sync::Arc, time::Instant};
use winit::{
    event::{DeviceEvent, ElementState, WindowEvent},
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};
use zenith::core::log;
use zenith::renderer::{analyze::SnapshotMetadata, DebugMode, RenderMode};
use zenith::rendergraph::RenderGraphBuilder;
use zenith::rhi::{Descriptors, Gpu};
#[cfg(feature = "cpu-profiling")]
use zenith::ui::CpuProfiler;
use zenith::ui::{
    egui, DetachablePanel, Egui, FrameTimings, GpuTimingGraph, PanelRequest, UiFrame,
};
use zenith::{App, Args, RenderContext, RenderableApp};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum UiTab {
    Controls,
    GpuTimings,
    FrameTimings,
    Analyze,
    #[cfg(feature = "cpu-profiling")]
    CpuProfiler,
}

pub struct InteractiveWorld {
    world: WorldApp,
    window: Option<Arc<Window>>,
    ui: Option<Egui>,
    panel: DetachablePanel,
    ui_tab: UiTab,
    gpu_timing: Option<GpuTimingGraph>,
    frame_timings: FrameTimings,
    analyze: analyze::AnalyzeUi,
    #[cfg(feature = "cpu-profiling")]
    cpu_profiler: CpuProfiler,
    frame_time: f32,
}

impl InteractiveWorld {
    fn ui_frame(&mut self) -> anyhow::Result<Option<UiFrame>> {
        zenith::core::profile::scope!("UI build");
        let (Some(ui), Some(renderer)) = (&mut self.ui, &mut self.world.world_renderer) else {
            return Ok(None);
        };
        let mut lighting = renderer.lighting_settings();
        let mut post_processing = renderer.post_processing_settings();
        let mut render_mode = renderer.render_mode();
        let mut path_tracing = renderer.path_tracing_settings();
        let path_tracing_supported = renderer.path_tracing_supported();
        let spp = renderer.path_tracing_spp();
        let mut restart = false;
        let mut diffuse_sh = self.world.debug_mode.contains(DebugMode::DIFFUSE_SH);
        let mut ambient_occlusion = self.world.debug_mode.contains(DebugMode::AMBIENT_OCCLUSION);
        let mut white_furnace = self.world.debug_mode.contains(DebugMode::WHITE_FURNACE);
        let mut scene = self.world.scene;
        let mut reset_materials = false;
        let detached = ui.is_detached();
        let frame = ui.run(|root| {
            self.panel.show(root, detached, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.ui_tab, UiTab::Controls, "Controls");
                    ui.selectable_value(&mut self.ui_tab, UiTab::GpuTimings, "GPU timings");
                    ui.selectable_value(&mut self.ui_tab, UiTab::FrameTimings, "Frame timings");
                    ui.selectable_value(&mut self.ui_tab, UiTab::Analyze, "Analyze");
                    #[cfg(feature = "cpu-profiling")]
                    ui.selectable_value(&mut self.ui_tab, UiTab::CpuProfiler, "CPU profiler");
                });
                ui.separator();
                ui.label(format!(
                    "{:.0} FPS  |  {:.2} ms",
                    1.0 / self.frame_time.max(0.000001),
                    self.frame_time * 1000.0
                ));
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(self.ui_tab)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.ui_tab {
                        UiTab::Controls => {
                            egui::ComboBox::from_label("Scene")
                                .selected_text(scene.label())
                                .show_ui(ui, |ui| {
                                    for option in ExampleScene::ALL {
                                        ui.selectable_value(&mut scene, option, option.label());
                                    }
                                });
                            if scene == ExampleScene::Materials {
                                ui.small(format!("Roughness → {:?}", super::materials::ROUGHNESS));
                                ui.small(format!("Metallic ↓ {:?}", super::materials::METALLIC));
                                reset_materials =
                                    ui.button("Reset Lit camera and lighting").clicked();
                            }
                            egui::ComboBox::from_label("Render mode")
                                .selected_text(match render_mode {
                                    RenderMode::Raster => "Raster",
                                    RenderMode::PathTracing => "Path tracing",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut render_mode,
                                        RenderMode::Raster,
                                        "Raster",
                                    );
                                    ui.add_enabled_ui(path_tracing_supported, |ui| {
                                        ui.selectable_value(
                                            &mut render_mode,
                                            RenderMode::PathTracing,
                                            "Path tracing",
                                        );
                                    });
                                });
                            if render_mode == RenderMode::PathTracing {
                                ui.small(if scene == ExampleScene::Materials {
                                    "Lit · directional light + studio IBL"
                                } else {
                                    "Opaque / clearcoat · directional light, emission + IBL"
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Target SPP");
                                    ui.add(
                                        egui::DragValue::new(&mut path_tracing.target_spp)
                                            .range(1..=1_048_576),
                                    );
                                });
                                ui.add(
                                    egui::Slider::new(&mut path_tracing.samples_per_frame, 1..=64)
                                        .text("Samples per frame"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut path_tracing.max_bounces, 1..=8)
                                        .text("Bounces"),
                                );
                                ui.label(format!("{spp} / {} SPP", path_tracing.target_spp));
                                restart |= ui.button("Restart accumulation").clicked();
                            }
                            ui.separator();
                            ui.add(
                                egui::Slider::new(&mut post_processing.exposure, 0.0..=8.0)
                                    .text("Exposure"),
                            );
                            ui.add(
                                egui::Slider::new(&mut lighting.directional.intensity, 0.0..=8.0)
                                    .text("Directional"),
                            );
                            ui.add(
                                egui::Slider::new(&mut lighting.sky_intensity, 0.0..=8.0)
                                    .text("Skylight"),
                            );
                            ui.add_enabled_ui(render_mode == RenderMode::Raster, |ui| {
                                ui.checkbox(&mut lighting.shadows.enabled, "Directional shadows");
                                ui.checkbox(&mut lighting.local_reflections, "Local reflections");
                                ui.checkbox(
                                    &mut lighting.ambient_occlusion.enabled,
                                    "Ambient occlusion",
                                );
                            });
                            ui.checkbox(&mut lighting.multiple_scattering, "Multiple scattering");
                            ui.separator();
                            ui.add_enabled_ui(render_mode == RenderMode::Raster, |ui| {
                                ui.checkbox(&mut diffuse_sh, "Diffuse SH view");
                                ui.checkbox(&mut ambient_occlusion, "AO view");
                                ui.checkbox(&mut white_furnace, "White furnace");
                            });
                            ui.separator();
                            ui.small("T: cycle scenes.");
                            if !detached {
                                ui.small("Drag outside this panel to look around.");
                                ui.small("WASD / Q / E to move.");
                            }
                        }
                        UiTab::GpuTimings => {
                            let mut enabled = self.gpu_timing.is_some();
                            if ui.checkbox(&mut enabled, "Enable pass graph").changed() {
                                self.gpu_timing = enabled.then(GpuTimingGraph::default);
                            }
                            if let Some(graph) = &mut self.gpu_timing {
                                graph.show(ui);
                            }
                        }
                        UiTab::FrameTimings => {
                            self.frame_timings.show(ui);
                        }
                        UiTab::Analyze => self.analyze.show(ui),
                        #[cfg(feature = "cpu-profiling")]
                        UiTab::CpuProfiler => {
                            self.cpu_profiler.show(ui);
                        }
                    });
            });
        });
        renderer.set_lighting(lighting)?;
        renderer.set_post_processing(post_processing)?;
        renderer.set_render_mode(render_mode)?;
        renderer.set_path_tracing(path_tracing)?;
        if restart {
            renderer.reset_path_tracing();
        }
        self.world.debug_mode.set(DebugMode::DIFFUSE_SH, diffuse_sh);
        self.world
            .debug_mode
            .set(DebugMode::AMBIENT_OCCLUSION, ambient_occlusion);
        self.world
            .debug_mode
            .set(DebugMode::WHITE_FURNACE, white_furnace);
        renderer.set_debug_mode(self.world.debug_mode);
        if scene != self.world.scene {
            self.world.select_scene(scene)?;
        }
        if reset_materials {
            self.world.reset_materials()?;
        }
        if self.world.controller.is_cursor_grabbed() {
            if let Some(window) = &self.window {
                window.set_cursor_visible(false);
            }
        }
        Ok(Some(frame))
    }
}

impl App for InteractiveWorld {
    fn new(args: &Args) -> anyhow::Result<Self> {
        Ok(Self {
            world: WorldApp::new(args)?,
            window: None,
            ui: None,
            panel: DetachablePanel::new("Zenith"),
            ui_tab: if std::env::var_os("ZENITH_TEST_GPU_TIMINGS").is_some() {
                UiTab::GpuTimings
            } else {
                UiTab::Controls
            },
            gpu_timing: Some(GpuTimingGraph::default()),
            frame_timings: FrameTimings::default(),
            analyze: analyze::AnalyzeUi::default(),
            #[cfg(feature = "cpu-profiling")]
            cpu_profiler: CpuProfiler::default(),
            frame_time: 1.0 / 60.0,
        })
    }

    fn on_window_event(&mut self, event: &WindowEvent, window: &Window) {
        let consumed = self.ui.as_mut().is_some_and(|ui| {
            let panel_consumed = !ui.is_detached()
                && self
                    .panel
                    .on_window_event(event, window, ui.context().pixels_per_point());
            ui.on_window_event(event) || panel_consumed
        });
        let release = matches!(
            event,
            WindowEvent::KeyboardInput {
                event: winit::event::KeyEvent {
                    state: ElementState::Released,
                    ..
                },
                ..
            } | WindowEvent::MouseInput {
                state: ElementState::Released,
                ..
            } | WindowEvent::Focused(false)
        );
        let keyboard_captured = self
            .ui
            .as_ref()
            .is_some_and(|ui| !ui.is_detached() && ui.context().egui_wants_keyboard_input());
        let shortcut = self.analyze.shortcut(event, keyboard_captured);
        let divider = self.analyze.pointer_event(event, window, consumed);
        if shortcut || divider {
            return;
        }
        if consumed && !release {
            return;
        }
        if !self.analyze.camera_active() && !release {
            return;
        }
        self.world.on_window_event(event, window);
    }

    fn on_device_event(&mut self, event: &DeviceEvent) {
        if !self.analyze.camera_active() {
            return;
        }
        if self
            .ui
            .as_ref()
            .is_some_and(|ui| !ui.is_detached() && ui.context().egui_wants_pointer_input())
        {
            return;
        }
        self.world.on_device_event(event);
    }

    fn tick(&mut self, delta_time: f32) {
        self.frame_time += (delta_time - self.frame_time) * 0.1;
        let keyboard_captured = self
            .ui
            .as_ref()
            .is_some_and(|ui| !ui.is_detached() && ui.context().egui_wants_keyboard_input());
        self.world
            .update_scene(delta_time, keyboard_captured, self.analyze.camera_active());
    }
}

impl RenderableApp for InteractiveWorld {
    fn update_windows(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        let Some(ui) = &mut self.ui else {
            return Ok(());
        };
        match self.panel.take_request() {
            Some(PanelRequest::Detach(rect)) => {
                if let Err(error) = ui.detach(event_loop, self.panel.title(), rect) {
                    log::error!("Cannot detach UI: {error:#}");
                }
            }
            Some(PanelRequest::Dock) => ui.dock()?,
            None => {}
        }
        if ui.update_detached_window() {
            if let Some(target) = ui.acquire_detached_frame()? {
                if let Some(frame) = self.ui_frame()? {
                    self.ui.as_mut().unwrap().paint_detached(target, frame)?;
                }
            }
        }
        Ok(())
    }

    fn on_auxiliary_window_event(
        &mut self,
        window_id: WindowId,
        event: &WindowEvent,
    ) -> anyhow::Result<()> {
        let Some(ui) = &mut self.ui else {
            return Ok(());
        };
        let Some(window) = ui
            .detached_window()
            .filter(|window| window.id() == window_id)
        else {
            return Ok(());
        };
        if self
            .panel
            .on_detached_window_event(event, window, ui.context().pixels_per_point())
        {
            return Ok(());
        }
        ui.on_detached_window_event(event);
        self.analyze
            .shortcut(event, ui.context().egui_wants_keyboard_input());
        if matches!(event, WindowEvent::CloseRequested) {
            self.panel.request_dock();
        }
        Ok(())
    }

    fn gpu_timing_enabled(&self) -> bool {
        self.ui.is_some()
            && (self.ui_tab == UiTab::FrameTimings
                || self
                    .gpu_timing
                    .as_ref()
                    .is_some_and(|graph| !graph.is_paused()))
    }

    fn on_frame_timings(&mut self, frame_number: u64, cpu_ms: f64, gpu_ms: Option<f64>) {
        self.frame_timings.set_frame(frame_number, cpu_ms, gpu_ms);
    }

    fn on_gpu_timings(
        &mut self,
        frame_number: u64,
        captured_at: Instant,
        passes: &[(String, f64)],
    ) {
        if let Some(graph) = &mut self.gpu_timing {
            graph.push_frame(frame_number, captured_at, passes);
        }
    }

    fn prepare(
        &mut self,
        render_device: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        window: Arc<Window>,
    ) -> anyhow::Result<()> {
        self.world
            .prepare(render_device, descriptors, window.clone())?;
        self.ui = Some(Egui::new(render_device, descriptors, window.clone())?);
        self.window = Some(window);

        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.world.resize(width, height);
    }

    fn render(
        &mut self,
        builder: &mut RenderGraphBuilder,
        context: RenderContext,
    ) -> anyhow::Result<()> {
        self.world.frame_model();
        let live = self.analyze.prepare(builder, context.extent)?;
        let ui_frame = if self.ui.as_ref().is_some_and(Egui::is_detached) {
            None
        } else {
            self.ui_frame()?
        };
        let renderer = self.world.world_renderer.as_mut().unwrap();
        let camera = &self.world.cameras[self.world.scene as usize];
        let hdr =
            renderer.render_hdr(builder, camera, context.extent.width, context.extent.height)?;
        renderer.post_process(builder, hdr, live)?;
        let samples_per_pixel = if renderer.render_mode() == RenderMode::PathTracing {
            let settings = renderer.path_tracing_settings();
            renderer
                .path_tracing_spp()
                .saturating_add(settings.samples_per_frame)
                .min(settings.target_spp)
        } else {
            0
        };
        self.analyze.capture(
            builder,
            hdr,
            live,
            SnapshotMetadata {
                camera: camera.view_data(),
                render_mode: renderer.render_mode(),
                samples_per_pixel,
                exposure: renderer.post_processing_settings().exposure,
            },
        )?;
        self.analyze.present(builder, context.output)?;
        if let (Some(ui), Some(frame)) = (&mut self.ui, ui_frame) {
            ui.paint(builder, context.output, frame)?;
        }
        self.world.finish_frame();
        Ok(())
    }
}
