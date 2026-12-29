mod support;
#[cfg(test)]
#[path = "support/window_tests.rs"]
mod tests;

use anyhow::{Context, Result};
use std::{f64::consts::TAU, sync::Arc};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event::WindowEvent,
    window::Window,
};
use zenith::{
    App, Args, RenderContext, RenderableApp,
    rendergraph::{Access, RenderGraphBuilder},
    rhi::{Descriptors, Gpu},
    ui::Egui,
};
use zenith_vis::{Grid, View, distribution, function, matrix, relationship, scalar, vector};

fn wave(phase: f64) -> Result<[View; 6]> {
    let amplitude = |x: f64, y: f64| {
        let r = x.hypot(y);
        (0.6 * r - phase).cos() / (1. + 0.04 * r)
    };
    let field: Vec<_> = (0..41 * 23)
        .map(|i| amplitude((i % 41) as f64 - 20., (i / 41) as f64 - 11.))
        .collect();
    let grid = Grid::new(41, &field)?;
    let slice: Vec<_> = (-80..=80)
        .map(|i| {
            let x = i as f64 / 4.;
            [x, amplitude(x, 0.)]
        })
        .collect();

    Ok([
        vector::arrow([phase.cos(), phase.sin()])?.title("Phase"),
        function::curve(&slice)?
            .title("Wave")
            .overlay(relationship::scatter(&[[0., amplitude(0., 0.)]])?.title("Origin"))?
            .title("Cross section (y = 0)"),
        distribution::histogram(&field, 20)?.title("Amplitude"),
        matrix::heatmap(grid)?,
        scalar::contours(grid, &[-0.75, -0.5, -0.25, 0., 0.25, 0.5, 0.75])?,
        function::surface(grid)?,
    ])
}

struct Dashboard {
    gallery: [View; 24],
    live: [View; 6],
    show_gallery: bool,
    paused: bool,
    phase: f64,
    hz: f64,
}

impl Dashboard {
    fn new() -> Result<Self> {
        Ok(Self {
            gallery: support::views()?,
            live: wave(0.)?,
            show_gallery: false,
            paused: false,
            phase: 0.,
            hz: 0.25,
        })
    }

    fn advance(&mut self, delta: f64) -> Result<()> {
        if !self.show_gallery && !self.paused {
            self.phase = (self.phase + TAU * self.hz * delta).rem_euclid(TAU);
            self.live = wave(self.phase)?;
        }
        Ok(())
    }

    fn show(&mut self, root: &mut egui::Ui) {
        let panel = egui::Frame::NONE
            .fill(egui::Color32::from_rgb(12, 17, 26))
            .inner_margin(16);
        egui::CentralPanel::default().frame(panel).show(root, |ui| {
            *ui.visuals_mut() = egui::Visuals::dark();
            ui.visuals_mut().override_text_color = Some(egui::Color32::from_rgb(225, 235, 245));
            ui.spacing_mut().item_spacing = egui::vec2(12., 12.);
            ui.spacing_mut().button_padding = egui::vec2(10., 6.);
            ui.spacing_mut().interact_size.y = 27.;
            ui.horizontal_wrapped(|ui| {
                ui.heading(egui::RichText::new("Zenith Vis").strong());
                ui.selectable_value(&mut self.show_gallery, false, "Live wave");
                ui.selectable_value(&mut self.show_gallery, true, "Gallery (24)");
                if !self.show_gallery {
                    if ui.available_size_before_wrap().x < 300. {
                        ui.end_row();
                    } else {
                        ui.separator();
                    }
                    let action = if self.paused { "Resume" } else { "Pause" };
                    if ui
                        .add_sized([76., 26.], egui::Button::new(action))
                        .clicked()
                    {
                        self.paused = !self.paused;
                    }
                    ui.add(egui::Slider::new(&mut self.hz, 0.05..=1.).suffix(" Hz"));
                }
            });
            let views: &[View] = if self.show_gallery {
                &self.gallery
            } else {
                &self.live
            };
            egui::ScrollArea::vertical()
                .id_salt(self.show_gallery)
                .show(ui, |ui| {
                    let max_columns = if self.show_gallery { 4 } else { 3 };
                    let columns = ((ui.available_width() / 310.) as usize).clamp(1, max_columns);
                    for row in views.chunks(columns) {
                        ui.columns(columns, |cells| {
                            for (cell, view) in cells.iter_mut().zip(row) {
                                cell.add(view);
                            }
                        });
                    }
                });
        });
    }
}

struct Demo {
    ui: Option<Egui>,
    dashboard: Dashboard,
    delta: f64,
}

impl App for Demo {
    fn new(_: &Args) -> Result<Self> {
        Ok(Self {
            ui: None,
            dashboard: Dashboard::new()?,
            delta: 0.,
        })
    }

    fn on_window_event(&mut self, event: &WindowEvent, _: &Window) {
        if let Some(ui) = &mut self.ui {
            ui.on_window_event(event);
        }
    }

    fn tick(&mut self, delta: f32) {
        self.delta = f64::from(delta);
    }
}

impl RenderableApp for Demo {
    fn prepare(
        &mut self,
        gpu: &Arc<Gpu>,
        descriptors: &Arc<Descriptors>,
        window: Arc<Window>,
    ) -> Result<()> {
        window.set_title("Zenith Vis");
        window.set_min_inner_size(Some(LogicalSize::new(320., 240.)));
        if let Some(monitor) = window.current_monitor() {
            let scale = monitor.scale_factor();
            let screen = monitor.size();
            let size = LogicalSize::new(1216., 640.).to_physical::<u32>(scale);
            let w = size.width.min(screen.width * 9 / 10);
            let h = size.height.min(screen.height * 9 / 10);
            let origin = monitor.position();
            let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
            window.set_outer_position(PhysicalPosition::new(
                origin.x + ((screen.width - w) / 2) as i32,
                origin.y + ((screen.height - h) / 2) as i32,
            ));
        }
        self.ui = Some(Egui::new(gpu, descriptors, window)?);
        Ok(())
    }

    fn render(&mut self, builder: &mut RenderGraphBuilder<'_>, ctx: RenderContext) -> Result<()> {
        let output = ctx.output;
        builder.pass(
            "clear",
            vec![output.write(Access::COPY_WRITE)],
            move |ctx| {
                ctx.commands
                    .clear_color(&ctx.image(output)?, [0., 0., 0., 1.])
            },
        )?;
        self.dashboard.advance(self.delta)?;
        let gui = self.ui.as_mut().context("window has not been prepared")?;
        let frame = gui.run(|root| self.dashboard.show(root));
        gui.paint(builder, output, frame)
    }
}

fn main() -> Result<()> {
    zenith::launch::<Demo>()
}
