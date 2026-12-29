use super::*;

fn magnitudes(grid: Grid<'_, Point>) -> Result<Range> {
    Range::of(grid.values.iter().map(|[x, y]| x.hypot(*y)))
}

pub fn arrow([x, y]: Point) -> Result<View> {
    let magnitude = x.hypot(y);
    ensure!(magnitude.is_finite(), "expected a finite vector magnitude");
    let mut c = Canvas::default();
    let center = [W / 2., 130.];
    c.line([center[0] - 108., 130.], [center[0] + 108., 130.], RULE);
    c.line([center[0], 48.], [center[0], 212.], RULE);
    if magnitude > 0. {
        let tip = [
            center[0] + x / magnitude * 78.,
            center[1] - y / magnitude * 78.,
        ];
        c.arrow(center, tip, 3.4, MINT);
    }
    c.dot(center, 4., INK);
    c.label(
        [W / 2., 228.],
        format!("( {},  {} )", number(x), number(y)),
        Align::Center,
    );
    Ok(View::drawing(
        "Vector",
        format!("length  {}", number(magnitude)),
        c,
    ))
}

pub fn field(grid: Grid<'_, Point>) -> Result<View> {
    let max = magnitudes(grid)?.1;
    let mut c = Canvas::default();
    for (i, &[x, y]) in grid.values.iter().enumerate() {
        let [col, row] = [(i % grid.width()) as f64, (i / grid.width()) as f64];
        if max == 0. || x.hypot(y) == 0. {
            c.dot(grid.project([col, row]), 1.25, MUTED);
        } else {
            let [u, v] = [x / max * 0.42, y / max * 0.42];
            let color = mix(BLUE, MINT, x.hypot(y) / max);
            c.arrow(
                grid.project([col - u, row - v]),
                grid.project([col + u, row + v]),
                1.6,
                color,
            );
        }
    }
    Ok(grid.field("Vector field", format!("max  {}", number(max)), c, None))
}

fn inside(grid: Grid<'_, Point>, [x, y]: Point) -> bool {
    (0.0..=(grid.width() - 1) as f64).contains(&x)
        && (0.0..=(grid.height() - 1) as f64).contains(&y)
}

fn direction(grid: Grid<'_, Point>, [x, y]: Point) -> Option<Point> {
    let i = (x as usize).min(grid.width() - 2);
    let j = (y as usize).min(grid.height() - 2);
    let [dx, dy]: Point = std::array::from_fn(|k| {
        let row = |r| {
            let a = grid.at(i, r)[k];
            let b = grid.at(i + 1, r)[k];
            a * (1. - (x - i as f64)) + b * (x - i as f64)
        };
        row(j) * (1. - (y - j as f64)) + row(j + 1) * (y - j as f64)
    });
    let length = dx.hypot(dy);
    (length > 0.).then(|| [dx / length, dy / length])
}

fn trace(grid: Grid<'_, Point>, seed: Point, step: f64) -> Vec<Point> {
    let mut points = vec![seed];
    let mut p = seed;
    for i in 0..(12 * (grid.width() + grid.height())).min(8192) {
        let Some([x, y]) = direction(grid, p) else {
            break;
        };
        // Midpoint integration with arc length measured in grid cells.
        let mid = [p[0] + 0.5 * step * x, p[1] + 0.5 * step * y];
        let Some([u, v]) = (if inside(grid, mid) {
            direction(grid, mid)
        } else {
            Some([x, y])
        }) else {
            break;
        };
        if u * x + v * y <= 0. {
            break;
        }
        let next = [p[0] + step * u, p[1] + step * v];
        if !inside(grid, next) {
            let mut t = 1.0_f64;
            for (axis, max) in [grid.width() - 1, grid.height() - 1]
                .into_iter()
                .enumerate()
            {
                let end = next[axis].clamp(0., max as f64);
                if end != next[axis] {
                    t = t.min((end - p[axis]) / (next[axis] - p[axis]));
                }
            }
            if t > 1e-8 {
                points.push([p[0] + t * step * u, p[1] + t * step * v]);
            }
            break;
        }
        if i > 4 && (next[0] - seed[0]).hypot(next[1] - seed[1]) < 0.65 * step.abs() {
            points.push(seed);
            break;
        }
        points.push(next);
        p = next;
    }
    points
}

pub fn streamlines(grid: Grid<'_, Point>, seeds: &[Point]) -> Result<View> {
    ensure!(
        grid.width() >= 2 && grid.height() >= 2,
        "streamlines require at least a 2 × 2 vector field"
    );
    magnitudes(grid)?;
    ensure!(!seeds.is_empty(), "provide at least one streamline seed");
    let mut c = Canvas::default();
    for (index, &seed) in seeds.iter().enumerate() {
        ensure!(
            inside(grid, seed),
            "seed {index} is outside the field in grid coordinates"
        );
        let mut line = trace(grid, seed, 0.2);
        if line.len() == 1 || line.last() != Some(&seed) {
            let mut backward = trace(grid, seed, -0.2);
            backward.reverse();
            backward.pop();
            backward.append(&mut line);
            line = backward;
        }
        let points: Vec<_> = line.into_iter().map(|p| grid.project(p)).collect();
        if points.len() > 1 {
            let color = if index % 2 == 0 { MINT } else { BLUE };
            let j = points.len() / 2;
            let segment = [
                points[j.saturating_sub(3)],
                points[(j + 2).min(points.len() - 1)],
            ];
            c.path(points, 1.5, color);
            c.arrow(segment[0], segment[1], 1.8, color);
        } else {
            c.dot(points[0], 2., MUTED);
        }
    }
    Ok(grid.field("Streamlines", format!("{} seeds", seeds.len()), c, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_and_tracing_follow_the_field_in_grid_coordinates() -> Result<()> {
        let grid = Grid::new(2, &[[0., 0.], [2., 0.], [0., 2.], [2., 2.]])?;
        assert_eq!(direction(grid, [0.3, 0.4]), Some([0.6, 0.8]));
        assert_eq!(trace(grid, [0., 0.], 0.2), [[0., 0.]]);
        let flow = Grid::new(4, &[[19., 0.]; 8])?;
        for (step, x) in [(0.2, 3.), (-0.2, 0.)] {
            let line = trace(flow, [1.15, 0.5], step);
            assert_eq!(line.last(), Some(&[x, 0.5]));
            assert!(line.iter().all(|p| inside(flow, *p) && p[1] == 0.5));
        }
        Ok(())
    }

    #[test]
    fn closed_orbits_stop_at_the_seed() -> Result<()> {
        let data: Vec<_> = (0..81)
            .map(|i| [4. - (i / 9) as f64, (i % 9) as f64 - 4.])
            .collect();
        let path = trace(Grid::new(9, &data)?, [6., 4.], 0.2);
        assert_eq!(path.last(), path.first());
        assert!((62..=66).contains(&path.len()));
        for [x, y] in path {
            assert!(((x - 4.).hypot(y - 4.) - 2.).abs() < 0.01);
        }
        Ok(())
    }
}
