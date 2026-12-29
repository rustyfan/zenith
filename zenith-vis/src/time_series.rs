use super::*;

pub fn trend(samples: &[Point]) -> Result<View> {
    ensure!(
        samples.windows(2).all(|p| p[0][0] <= p[1][0]),
        "timestamps must be in ascending order"
    );
    View::plot(
        "Trend",
        format!("{} samples", samples.len()),
        Layer::Line(samples.to_vec()),
    )
}

pub fn events(markers: &[(f64, &str)]) -> Result<View> {
    let mut events = markers
        .iter()
        .map(|&(t, label)| (t, label.to_owned()))
        .collect::<Vec<_>>();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    View::plot(
        "Events",
        format!("{} markers", events.len()),
        Layer::Events(events),
    )
}

pub fn timeline(spans: &[(&str, f64, f64)]) -> Result<View> {
    let range = Range::of(spans.iter().flat_map(|&(_, start, end)| [start, end]))?;
    let mut c = Canvas::default();
    let mut top = 49.;
    let labels = c.tick_range("time", range, &mut top);
    let height = H.max(top + 40. + 24. * spans.len() as f64);
    let x = |v| 106. + (W - 138.) * range.unit(v);
    for (t, label) in labels.ticks(4) {
        let px = 106. + (W - 138.) * t;
        c.line([px, top], [px, height - 40.], RULE);
        c.label([px, height - 21.], label, Align::Center);
    }
    for (i, &(name, start, end)) in spans.iter().enumerate() {
        ensure!(start <= end, "timeline span {i} ends before it starts");
        let cy = top + (i as f64 + 0.5) * (height - top - 40.) / spans.len() as f64;
        c.label([94., cy], fit(name, 12), Align::Right);
        c.line([106., cy], [W - 32., cy], RULE);
        let color = COLORS[i % COLORS.len()];
        if start == end {
            c.dot([x(start), cy], 4., color);
        } else {
            c.rect([x(start), cy - 7.], [x(end), cy + 7.], color);
        }
    }
    let mut view = View::drawing("Timeline", format!("{} spans", spans.len()), c);
    view.size[1] = height;
    Ok(view)
}
