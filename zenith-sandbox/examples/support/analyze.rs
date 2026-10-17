use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorIcon, Window};
use zenith::renderer::analyze::{Analyzer, ImageSource, SnapshotMetadata, SNAPSHOT_CAPACITY};
use zenith::rendergraph::{ImageId, RenderGraphBuilder};
use zenith::rhi::{vk, Texture};
use zenith::ui::egui;

pub struct AnalyzeUi {
    pub analyzer: Analyzer,
    viewport: ImageSource,
    compare: bool,
    left: ImageSource,
    right: ImageSource,
    split: f32,
    baseline: usize,
    candidate: usize,
    capture: bool,
    calculate: bool,
    message: Option<String>,
    ctrl: bool,
    pointer: Option<egui::Pos2>,
    dragging: bool,
}

impl Default for AnalyzeUi {
    fn default() -> Self {
        Self {
            analyzer: Analyzer::default(),
            viewport: ImageSource::Live,
            compare: false,
            left: ImageSource::Live,
            right: ImageSource::Live,
            split: 0.5,
            baseline: 0,
            candidate: 0,
            capture: false,
            calculate: false,
            message: None,
            ctrl: false,
            pointer: None,
            dragging: false,
        }
    }
}

impl AnalyzeUi {
    pub fn prepare(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        extent: vk::Extent2D,
    ) -> anyhow::Result<ImageId> {
        if let Err(error) = self.analyzer.poll_rmse() {
            self.message = Some(error.to_string());
        }
        if std::mem::take(&mut self.calculate) {
            self.message = self
                .analyzer
                .request_rmse(
                    builder.gpu(),
                    builder.descriptors(),
                    self.baseline,
                    self.candidate,
                )
                .err()
                .map(|error| error.to_string());
        }
        self.analyzer
            .live_target(builder, extent.width, extent.height)
    }

    pub fn capture(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        hdr: ImageId,
        display: ImageId,
        metadata: SnapshotMetadata,
    ) -> anyhow::Result<()> {
        if std::mem::take(&mut self.capture) {
            let slot = self.analyzer.capture(builder, hdr, display, metadata)?;
            self.candidate = slot;
            if self.analyzer.snapshot(1).is_none() {
                self.left = ImageSource::Snapshot(slot);
            }
            self.message = None;
        }
        Ok(())
    }

    pub fn present(
        &mut self,
        builder: &mut RenderGraphBuilder<'_>,
        output: ImageId,
    ) -> anyhow::Result<()> {
        let (left, right) = if self.comparing() {
            (self.left, Some(self.right))
        } else {
            (self.viewport, None)
        };
        self.analyzer
            .present(builder, output, left, right, self.split)
    }

    fn comparing(&self) -> bool {
        self.compare && self.analyzer.comparison_available(self.left, self.right)
    }

    pub fn camera_active(&self) -> bool {
        if self.comparing() {
            self.left == ImageSource::Live || self.right == ImageSource::Live
        } else {
            self.viewport == ImageSource::Live
        }
    }

    fn toggle_snapshot(&mut self, slot: usize) {
        if self.analyzer.snapshot(slot).is_none() {
            return;
        }
        let source = ImageSource::Snapshot(slot);
        self.viewport = if self.viewport == source && !self.compare {
            ImageSource::Live
        } else {
            source
        };
        self.compare = false;
    }

    pub fn shortcut(&mut self, event: &WindowEvent, keyboard_captured: bool) -> bool {
        match event {
            WindowEvent::ModifiersChanged(modifiers) => self.ctrl = modifiers.state().control_key(),
            WindowEvent::Focused(false) => {
                self.ctrl = false;
                self.dragging = false;
                self.pointer = None;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                return self.key_pressed(event.physical_key, event.repeat, keyboard_captured)
            }
            _ => {}
        }
        false
    }

    fn key_pressed(&mut self, key: PhysicalKey, repeat: bool, keyboard_captured: bool) -> bool {
        if !self.ctrl || repeat || keyboard_captured {
            return false;
        }
        let keys = [
            KeyCode::Digit0,
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        if let Some(slot) = keys.iter().position(|&code| key == PhysicalKey::Code(code)) {
            self.toggle_snapshot(slot);
            return true;
        }
        false
    }

    pub fn pointer_event(&mut self, event: &WindowEvent, window: &Window, captured: bool) -> bool {
        let rect = self.viewport_rect(window);
        let scale = window.scale_factor() as f32;
        let consumed = self.viewport_pointer_event(event, rect, scale, captured);
        if matches!(event, WindowEvent::CursorMoved { .. }) && self.comparing() && !captured {
            window.set_cursor(if self.dragging || self.over_divider(rect, scale) {
                CursorIcon::EwResize
            } else {
                CursorIcon::Default
            });
        }
        consumed
    }

    fn over_divider(&self, rect: Option<egui::Rect>, scale: f32) -> bool {
        match (rect, self.pointer) {
            (Some(rect), Some(pointer)) => {
                rect.contains(pointer)
                    && (pointer.x - rect.left() - self.split * rect.width()).abs() <= 12.0 * scale
            }
            _ => false,
        }
    }

    fn viewport_pointer_event(
        &mut self,
        event: &WindowEvent,
        rect: Option<egui::Rect>,
        scale: f32,
        captured: bool,
    ) -> bool {
        if !self.comparing() {
            self.dragging = false;
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let pointer = egui::pos2(position.x as f32, position.y as f32);
                self.pointer = Some(pointer);
                if self.dragging {
                    if let Some(rect) = rect {
                        self.split = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                    }
                    return true;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if *state == ElementState::Released && self.dragging {
                    self.dragging = false;
                    return true;
                }
                if *state == ElementState::Pressed
                    && !captured
                    && self.comparing()
                    && self.over_divider(rect, scale)
                {
                    self.dragging = true;
                    return true;
                }
            }
            WindowEvent::Focused(false) => self.dragging = false,
            _ => {}
        }
        false
    }

    fn viewport_rect(&self, window: &Window) -> Option<egui::Rect> {
        let image = self.analyzer.image(self.left)?;
        let extent = window.inner_size();
        Some(fit_image(
            egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(extent.width as f32, extent.height as f32),
            ),
            image,
        ))
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Capture snapshot").clicked() {
                self.capture = true;
            }
            if ui.button("Live view").clicked() {
                self.viewport = ImageSource::Live;
                self.compare = false;
            }
        });
        ui.small("Ctrl+0–9: toggle snapshot / live. Ten GPU slots; oldest is replaced.");
        ui.horizontal_wrapped(|ui| {
            for slot in 0..SNAPSHOT_CAPACITY {
                let snapshot = self.analyzer.snapshot(slot);
                let selected = !self.compare && self.viewport == ImageSource::Snapshot(slot);
                let response = ui.add_enabled(
                    snapshot.is_some(),
                    egui::Button::new(slot.to_string()).selected(selected),
                );
                if response.clicked() {
                    self.toggle_snapshot(slot);
                }
            }
        });
        ui.separator();
        if ui
            .add(
                egui::Button::new("Compare")
                    .selected(self.compare)
                    .frame(true)
                    .stroke(egui::Stroke::new(1.0, ui.visuals().text_color())),
            )
            .clicked()
        {
            self.compare = !self.compare;
            self.dragging = false;
            if self.compare {
                self.split = 0.5;
            }
        }
        if self.compare {
            source_selector(ui, "Left", &self.analyzer, &mut self.left);
            source_selector(ui, "Right", &self.analyzer, &mut self.right);
            ui.small("Drag the vertical divider in the main viewport.");
            if !self.comparing() {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "Comparison requires matching image dimensions.",
                );
            }
        }
        ui.separator();
        ui.label("RMSE · linear HDR RGB");
        snapshot_selector(ui, "Baseline", &self.analyzer, &mut self.baseline);
        snapshot_selector(ui, "Candidate", &self.analyzer, &mut self.candidate);
        let ready = self
            .analyzer
            .snapshot(self.baseline)
            .zip(self.analyzer.snapshot(self.candidate))
            .is_some_and(|(a, b)| a.extent() == b.extent());
        if ui
            .add_enabled(
                ready && !self.analyzer.rmse_pending() && !self.calculate,
                egui::Button::new("Calculate RMSE"),
            )
            .clicked()
        {
            self.calculate = true;
        }
        if self.analyzer.rmse_pending() || self.calculate {
            ui.label("Calculating…");
        }
        if let Some(result) = self
            .analyzer
            .rmse_result()
            .filter(|result| result.baseline == self.baseline && result.candidate == self.candidate)
        {
            ui.monospace(format!("RMSE: {:.8e}", result.value));
        }
        if !ready
            && self.analyzer.snapshot(self.baseline).is_some()
            && self.analyzer.snapshot(self.candidate).is_some()
        {
            ui.colored_label(
                egui::Color32::YELLOW,
                "RMSE requires matching image dimensions.",
            );
        }
        if let Some(message) = &self.message {
            ui.colored_label(egui::Color32::YELLOW, message);
        }
    }
}

fn label(source: ImageSource) -> String {
    match source {
        ImageSource::Live => "Live".into(),
        ImageSource::Snapshot(slot) => format!("Snapshot {slot}"),
    }
}

fn source_selector(ui: &mut egui::Ui, title: &str, analyzer: &Analyzer, source: &mut ImageSource) {
    egui::ComboBox::from_label(title)
        .selected_text(label(*source))
        .show_ui(ui, |ui| {
            ui.selectable_value(source, ImageSource::Live, "Live");
            for slot in 0..SNAPSHOT_CAPACITY {
                if analyzer.snapshot(slot).is_some() {
                    ui.selectable_value(
                        source,
                        ImageSource::Snapshot(slot),
                        format!("Snapshot {slot}"),
                    );
                }
            }
        });
}

fn snapshot_selector(ui: &mut egui::Ui, title: &str, analyzer: &Analyzer, slot: &mut usize) {
    egui::ComboBox::from_label(title)
        .selected_text(if analyzer.snapshot(*slot).is_some() {
            format!("Snapshot {slot}")
        } else {
            "Empty".into()
        })
        .show_ui(ui, |ui| {
            for option in 0..SNAPSHOT_CAPACITY {
                if analyzer.snapshot(option).is_some() {
                    ui.selectable_value(slot, option, format!("Snapshot {option}"));
                }
            }
        });
}

fn fit_image(area: egui::Rect, image: &Texture) -> egui::Rect {
    let extent = image.desc().extent;
    let size = egui::vec2(extent.width as f32, extent.height as f32);
    let scale = (area.width() / size.x).min(area.height() / size.y);
    egui::Rect::from_center_size(area.center(), size * scale)
}

#[cfg(test)]
#[path = "analyze_tests.rs"]
mod tests;
