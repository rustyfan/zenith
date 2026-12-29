use super::*;
use std::f64::consts::TAU;

pub fn curve(samples: &[Point]) -> Result<View> {
    View::plot(
        "Curve",
        format!("{} samples", samples.len()),
        Layer::Line(samples.to_vec()),
    )
}

pub fn surface(grid: Grid<'_>) -> Result<View> {
    let range = Range::of(grid.values.iter().copied())?;
    let (nx, ny) = (grid.width() - 1, grid.height() - 1);
    ensure!(
        nx > 0 && ny > 0,
        "surface requires a grid of at least 2 × 2"
    );
    let vertex = |i: usize, j: usize| {
        let x = i as f64 / nx as f64;
        let y = j as f64 / ny as f64;
        let z = range.unit(*grid.at(i, j));
        ([W / 2. + 151. * (x - y), 110. + 48. * (x + y) - 63. * z], z)
    };
    let mut c = Canvas::default();
    for j in 0..ny {
        for i in 0..nx {
            let (a, za) = vertex(i, j);
            let (b, zb) = vertex(i + 1, j);
            let (d, zd) = vertex(i, j + 1);
            let (e, ze) = vertex(i + 1, j + 1);
            c.fill(vec![a, b, d], ramp((za + zb + zd) / 3.));
            c.fill(vec![b, e, d], ramp((zb + ze + zd) / 3.));
            c.path(vec![b, e, d], 0.65, mix(PANEL, ramp(ze), 0.55));
        }
    }
    c.label([W - 23., 165.], "x", Align::Center);
    c.label([23., 165.], "y", Align::Center);
    c.legend(range);
    Ok(View::drawing(
        "Surface",
        format!("{} × {}", grid.width(), grid.height()),
        c,
    ))
}

fn radial(angle: f64, radius: f64) -> Point {
    [W / 2. + radius * angle.cos(), 141. - radius * angle.sin()]
}

pub fn polar(angle_radians_radius: &[Point]) -> Result<View> {
    let radii = Range::of(angle_radians_radius.iter().map(|p| p[1].abs()))?;
    let mut c = Canvas::default();
    let r = 75.;
    for i in 1..=3 {
        c.path(
            (0..=72)
                .map(|j| radial(j as f64 * TAU / 72., r * i as f64 / 3.))
                .collect(),
            1.,
            RULE,
        );
    }
    for i in 0..8 {
        let angle = i as f64 * TAU / 8.;
        c.line(radial(angle, 0.), radial(angle, r), RULE);
        if i % 2 == 0 {
            c.label(
                radial(angle, r + 17.),
                format!("{}°", i * 45),
                Align::Center,
            );
        }
    }
    let mut path = Vec::with_capacity(angle_radians_radius.len());
    for &[theta, radius] in angle_radians_radius {
        ensure!(theta.is_finite(), "expected finite angles in radians");
        path.push(radial(
            theta,
            if radii.1 == 0. {
                0.
            } else {
                radius / radii.1 * r
            },
        ));
    }
    if path.len() == 1 || radii.1 == 0. {
        c.dot(path[0], 3., MINT);
    } else {
        c.path(path, 2., MINT);
    }
    Ok(View::drawing(
        "Polar",
        format!("max |r| = {}", number(radii.1)),
        c,
    ))
}
