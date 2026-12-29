use super::*;
use std::ops::RangeInclusive;

pub fn value(value: f64, unit: &str) -> Result<View> {
    ensure!(value.is_finite(), "expected a finite scalar");
    let mut c = Canvas::default();
    let text = value.to_string();
    let text = if text.len() <= 10 {
        text
    } else {
        format!("{value:.5e}")
    };
    let size = (460. / text.len() as f64).min(55.);
    c.text([W / 2., 123.], text, size, INK, Align::Center);
    c.text([W / 2., 176.], fit(unit, 30), 15., MINT, Align::Center);
    Ok(View::drawing("Value", "", c))
}

fn color_range(domain: RangeInclusive<f64>, value: f64) -> Result<Range> {
    let (lo, hi) = domain.into_inner();
    ensure!(
        lo <= hi && value.is_finite(),
        "expected a finite scalar and increasing color range"
    );
    Range::of([lo, hi])
}

pub fn color(value: f64, domain: RangeInclusive<f64>) -> Result<Color> {
    Ok(ramp(color_range(domain, value)?.unit(value)))
}

pub fn color_map(value: f64, domain: RangeInclusive<f64>) -> Result<View> {
    let range = color_range(domain, value)?;
    let mut c = Canvas::default();
    let w = W - 72.;
    c.gradient([36., 126.], [W - 36., 151.], range);
    for (t, label) in range.ticks(4) {
        let x = 36. + w * t;
        c.line([x, 156.], [x, 162.], MUTED);
        c.label([x, 176.], label, Align::Center);
    }
    let t = range.unit(value);
    let x = 36. + w * t;
    c.fill(vec![[x - 6., 111.], [x + 6., 111.], [x, 121.]], INK);
    c.text(
        [x.clamp(66., W - 66.), 87.],
        number(value),
        18.,
        INK,
        Align::Center,
    );
    let [r, g, b] = ramp(t);
    Ok(View::drawing(
        "Color map",
        format!("sRGB  #{r:02X}{g:02X}{b:02X}"),
        c,
    ))
}

fn segments(grid: Grid<'_>, level: f64, mut emit: impl FnMut(Point, Point)) {
    for row in 0..grid.height() - 1 {
        for col in 0..grid.width() - 1 {
            let cells = [
                (col, row),
                (col + 1, row),
                (col + 1, row + 1),
                (col, row + 1),
            ];
            let values = cells.map(|(i, j)| *grid.at(i, j));
            let mut cuts = [[0.; 2]; 4];
            let mut count = 0;
            for i in 0..4 {
                let j = (i + 1) % 4;
                if (values[i] >= level) == (values[j] >= level) {
                    continue;
                }
                let t = (level - values[i]) / (values[j] - values[i]);
                let (x, y) = cells[i];
                let (u, v) = cells[j];
                cuts[count] = [
                    Range(x as f64, u as f64).lerp(t),
                    Range(y as f64, v as f64).lerp(t),
                ];
                count += 1;
            }
            if count == 2 && cuts[0] != cuts[1] {
                emit(cuts[0], cuts[1]);
            } else if count == 4 {
                // The bilinear saddle decides which opposite corners are connected.
                let d = values.map(|v| v - level);
                let scale = d.iter().map(|v| v.abs()).fold(0., f64::max);
                let [a, b, c, d] = d.map(|v| v / scale);
                let (j, k, l) = if a * c > b * d {
                    (1, 2, 3)
                } else if a * c < b * d {
                    (3, 1, 2)
                } else {
                    (2, 1, 3)
                };
                emit(cuts[0], cuts[j]);
                emit(cuts[k], cuts[l]);
            }
        }
    }
}

pub fn contours(grid: Grid<'_>, levels: &[f64]) -> Result<View> {
    ensure!(
        grid.width() >= 2 && grid.height() >= 2,
        "contours require at least 2 × 2 samples"
    );
    Range::of(grid.values.iter().copied())?;
    let scale = Range::of(levels.iter().copied())?;
    let mut c = Canvas::default();
    for &level in levels {
        let color = ramp(scale.unit(level));
        segments(grid, level, |a, b| {
            c.path(vec![grid.project(a), grid.project(b)], 1.65, color)
        });
    }
    let detail = if c.0.is_empty() {
        "no crossings".into()
    } else {
        format!("{} levels", levels.len())
    };
    Ok(grid.field("Contours", detail, c, Some(scale)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_clamps_and_constant_values_use_the_middle() -> Result<()> {
        assert_eq!(color(1., 2.0..=4.)?, ramp(0.));
        assert_eq!(color(3., 2.0..=4.)?, ramp(0.5));
        assert_eq!(color(5., 2.0..=4.)?, ramp(1.));
        assert_eq!(color(2., 2.0..=2.)?, ramp(0.5));
        assert!(color(2., RangeInclusive::new(3., 1.)).is_err());
        Ok(())
    }

    #[test]
    fn marching_squares_interpolates_edges_and_resolves_saddles() -> Result<()> {
        let cuts = |values: &[f64]| -> Result<Vec<[Point; 2]>> {
            let mut lines = Vec::new();
            segments(Grid::new(2, values)?, 0., |a, b| lines.push([a, b]));
            Ok(lines)
        };
        assert_eq!(cuts(&[-1., 3., -1., 3.])?, [[[0.25, 0.], [0.25, 1.]]]);
        assert_eq!(
            cuts(&[1., -1., -1., 1.])?,
            [[[0.5, 0.], [0.5, 1.]], [[1., 0.5], [0., 0.5]]]
        );
        assert_eq!(cuts(&[3., -1., -1., 3.])?[0], [[0.75, 0.], [1., 0.25]]);
        assert_eq!(cuts(&[1., -3., -3., 1.])?[0], [[0.25, 0.], [0., 0.25]]);
        assert!(cuts(&[0.; 4])?.is_empty());
        Ok(())
    }
}
