use super::*;

pub const MAX_BINS: usize = 65536;

fn bin_counts(samples: &[f64], bins: usize) -> Result<(Range, Vec<usize>)> {
    ensure!(
        (1..=MAX_BINS).contains(&bins),
        "bins must be in 1..={MAX_BINS}"
    );
    let mut range = Range::of(samples.iter().copied())?;
    if range.0 == range.1 {
        let pad = 0.5_f64.max(range.0.abs() * 0.01);
        range = Range::of([range.0 - pad, range.0 + pad])?;
    }
    let mut counts = vec![0; bins];
    for &sample in samples {
        let index = (range.unit(sample) * bins as f64) as usize;
        counts[index.min(bins - 1)] += 1;
    }
    Ok((range, counts))
}

pub fn histogram(samples: &[f64], bins: usize) -> Result<View> {
    let (range, counts) = bin_counts(samples, bins)?;
    let heights = counts.into_iter().map(|n| n as f64).collect();
    View::plot(
        "Histogram",
        format!("count · {bins} bins"),
        Layer::Bars(range, heights),
    )
}

fn density(samples: &[f64], bins: usize) -> Result<Vec<Point>> {
    let (range, counts) = bin_counts(samples, bins)?;
    let mut points = vec![[range.0, 0.]];
    let mut left = range.0;
    for (i, count) in counts.into_iter().enumerate() {
        let right = if i + 1 == bins {
            range.1
        } else {
            range.lerp((i + 1) as f64 / bins as f64)
        };
        ensure!(right > left, "bin width too small, reduce the bin count");
        let value = (count as f64 / samples.len() as f64) / (right - left);
        ensure!(value.is_finite(), "density exceeds the numeric range");
        points.extend([[left, value], [right, value]]);
        left = right;
    }
    points.push([range.1, 0.]);
    Ok(points)
}

pub fn pdf(samples: &[f64], bins: usize) -> Result<View> {
    View::plot(
        "PDF",
        format!("density · {bins} bins"),
        Layer::Line(density(samples, bins)?),
    )
}

fn sorted(samples: &[f64]) -> Result<Vec<f64>> {
    Range::of(samples.iter().copied())?;
    let mut values = samples.to_vec();
    values.sort_unstable_by(f64::total_cmp);
    Ok(values)
}

fn empirical_cdf(samples: &[f64]) -> Result<Vec<Point>> {
    let values = sorted(samples)?;
    let mut points = Vec::new();
    let mut count = 0;
    for ties in values.chunk_by(|a, b| a == b) {
        let x = ties[0];
        points.push([x, count as f64 / values.len() as f64]);
        count += ties.len();
        points.push([x, count as f64 / values.len() as f64]);
    }
    Ok(points)
}

pub fn cdf(samples: &[f64]) -> Result<View> {
    View::plot(
        "Empirical CDF",
        format!("n = {}", samples.len()),
        Layer::Line(empirical_cdf(samples)?),
    )
}

fn box_summary(sorted: &[f64]) -> [f64; 5] {
    let quantile = |p: f64| {
        let i = (sorted.len() - 1) as f64 * p;
        Range(sorted[i.floor() as usize], sorted[i.ceil() as usize]).lerp(i.fract())
    };
    let [q1, median, q3] = [0.25, 0.5, 0.75].map(quantile);
    let span = 1.5 * (q3 - q1);
    let first = sorted.partition_point(|&x| x < q1 - span);
    let last = sorted.partition_point(|&x| x <= q3 + span) - 1;
    [sorted[first], q1, median, q3, sorted[last]]
}

pub fn box_plot(samples: &[f64]) -> Result<View> {
    let sorted = sorted(samples)?;
    let [low, q1, median, q3, high] = box_summary(&sorted);
    let range = Range(sorted[0], sorted[sorted.len() - 1]);
    let x = |v| 36. + (W - 72.) * range.unit(v);
    let mut c = Canvas::default();
    let y = 131.;
    c.line([36., y], [W - 36., y], RULE);
    c.path(vec![[x(low), y], [x(high), y]], 2., MINT);
    for v in [low, high] {
        c.line([x(v), y - 17.], [x(v), y + 17.], MINT);
    }
    c.rect([x(q1), y - 29.], [x(q3), y + 29.], mix(PANEL, MINT, 0.55));
    c.path(vec![[x(median), y - 34.], [x(median), y + 34.]], 3., GOLD);
    c.text(
        [x(median), y - 54.],
        number(median),
        13.,
        GOLD,
        Align::Center,
    );
    for &v in &sorted {
        if v < low || v > high {
            c.dot([x(v), y], 3.3, CORAL);
        }
    }
    c.label(
        [W / 2., H - 24.],
        format!("Q1   {}      Q3   {}", number(q1), number(q3)),
        Align::Center,
    );
    if range.0 != range.1 {
        for v in [range.0, range.1] {
            c.label([x(v), y + 51.], number(v), Align::Center);
        }
    }
    Ok(View::drawing("Box plot", "1.5 × IQR", c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_edges_include_the_maximum_and_pdf_has_unit_area() -> Result<()> {
        let samples = [4., 0., 2., 1., 2., 3.];
        assert_eq!(bin_counts(&samples, 4)?.1, [1, 1, 2, 2]);
        for values in [&samples[..], &[4.], &[2., 2., 2.], &[-3., 0.6, 10.]] {
            for n in [1, 2, 7, 128] {
                let pdf = density(values, n)?;
                let integral: f64 = pdf.windows(2).map(|p| (p[1][0] - p[0][0]) * p[0][1]).sum();
                assert!((integral - 1.).abs() < 1e-12);
                assert!(pdf.iter().all(|p| p[1] >= 0.));
                assert_eq!(bin_counts(values, n)?.1.iter().sum::<usize>(), values.len());
            }
        }
        assert!(histogram(&samples, 0).is_err());
        assert!(pdf(&samples, MAX_BINS + 1).is_err());
        assert!(pdf(&[1., 1.0_f64.next_up()], 2).is_err());
        Ok(())
    }

    #[test]
    fn cdf_groups_ties_and_ends_at_one() -> Result<()> {
        assert_eq!(
            empirical_cdf(&[3., 1., 2., 2.])?,
            [
                [1., 0.],
                [1., 0.25],
                [2., 0.25],
                [2., 0.75],
                [3., 0.75],
                [3., 1.]
            ]
        );
        assert_eq!(empirical_cdf(&[2., 2.])?, [[2., 0.], [2., 1.]]);
        Ok(())
    }

    #[test]
    fn box_plot_interpolates_quartiles_and_separates_outliers() {
        assert_eq!(box_summary(&[1., 2., 3., 4.]), [1., 1.75, 2.5, 3.25, 4.]);
        assert_eq!(
            box_summary(&[-99., 1., 2., 3., 4., 5., 100.]),
            [1., 1.5, 3., 4.5, 5.]
        );
        assert_eq!(box_summary(&[3.]), [3.; 5]);
    }
}
