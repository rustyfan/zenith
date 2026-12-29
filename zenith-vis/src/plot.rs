use super::*;

pub(super) enum Layer {
    Line(Vec<Point>),
    Scatter(Vec<Point>),
    Bars(Range, Vec<f64>),
    Events(Vec<(f64, String)>),
}

pub(super) struct Plot {
    x: Range,
    y: Option<Range>,
    layers: Vec<(String, Layer)>,
}

impl View {
    pub(super) fn plot(title: &str, detail: String, layer: Layer) -> Result<Self> {
        let (x, y) = match &layer {
            Layer::Line(points) | Layer::Scatter(points) => (
                Range::of(points.iter().map(|p| p[0]))?,
                Some(Range::of(points.iter().map(|p| p[1]))?),
            ),
            Layer::Bars(x, heights) => (*x, Some(Range::of(heights.iter().copied().chain([0.]))?)),
            Layer::Events(events) => (Range::of(events.iter().map(|(t, _)| *t))?, None),
        };
        let plot = Plot {
            x,
            y,
            layers: vec![(title.into(), layer)],
        };
        Ok(plot.view(title.into(), detail))
    }
}

const X: Range = Range(64., W - 28.);

fn counts(max: f64) -> (Range, usize) {
    let base = 10_f64.powf((max / 4.).log10().floor()).max(1.);
    let step = [1., 2., 5., 10.]
        .into_iter()
        .map(|n| n * base)
        .find(|step| step * 6. >= max)
        .unwrap();
    let n = (max / step).ceil() as usize;
    (Range(0., n as f64 * step), n)
}

impl Plot {
    pub(super) fn overlay(mut self, other: Self, title: String) -> Result<View> {
        let union = |a: Range, b: Range| Range::of([a.0, a.1, b.0, b.1]);
        self.x = union(self.x, other.x)?;
        self.y = match (self.y, other.y) {
            (Some(a), Some(b)) => Some(union(a, b)?),
            (a, b) => a.or(b),
        };
        self.layers.extend(other.layers);
        let detail = format!("{} layers", self.layers.len());
        Ok(self.view(title, detail))
    }
    pub(super) fn rename(&mut self, title: &str) {
        if let [(name, _)] = self.layers.as_mut_slice() {
            *name = title.to_owned();
        }
    }

    fn x(&self, value: f64) -> f64 {
        X.lerp(self.x.unit(value))
    }

    fn legend(&self, c: &mut Canvas) -> f64 {
        let mut top = 52.;
        if self.layers.len() > 1 {
            for (i, (name, _)) in self.layers.iter().enumerate() {
                let left = 22. + (i % 3) as f64 * 119.;
                let cy = 46. + (i / 3) as f64 * 19.;
                c.dot([left, cy], 3., COLORS[i % COLORS.len()]);
                c.label([left + 9., cy], fit(name, 14), Align::Left);
            }
            top += 19. * self.layers.len().div_ceil(3) as f64;
        }
        top
    }

    fn event_labels(&self, labels: &mut Canvas, top: &mut f64) -> Vec<(f64, f64, Color)> {
        let mut lanes = Vec::new();
        let mut markers = Vec::new();
        for (i, (_, layer)) in self.layers.iter().enumerate() {
            if let Layer::Events(events) = layer {
                let color = COLORS[i % COLORS.len()];
                for (t, label) in events {
                    let px = self.x(*t);
                    let text = fit(label, 16);
                    let width = text_width(&text) as f64 * 7. + 12.;
                    let left = (px - width / 2.).clamp(8., W - 8. - width);
                    let row = lanes.iter().position(|end| left > *end).unwrap_or_else(|| {
                        lanes.push(0.);
                        lanes.len() - 1
                    });
                    lanes[row] = left + width + 3.;
                    let cy = *top + row as f64 * 22. + if self.y.is_none() { 27. } else { 0. };
                    labels.rect([left, cy - 9.], [left + width, cy + 9.], color);
                    labels.text(
                        [left + width / 2., cy],
                        text,
                        11.,
                        BACKGROUND,
                        Align::Center,
                    );
                    markers.push((px, cy + 9., color));
                }
            }
        }
        *top += lanes.len() as f64 * 22.;
        markers
    }

    fn view(self, title: String, detail: String) -> View {
        let mut c = Canvas::default();
        let mut top = self.legend(&mut c);
        let x_ticks = c.tick_range("x", self.x, &mut top);
        let mut y_range = self.y;
        let mut steps = 4;
        if let Some(range) = self.y
            && self
                .layers
                .iter()
                .all(|(_, l)| matches!(l, Layer::Bars(..) | Layer::Events(..)))
        {
            let (extent, n) = counts(range.1);
            y_range = Some(extent);
            steps = n;
        }
        let y_ticks = y_range.map(|range| c.tick_range("y", range, &mut top));
        let mut labels = Canvas::default();
        let markers = self.event_labels(&mut labels, &mut top);
        let height = H + (top - 93.).max(0.);
        let vertical = Range(height - 40., top);
        let mid = vertical.lerp(0.5);
        if let Some(range) = y_ticks {
            for (t, label) in range.ticks(steps) {
                let py = vertical.lerp(t);
                c.line([X.0, py], [X.1, py], RULE);
                c.label([X.0 - 9., py], label, Align::Right);
            }
        } else {
            c.path(vec![[X.0, mid], [X.1, mid]], 2., RULE);
        }
        for (t, label) in x_ticks.ticks(4) {
            let px = X.lerp(t);
            c.line(
                [px, if self.y.is_some() { top } else { mid }],
                [px, vertical.0],
                RULE,
            );
            c.label([px, vertical.0 + 20.], label, Align::Center);
        }
        self.draw_data(&mut c, vertical, y_range);
        for (px, from, color) in markers {
            let base = if self.y.is_none() { mid } else { vertical.0 };
            c.line([px, from], [px, base], color);
            c.dot([px, base], 3.5, color);
        }
        c.0.extend(labels.0);
        View {
            title,
            detail,
            size: [W, height],
            body: Body::Plot(self, c),
        }
    }

    fn draw_data(&self, c: &mut Canvas, vertical: Range, y_range: Option<Range>) {
        let x = |v| self.x(v);
        let y = |v| vertical.lerp(y_range.map_or(0.5, |range| range.unit(v)));
        let project = |[a, b]: Point| [x(a), y(b)];
        for (i, (_, layer)) in self.layers.iter().enumerate() {
            let color = COLORS[i % COLORS.len()];
            match layer {
                Layer::Line(points) if points.len() > 1 => {
                    c.path(points.iter().copied().map(project).collect(), 2.2, color);
                }
                Layer::Line(points) | Layer::Scatter(points) => {
                    for &p in points {
                        c.dot(project(p), 3.1, color);
                    }
                }
                Layer::Bars(range, heights) => {
                    let width = (x(range.1) - x(range.0)) / heights.len() as f64;
                    let gap = (width * 0.12).min(2.);
                    for (j, h) in heights.iter().enumerate() {
                        let left = x(range.0) + width * j as f64;
                        c.rect(
                            [left + gap / 2., y(*h)],
                            [left + width - gap / 2., y(0.)],
                            color,
                        );
                    }
                }
                Layer::Events(_) => {}
            }
        }
    }
}
