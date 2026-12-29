use anyhow::Result;
use std::f64::consts::TAU;
use zenith_vis::{
    Grid, Point, View, dependency, distribution, function, hierarchy,
    hierarchy::Node::{Branch, Leaf},
    matrix, relationship, scalar, time_series, vector,
};

pub fn views() -> Result<[View; 24]> {
    let hills = |x: f64, y: f64| {
        let peak = |a: f64, b: f64| (-6. * ((x - a).powi(2) + (y - b).powi(2))).exp();
        peak(-0.4, 0.2) + 0.65 * peak(0.36, -0.34) - 0.3 * peak(0.6, 0.5)
    };
    let heights: Vec<_> = (0..49 * 25)
        .map(|i| hills((i % 49) as f64 / 24. - 1., (i / 49) as f64 / 12. - 1.))
        .collect();
    let terrain = Grid::new(49, &heights)?;
    let heatmap: Vec<_> = heights
        .chunks_exact(terrain.width())
        .rev()
        .flatten()
        .copied()
        .collect();
    let velocities: Vec<_> = (0..15 * 8)
        .map(|i| {
            let x = (i % 15) as f64 - 7.;
            let y = (i / 15) as f64 - 3.5;
            [-y, x.sin() * 0.7 + x * 0.48]
        })
        .collect();
    let flow = Grid::new(15, &velocities)?;
    let seeds: Vec<_> = (1..=9).map(|i| [7. + i as f64 * 0.72, 3.5]).collect();
    let mut samples: Vec<_> = (0..384)
        .map(|i| {
            let t = i as f64;
            4. + (t * 1.3).cos() + (t * 0.27).sin() + (t * 2.9).sin() * 0.7
        })
        .collect();
    samples.extend([0., 7.8, 8.]);
    let curve: Vec<Point> = (0..=160)
        .map(|i| {
            let x = i as f64 / 20.;
            [x, (-x / 4.).exp() * (x * 2.75).cos()]
        })
        .collect();
    let probes: Vec<_> = curve.iter().copied().step_by(16).collect();
    let polar: Vec<_> = (0..=240)
        .map(|i| {
            let angle = i as f64 * TAU / 240.;
            [angle, 0.58 + 0.39 * (5. * angle).cos()]
        })
        .collect();
    let scatter: Vec<_> = (0..64)
        .map(|i| {
            let x = i as f64 / 8.;
            [x, 0.67 * x + (x * 16.1).cos() + 0.6 * (x * 3.5).sin()]
        })
        .collect();
    let variables: Vec<_> = scatter
        .iter()
        .flat_map(|&[x, y]| [x, y, -x, (x * 0.7).cos()])
        .collect();
    let times: Vec<_> = (0..=120)
        .map(|i| {
            let t = i as f64;
            let ms = if i < 35 {
                7.
            } else if i < 80 {
                10.
            } else {
                5.
            };
            [t, ms + 0.55 * (t * 0.76).sin() + 0.33 * (t * 2.).sin()]
        })
        .collect();
    let events = [(35., "Load"), (80., "Cache hit")];
    let tree = Branch(
        "Frame",
        vec![
            Branch("GPU", vec![Leaf("Lighting", 5.), Leaf("Shadows", 3.)]),
            Branch("CPU", vec![Leaf("Submit", 2.), Leaf("Update", 1.)]),
        ],
    );
    Ok([
        scalar::value(8.42, "milliseconds")?.title("Frame time"),
        scalar::color_map(0.68, 0.0..=1.0)?,
        scalar::contours(
            terrain,
            &[-0.2, -0.1, 0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9],
        )?,
        vector::arrow([3., 2.])?,
        vector::field(flow)?,
        vector::streamlines(flow, &seeds)?,
        matrix::heatmap(Grid::new(terrain.width(), &heatmap)?)?,
        matrix::view(Grid::new(
            4,
            &[
                1., 0., 0., 3., 0., 0.866, -0.5, 2., 0., 0.5, 0.866, 1., 0., 0., 0., 1.,
            ],
        )?)?,
        distribution::histogram(&samples, 24)?,
        distribution::pdf(&samples, 24)?,
        distribution::cdf(&samples)?,
        distribution::box_plot(&samples)?,
        function::curve(&curve)?
            .overlay(relationship::scatter(&probes)?)?
            .title("Curve and samples"),
        function::surface(terrain)?,
        function::polar(&polar)?,
        relationship::scatter(&scatter)?,
        relationship::correlation_matrix(Grid::new(4, &variables)?)?,
        time_series::timeline(&[
            ("Prepare", 0., 2.),
            ("Upload", 1.5, 3.8),
            ("Shade", 3.8, 7.),
            ("Resolve", 7., 8.),
        ])?,
        time_series::trend(&times)?
            .overlay(time_series::events(&events)?)?
            .title("Frame time (ms)"),
        time_series::events(&[
            (0., "Start"),
            (35., "Load"),
            (80., "Cache hit"),
            (120., "End"),
        ])?,
        hierarchy::tree(&tree)?,
        hierarchy::treemap(&tree)?,
        dependency::dag(
            &["Depth", "G-buffer", "Lighting", "Shadows", "Resolve"],
            &[(0, 1), (0, 3), (1, 2), (3, 2), (2, 4)],
        )?,
        dependency::node_graph(
            &["Sample", "Render", "Score", "Tune", "Save"],
            &[(0, 1), (1, 2), (2, 3), (3, 0), (2, 4)],
        )?,
    ])
}
