use super::*;

pub fn scatter(points: &[Point]) -> Result<View> {
    View::plot(
        "Scatter",
        format!("{} points", points.len()),
        Layer::Scatter(points.to_vec()),
    )
}

fn standardized_columns(samples: Grid<'_>) -> Result<Vec<Vec<f64>>> {
    ensure!(
        samples.height() >= 2,
        "correlation requires at least two observations"
    );
    let mut columns = Vec::with_capacity(samples.width());
    for col in 0..samples.width() {
        let values = samples
            .values
            .iter()
            .skip(col)
            .step_by(samples.width())
            .copied();
        let range = Range::of(values.clone())?;
        let mut normalized: Vec<_> = values.map(|v| range.unit(v)).collect();
        let mean = normalized.iter().sum::<f64>() / normalized.len() as f64;
        let norm = normalized
            .iter()
            .map(|v| (v - mean).powi(2))
            .sum::<f64>()
            .sqrt();
        if norm == 0. {
            normalized.clear();
        } else {
            for v in &mut normalized {
                *v = (*v - mean) / norm;
            }
        }
        columns.push(normalized);
    }
    Ok(columns)
}

fn pearson(x: &[f64], y: &[f64]) -> Option<f64> {
    if x.is_empty() || y.is_empty() {
        return None;
    }
    Some(
        x.iter()
            .zip(y)
            .map(|(a, b)| a * b)
            .sum::<f64>()
            .clamp(-1., 1.),
    )
}

pub fn correlation_matrix(observations: Grid<'_>) -> Result<View> {
    let columns = standardized_columns(observations)?;
    Ok(matrix::table(
        "Correlation",
        "Pearson r".into(),
        columns.len(),
        columns.len(),
        |col, row| match pearson(&columns[col], &columns[row]) {
            Some(r) => {
                let color = if r < 0. {
                    [147, 65, 64]
                } else {
                    [18, 114, 105]
                };
                (format!("{r:.2}"), mix(RULE, color, r.abs()))
            }
            None => ("—".into(), BACKGROUND),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlation_pairs_columns_and_does_not_assign_zero_to_constants() -> Result<()> {
        let data = [1., 9., 0., 5., 2., 6., 1., 5., 3., 3., 0., 5.];
        let cols = standardized_columns(Grid::new(4, &data)?)?;
        for (a, b, expected) in [(0, 0, 1.), (0, 1, -1.), (2, 0, 0.)] {
            let r = pearson(&cols[a], &cols[b]).unwrap();
            assert!((r - expected).abs() < 1e-12);
            assert_eq!(Some(r), pearson(&cols[b], &cols[a]));
        }
        assert_eq!(pearson(&cols[2], &cols[3]), None);
        assert_eq!(
            correlation_matrix(Grid::new(4, &data)?)?
                .to_svg()
                .matches("—")
                .count(),
            7
        );
        Ok(())
    }
}
