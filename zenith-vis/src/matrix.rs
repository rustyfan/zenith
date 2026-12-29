use super::*;

pub fn heatmap(grid: Grid<'_>) -> Result<View> {
    let range = Range::of(grid.values.iter().copied())?;
    let mut c = Canvas::default();
    let w = (W - 40.) / grid.width() as f64;
    let h = (H - 90.) / grid.height() as f64;
    let gap = if w.min(h) > 6. { 1. } else { 0. };
    for (i, &value) in grid.values.iter().enumerate() {
        let x = 20. + (i % grid.width()) as f64 * w;
        let y = 48. + (i / grid.width()) as f64 * h;
        c.rect([x, y], [x + w - gap, y + h - gap], ramp(range.unit(value)));
    }
    c.legend(range);
    Ok(View::drawing("Heatmap", dimensions(grid), c))
}

fn dimensions(grid: Grid<'_>) -> String {
    format!("{} × {}", grid.height(), grid.width())
}

pub fn view(grid: Grid<'_>) -> Result<View> {
    Range::of(grid.values.iter().copied())?;
    Ok(table(
        "Matrix",
        dimensions(grid),
        grid.width(),
        grid.height(),
        |col, row| {
            (
                number(*grid.at(col, row)),
                if row % 2 == 0 { RULE } else { [36, 48, 65] },
            )
        },
    ))
}

pub(super) fn table(
    title: &str,
    detail: String,
    columns: usize,
    rows: usize,
    cell: impl Fn(usize, usize) -> (String, Color),
) -> View {
    let mut c = Canvas::default();
    let width = W.max(52. + columns as f64 * 74.);
    let height = H.max(86. + rows as f64 * 26.);
    let w = (width - 52.) / columns as f64;
    let h = (height - 86.) / rows as f64;
    for col in 0..columns {
        c.label(
            [34. + (col as f64 + 0.5) * w, 52.],
            col.to_string(),
            Align::Center,
        );
    }
    for row in 0..rows {
        let y = 66. + row as f64 * h;
        c.label([21., y + h / 2.], row.to_string(), Align::Center);
        for col in 0..columns {
            let x = 34. + col as f64 * w;
            let (value, bg) = cell(col, row);
            c.rect([x, y], [x + w - 2., y + h - 2.], bg);
            c.text(
                [x + w / 2. - 1., y + h / 2. - 1.],
                value,
                12.,
                INK,
                Align::Center,
            );
        }
    }
    let mut view = View::drawing(title, detail, c);
    view.size = [width, height];
    view
}
