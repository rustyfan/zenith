use super::*;
use egui::{Align2, Color32, FontId, Rect, Response, Sense, Shape, Stroke, Ui, Widget, vec2};

impl View {
    pub fn show(&self, ui: &mut Ui) -> Response {
        let mut scale = (ui.available_width() / self.size[0] as f32).max(0.);
        if !ui.layout().horizontal_justify() || !scale.is_finite() {
            scale = scale.min(1.);
        }
        let size = vec2(self.size[0] as f32, self.size[1] as f32) * scale;
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if scale == 0. || !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter_at(rect);
        let rgb = |[r, g, b]: Color| Color32::from_rgb(r, g, b);
        painter.rect_filled(rect, 0., rgb(BACKGROUND));
        self.paint([0., 0.], &mut |[dx, dy], mark| {
            let at = |[x, y]: Point| rect.min + vec2((x + dx) as f32, (y + dy) as f32) * scale;
            match mark {
                Mark::Rect(min, max, c) => {
                    painter.rect_filled(Rect::from_min_max(at(*min), at(*max)), 0., rgb(*c));
                }
                Mark::Circle(p, radius, c) => {
                    painter.circle_filled(at(*p), *radius as f32 * scale, rgb(*c));
                }
                Mark::Line(points, width, c) => {
                    painter.add(Shape::line(
                        points.iter().copied().map(at).collect(),
                        Stroke::new(*width as f32 * scale, rgb(*c)),
                    ));
                }
                Mark::Polygon(points, c) => {
                    // Feathering an almost edge-on face creates arbitrarily long miter joins.
                    let mut mesh = egui::Mesh::default();
                    for &point in points {
                        mesh.colored_vertex(at(point), rgb(*c));
                    }
                    for i in 2..points.len() as u32 {
                        mesh.add_triangle(0, i - 1, i);
                    }
                    painter.add(Shape::mesh(mesh));
                }
                Mark::Text(p, text, size, c, align) => {
                    let anchor = match align {
                        Align::Left => Align2::LEFT_CENTER,
                        Align::Center => Align2::CENTER_CENTER,
                        Align::Right => Align2::RIGHT_CENTER,
                    };
                    painter.text(
                        at(*p),
                        anchor,
                        text,
                        FontId::proportional(*size as f32 * scale),
                        rgb(*c),
                    );
                }
            }
        });
        response
    }
}

impl Widget for &View {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui)
    }
}

impl Widget for View {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui)
    }
}
