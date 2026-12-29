use crate::{Color, Point, Range};

pub const W: f64 = 380.;
pub const H: f64 = 248.;
pub const GAP: f64 = 12.;
pub const BACKGROUND: Color = [12, 17, 26];
pub const PANEL: Color = [23, 32, 46];
pub const RULE: Color = [50, 65, 83];
pub const INK: Color = [231, 239, 248];
pub const MUTED: Color = [157, 177, 199];
pub const MINT: Color = [82, 220, 186];
pub const BLUE: Color = [109, 170, 255];
pub const GOLD: Color = [253, 191, 100];
pub const CORAL: Color = [245, 126, 116];
pub const COLORS: [Color; 6] = [MINT, GOLD, BLUE, CORAL, [190, 155, 255], [137, 211, 245]];

pub fn mix(a: Color, b: Color, t: f64) -> Color {
    std::array::from_fn(|i| (a[i] as f64 * (1. - t) + b[i] as f64 * t).round() as u8)
}

pub fn ramp(t: f64) -> Color {
    let stops = [
        [85, 82, 162],
        [49, 118, 182],
        [21, 160, 156],
        [113, 203, 133],
        [255, 221, 98],
    ];
    let x = t.clamp(0., 1.) * 4.;
    let index = (x as usize).min(3);
    mix(stops[index], stops[index + 1], x - index as f64)
}

pub fn number(x: f64) -> String {
    if x == 0. {
        return "0".into();
    }
    if !(0.001..10000.).contains(&x.abs()) {
        return format!("{x:.2e}");
    }
    let decimals = (3. - x.abs().log10().floor()).clamp(0., 5.) as usize;
    let text = format!("{x:.decimals$}");
    if decimals > 0 {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

fn columns(c: char) -> usize {
    if c.len_utf8() > 2 || matches!(c, 'W' | 'M' | '@') {
        2
    } else {
        1
    }
}

pub fn text_width(text: &str) -> usize {
    text.chars().map(columns).sum()
}

pub fn fit(text: &str, limit: usize) -> String {
    if text_width(text) <= limit {
        text.into()
    } else {
        let mut width = columns('…');
        text.chars()
            .take_while(|&c| {
                width += columns(c);
                width <= limit
            })
            .chain(['…'])
            .collect()
    }
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub enum Mark {
    Rect(Point, Point, Color),
    Circle(Point, f64, Color),
    Line(Vec<Point>, f64, Color),
    Polygon(Vec<Point>, Color),
    Text(Point, String, f64, Color, Align),
}

#[derive(Default)]
pub struct Canvas(pub Vec<Mark>);

impl Canvas {
    pub fn rect(&mut self, min: Point, max: Point, color: Color) {
        self.0.push(Mark::Rect(min, max, color));
    }

    pub fn dot(&mut self, center: Point, radius: f64, color: Color) {
        self.0.push(Mark::Circle(center, radius, color));
    }

    pub fn line(&mut self, from: Point, to: Point, color: Color) {
        self.path(vec![from, to], 1., color);
    }

    pub fn path(&mut self, mut points: Vec<Point>, width: f64, color: Color) {
        points.dedup();
        match points.as_slice() {
            [] => {}
            [p] => self.dot(*p, width, color),
            _ => self.0.push(Mark::Line(points, width, color)),
        }
    }

    pub fn fill(&mut self, points: Vec<Point>, color: Color) {
        self.0.push(Mark::Polygon(points, color));
    }

    pub fn text(
        &mut self,
        point: Point,
        text: impl Into<String>,
        size: f64,
        color: Color,
        align: Align,
    ) {
        let text = text.into();
        if !text.is_empty() {
            self.0.push(Mark::Text(point, text, size, color, align));
        }
    }

    pub fn label(&mut self, point: Point, text: impl Into<String>, align: Align) {
        self.text(point, text, 11., MUTED, align);
    }

    pub fn tick_range(&mut self, axis: &str, domain: Range, top: &mut f64) -> Range {
        let span = domain.1 - domain.0;
        if span > 0. && domain.0.abs() > span * 100. {
            let mut origin = domain.0.to_string();
            if origin.len() > 22 {
                origin = format!("{:e}", domain.0);
            }
            self.label(
                [18., *top - 2.],
                format!("{axis} = {origin} + tick"),
                Align::Left,
            );
            *top += 20.;
            Range(0., span)
        } else {
            domain
        }
    }

    pub fn arrow(&mut self, from: Point, to: Point, width: f64, color: Color) {
        let dx = to[0] - from[0];
        let dy = to[1] - from[1];
        let len = dx.hypot(dy);
        if len < 1. {
            self.dot(from, width, color);
            return;
        }
        let scale = (4.5 * width / len).min(0.48);
        let [u, v] = [dx * scale, dy * scale];
        let [x, y] = [to[0] - u, to[1] - v];
        self.path(vec![from, [x, y]], width, color);
        self.fill(
            vec![to, [x - 0.5 * v, y + 0.5 * u], [x + 0.5 * v, y - 0.5 * u]],
            color,
        );
    }

    pub fn gradient(&mut self, min: Point, max: Point, range: Range) {
        if range.0 == range.1 {
            self.rect(min, max, ramp(0.5));
            return;
        }
        let x = Range(min[0], max[0]);
        for i in 0..96 {
            let left = x.lerp(i as f64 / 96.);
            let right = (x.lerp((i + 1) as f64 / 96.) + 1.).min(max[0]);
            self.rect([left, min[1]], [right, max[1]], ramp(i as f64 / 95.));
        }
    }

    pub fn legend(&mut self, range: Range) {
        self.gradient([W / 2. - 96., H - 24.], [W / 2. + 96., H - 16.], range);
        self.label([W / 2. - 103., H - 20.], number(range.0), Align::Right);
        self.label([W / 2. + 103., H - 20.], number(range.1), Align::Left);
    }
}
