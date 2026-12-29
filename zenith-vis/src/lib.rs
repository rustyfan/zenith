mod canvas;
mod plot;
mod svg;
#[cfg(test)]
mod tests;
#[cfg(feature = "egui")]
mod widget;

pub mod dependency;
pub mod distribution;
pub mod function;
pub mod hierarchy;
pub mod matrix;
pub mod relationship;
pub mod scalar;
pub mod time_series;
pub mod vector;

use anyhow::{Result, ensure};
use canvas::*;
use plot::{Layer, Plot};

pub type Point = [f64; 2];
pub type Color = [u8; 3];

#[derive(Clone, Copy)]
pub struct Grid<'a, T = f64> {
    width: usize,
    values: &'a [T],
}

impl<'a, T> Grid<'a, T> {
    pub fn new(width: usize, values: &'a [T]) -> Result<Self> {
        ensure!(
            width > 0 && !values.is_empty() && values.len().is_multiple_of(width),
            "expected non-empty row-major grid, got {} values and width {width}",
            values.len()
        );
        Ok(Self { width, values })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.values.len() / self.width
    }

    fn at(&self, col: usize, row: usize) -> &T {
        &self.values[row * self.width + col]
    }

    fn project(&self, [x, y]: Point) -> Point {
        // Field samples are spaced one unit apart, with (0, 0) at the lower left.
        let step = ((W - 40.) / self.width() as f64).min((H - 80.) / self.height() as f64);
        [
            W / 2. + (x - (self.width() - 1) as f64 / 2.) * step,
            H / 2. + 2. - (y - (self.height() - 1) as f64 / 2.) * step,
        ]
    }

    fn field(&self, title: &str, detail: String, canvas: Canvas, scale: Option<Range>) -> View {
        View {
            title: title.into(),
            detail,
            size: [W, H],
            body: Body::Field([self.width(), self.height()], scale, canvas),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Range(f64, f64);

impl Range {
    fn of(samples: impl IntoIterator<Item = f64>) -> Result<Self> {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for value in samples {
            ensure!(value.is_finite(), "expected finite samples");
            min = min.min(value);
            max = max.max(value);
        }
        ensure!(min <= max, "expected at least one sample");
        ensure!((max - min).is_finite(), "sample range too large");
        Ok(Self(min, max))
    }

    fn unit(self, value: f64) -> f64 {
        if self.0 == self.1 {
            0.5
        } else {
            ((value - self.0) / (self.1 - self.0)).clamp(0.0, 1.0)
        }
    }

    fn lerp(self, t: f64) -> f64 {
        if t == 1. {
            self.1
        } else {
            self.0 + t * (self.1 - self.0)
        }
    }

    fn ticks(self, steps: usize) -> impl Iterator<Item = (f64, String)> {
        let n = if self.0 == self.1 { 0 } else { steps };
        (0..=n).map(move |i| {
            let t = if n == 0 { 0.5 } else { i as f64 / n as f64 };
            (t, number(self.lerp(t)))
        })
    }
}

#[must_use]
pub struct View {
    title: String,
    detail: String,
    size: Point,
    body: Body,
}

enum Body {
    Drawing(Canvas),
    Plot(Plot, Canvas),
    Field([usize; 2], Option<Range>, Canvas),
    Grid(Vec<(Point, View)>),
}

impl View {
    fn drawing(title: &str, detail: impl Into<String>, canvas: Canvas) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            size: [W, H],
            body: Body::Drawing(canvas),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        let title = title.into();
        match &mut self.body {
            Body::Plot(plot, _) => plot.rename(&title),
            Body::Grid(_) => self.size[1] += header(&title) - header(&self.title),
            Body::Drawing(_) | Body::Field(..) => {}
        }
        self.title = title;
        self
    }

    pub fn size(&self) -> Point {
        self.size
    }

    pub fn overlay(self, other: Self) -> Result<Self> {
        match (self.body, other.body) {
            (Body::Plot(a, _), Body::Plot(b, _)) => a.overlay(b, self.title),
            (Body::Field(size, a, mut layers), Body::Field(other_size, b, layer)) => {
                ensure!(
                    size == other_size,
                    "field grids differ: {size:?} and {other_size:?}"
                );
                ensure!(
                    a.is_none() || b.is_none() || a == b,
                    "contour color ranges differ"
                );
                layers.0.extend(layer.0);
                Ok(Self {
                    title: format!("{} + {}", self.title, other.title),
                    detail: format!("{} × {}", size[0], size[1]),
                    size: self.size,
                    body: Body::Field(size, a.or(b), layers),
                })
            }
            _ => anyhow::bail!(
                "overlay requires Cartesian plots or matching fields, use View::grid for other views"
            ),
        }
    }

    pub fn grid(columns: usize, views: impl IntoIterator<Item = View>) -> Result<Self> {
        let views: Vec<_> = views.into_iter().collect();
        ensure!(
            columns > 0 && !views.is_empty(),
            "grid needs columns and views"
        );
        let columns = columns.min(views.len());
        let mut widths = vec![0.0_f64; columns];
        let mut heights = vec![0.0_f64; views.len().div_ceil(columns)];
        for (i, view) in views.iter().enumerate() {
            widths[i % columns] = widths[i % columns].max(view.size[0]);
            heights[i / columns] = heights[i / columns].max(view.size[1]);
        }
        let offsets = |lengths: &mut [f64]| {
            let mut offset = 0.0;
            for len in lengths {
                let next = offset + *len + GAP;
                *len = offset;
                offset = next;
            }
            offset - GAP
        };
        let size = [offsets(&mut widths), offsets(&mut heights)];
        let cells = views
            .into_iter()
            .enumerate()
            .map(|(i, view)| ([widths[i % columns], heights[i / columns]], view))
            .collect();
        Ok(Self {
            title: String::new(),
            detail: String::new(),
            size,
            body: Body::Grid(cells),
        })
    }

    fn paint(&self, at: Point, emit: &mut impl FnMut(Point, &Mark)) {
        if let Body::Grid(cells) = &self.body {
            let offset = header(&self.title);
            if offset > 0. {
                emit(
                    at,
                    &Mark::Text(
                        [16., offset / 2.],
                        fit(&self.title, (self.size[0] / 13.) as usize),
                        21.,
                        INK,
                        Align::Left,
                    ),
                );
            }
            for ([x, y], view) in cells {
                view.paint([at[0] + x, at[1] + offset + y], emit);
            }
            return;
        }
        let mut frame = Canvas::default();
        let [w, h] = self.size;
        frame.rect([0., 0.], [w, h], PANEL);
        let detail = fit(&self.detail, 21);
        let title_length = ((w - 50.0 - text_width(&detail) as f64 * 7.0) / 9.0) as usize;
        frame.text(
            [18., 23.],
            fit(&self.title, title_length),
            16.,
            INK,
            Align::Left,
        );
        frame.text([w - 18., 23.], detail, 11., MUTED, Align::Right);
        if let Body::Field(_, Some(scale), _) = &self.body {
            frame.legend(*scale);
        }
        for mark in &frame.0 {
            emit(at, mark);
        }
        let canvas = match &self.body {
            Body::Drawing(c) | Body::Plot(_, c) | Body::Field(_, _, c) => c,
            Body::Grid(_) => unreachable!(),
        };
        for mark in &canvas.0 {
            emit(at, mark);
        }
    }
}

fn header(title: &str) -> f64 {
    if title.is_empty() { 0. } else { 56. }
}
