use super::*;
use hierarchy::Node::{Branch, Leaf};

fn marks(view: &View) -> &[Mark] {
    match &view.body {
        Body::Drawing(c) | Body::Plot(_, c) | Body::Field(_, _, c) => &c.0,
        Body::Grid(_) => panic!("expected a single view"),
    }
}

fn label(view: &View, text: &str) -> Point {
    marks(view)
        .iter()
        .find_map(|m| match m {
            Mark::Text(p, t, ..) if t == text => Some(*p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing label {text}"))
}

#[test]
fn matrices_share_row_order_and_color_scale() -> Result<()> {
    let data = Grid::new(3, &[1., 2., 3., 4., 5., 6.])?;
    assert_eq!((data.width(), data.height()), (3, 2));
    let view = matrix::view(data)?;
    let cells: Vec<_> = marks(&view)
        .iter()
        .filter_map(|m| match m {
            Mark::Text(p, v, _, INK, _) => Some((*p, v.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        cells.iter().map(|p| p.1).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5", "6"]
    );
    assert!(cells[0].0[1] < cells[3].0[1] && cells[0].0[0] < cells[1].0[0]);
    let heatmap = matrix::heatmap(data)?;
    for (i, mark) in marks(&heatmap)[..6].iter().enumerate() {
        let Mark::Rect(min, _, color) = mark else {
            panic!("expected a heatmap cell")
        };
        assert_eq!(*color, scalar::color(i as f64 + 1., 1.0..=6.)?);
        assert_eq!(min[1] < H / 2., i < 3);
    }
    Ok(())
}

#[test]
fn positive_y_points_up_for_vectors_and_polar_coordinates() -> Result<()> {
    let arrow = vector::arrow([0., 2.])?;
    let Mark::Polygon(tip, _) = &marks(&arrow)[3] else {
        panic!("expected arrowhead")
    };
    assert!(tip[0][1] < tip[1][1] && tip[0][1] < tip[2][1]);
    let field = vector::field(Grid::new(2, &[[1., 0.], [0., 1.]])?)?;
    let tips: Vec<_> = marks(&field)
        .iter()
        .filter_map(|m| match m {
            Mark::Polygon(tip, _) => Some(tip),
            _ => None,
        })
        .collect();
    assert!(tips[0][0][0] > tips[0][1][0] && tips[1][0][1] < tips[1][1][1]);
    let polar = function::polar(&[[0., 0.], [0., 2.], [std::f64::consts::FRAC_PI_2, 1.]])?;
    let Some(Mark::Line(p, _, MINT)) = marks(&polar).last() else {
        panic!("missing polar curve")
    };
    assert!(p[0][0] < p[1][0] && p[0][1] > p[2][1]);
    assert_eq!(p[1][0] - p[0][0], 2. * (p[0][1] - p[2][1]));
    Ok(())
}

#[test]
fn flat_and_tilted_surfaces_have_two_triangles_per_cell() -> Result<()> {
    for samples in [[4.; 6], [0., 1., 2., 0., 1., 2.]] {
        let view = function::surface(Grid::new(3, &samples)?)?;
        let triangles: Vec<_> = marks(&view)
            .iter()
            .filter_map(|mark| match mark {
                Mark::Polygon(p, c) => Some((p, c)),
                _ => None,
            })
            .collect();
        assert_eq!(triangles.len(), 4);
        assert!(triangles.iter().all(|(p, _)| p.len() == 3));
        let [a, b, _] = triangles[0].0[..] else {
            unreachable!()
        };
        assert!(a[0] < b[0]);
        assert_eq!(b[1] > a[1], samples[0] == samples[1]);
        assert_eq!(triangles[0].1 == triangles[3].1, samples[0] == samples[1]);
    }
    Ok(())
}

#[cfg(feature = "egui")]
#[test]
fn nearly_edge_on_surface_faces_do_not_spike_outside_the_plot() -> Result<()> {
    use egui::{Context, Pos2, RawInput, Rect, epaint::Primitive, vec2};

    let view = function::surface(Grid::new(2, &[0., 0.76, 0.76, 1.])?)?;
    let ctx = Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(W as f32, H as f32));
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            ui.add(&view);
        },
    );
    output.textures_delta.clear();
    for primitive in ctx.tessellate(output.shapes, output.pixels_per_point) {
        if let Primitive::Mesh(mesh) = primitive.primitive {
            for vertex in mesh.vertices {
                assert!(rect.expand(1.).contains(vertex.pos), "{:?}", vertex.pos);
            }
        }
    }
    Ok(())
}

#[test]
fn overlays_use_one_transform_and_preserve_names_and_event_times() -> Result<()> {
    let view = function::curve(&[[2., 2.], [5., 4.]])?
        .title("Fit")
        .overlay(relationship::scatter(&[[0., 0.], [5., 4.], [10., 8.]])?.title("Measured"))?
        .overlay(time_series::events(&[(5., "Peak")])?)?
        .title("Comparison");
    let mut lines = marks(&view).iter().filter_map(|m| match m {
        Mark::Line(p, _, MINT) => Some(p),
        _ => None,
    });
    let line = lines.next().unwrap();
    let samples: Vec<_> = marks(&view)
        .iter()
        .filter_map(|m| match m {
            Mark::Circle(p, r, GOLD) if *r > 3. => Some(*p),
            _ => None,
        })
        .collect();
    assert_eq!(samples[1], line[1]);
    assert_eq!(samples[1][0], (samples[0][0] + samples[2][0]) / 2.);
    assert_eq!(label(&view, "Peak")[0], samples[1][0]);
    assert!(label(&view, "Peak")[1] < samples[2][1]);
    let svg = view.to_svg();
    for name in ["Fit", "Measured", "Events", "Comparison"] {
        assert!(svg.contains(name));
    }
    assert!(view.overlay(vector::arrow([1., 2.])?).is_err());
    Ok(())
}

#[test]
fn timeline_preserves_duration_and_event_labels_can_coincide() -> Result<()> {
    let view = time_series::timeline(&[("A", 1., 3.), ("B", 3., 4.), ("C", 4., 4.)])?;
    let bars: Vec<_> = marks(&view)
        .iter()
        .filter_map(|m| match m {
            Mark::Rect(a, b, _) => Some(b[0] - a[0]),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 2);
    assert!((bars[0] - bars[1] * 2.).abs() < 1e-10);
    assert!(marks(&view).iter().any(|m| matches!(m, Mark::Circle(..))));
    let duplicates = time_series::events(&[(1., "A"), (1., "B"), (1., "C"), (1., "D")])?;
    assert!(label(&duplicates, "A")[1] < label(&duplicates, "D")[1]);
    Ok(())
}

#[test]
fn hierarchy_preserves_parents_and_allocates_proportional_area() -> Result<()> {
    let root = Branch("Root", vec![Leaf("Small", 1.), Leaf("Large", 3.)]);
    let tree = hierarchy::tree(&root)?;
    let [a, b, c] = ["Root", "Small", "Large"].map(|s| label(&tree, s));
    assert!(b[0] < a[0] && a[0] < c[0] && a[1] < b[1] && b[1] == c[1]);
    assert_eq!(tree.to_svg().matches("<polygon").count(), 2);
    let map = hierarchy::treemap(&root)?;
    let rects: Vec<_> = marks(&map)
        .iter()
        .filter_map(|m| match m {
            Mark::Rect(a, b, _) => Some((a, b, (b[0] - a[0]) * (b[1] - a[1]))),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 3);
    assert_eq!(rects[1].2 * 3., rects[2].2);
    assert_eq!(rects[1].1[0], rects[2].0[0]);
    for bad in [
        Leaf("zero", 0.),
        Leaf("negative", -1.),
        Leaf("invalid", f64::NAN),
        Branch("empty", vec![]),
    ] {
        assert!(hierarchy::treemap(&bad).is_err() && hierarchy::tree(&bad).is_err());
    }
    Ok(())
}

#[test]
fn nested_grids_keep_children_separate_and_escape_text() -> Result<()> {
    let row = View::grid(2, [scalar::value(1., "s")?, scalar::value(2., "s")?])?;
    let board = View::grid(1, [row, vector::arrow([0., 0.])?])?;
    let size = board.size();
    assert_eq!(size, [2. * W + GAP, 2. * H + GAP]);
    let named = board.title("Part A").title("A < B & C\u{0}");
    let svg = named.to_svg();
    assert_eq!(svg, named.to_svg());
    assert!(svg.contains("A &lt; B &amp; C") && !svg.contains('\0'));
    assert!(named.size()[1] > size[1]);
    assert_eq!(named.title("").size(), size);
    Ok(())
}

#[test]
fn invalid_and_empty_inputs_return_errors_without_partial_output() -> Result<()> {
    assert!(Grid::new(0, &[2.]).is_err());
    assert!(Grid::<f64>::new(1, &[]).is_err());
    assert!(Grid::new(2, &[1., 2., 3.]).is_err());
    assert!(View::grid(0, [scalar::value(1., "")?]).is_err());
    assert!(View::grid(1, []).is_err());
    let row = Grid::new(2, &[1., 2.])?;
    assert!(scalar::contours(row, &[1.]).is_err());
    assert!(function::surface(row).is_err());
    assert!(relationship::correlation_matrix(row).is_err());
    assert!(vector::streamlines(Grid::new(2, &[[1., 0.]; 4])?, &[[2., 1.]]).is_err());
    assert!(function::curve(&[]).is_err());
    assert!(function::polar(&[]).is_err());
    assert!(relationship::scatter(&[]).is_err());
    assert!(time_series::events(&[]).is_err());
    assert!(time_series::trend(&[[2., 1.], [1., 2.]]).is_err());
    assert!(time_series::timeline(&[("Bad", 2., 1.)]).is_err());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let data = [0., 1., bad, 2.];
        let grid = Grid::new(2, &data)?;
        assert!(scalar::value(bad, "").is_err());
        assert!(scalar::color_map(1., 0.0..=bad).is_err());
        assert!(scalar::contours(grid, &[1.]).is_err());
        assert!(vector::arrow([bad, 1.]).is_err());
        assert!(matrix::view(grid).is_err() && matrix::heatmap(grid).is_err());
        assert!(distribution::histogram(&data, 8).is_err());
        assert!(distribution::pdf(&data, 2).is_err());
        assert!(distribution::box_plot(&data).is_err());
        assert!(distribution::cdf(&data).is_err());
        assert!(function::surface(grid).is_err());
        assert!(function::polar(&[[bad, 1.]]).is_err());
        assert!(time_series::events(&[(bad, "A")]).is_err());
        assert!(time_series::trend(&[[1., bad]]).is_err());
        assert!(relationship::scatter(&[[bad, 0.]]).is_err());
        assert!(relationship::correlation_matrix(grid).is_err());
    }
    Ok(())
}

#[test]
fn large_absolute_times_have_distinct_ticks_and_an_origin() -> Result<()> {
    let t = 1_700_000_000.;
    for v in [
        time_series::trend(&[[t, 0.], [t + 4., 1.]])?,
        time_series::timeline(&[("pass", t, t + 4.)])?,
        time_series::events(&[(t, "start"), (t + 4., "stop")])?,
    ] {
        let text = v.to_svg();
        assert!(text.contains("1700000000"));
        let ticks: Vec<_> = marks(&v)
            .iter()
            .filter_map(|m| match m {
                Mark::Text([_, y], s, ..) if *y > 210. => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ticks, ["0", "1", "2", "3", "4"]);
    }
    Ok(())
}

#[test]
fn dag_shortcut_does_not_hide_behind_a_chain() -> Result<()> {
    let view = dependency::dag(&["A", "B", "C"], &[(0, 1), (1, 2), (0, 2)])?;
    let mid = label(&view, "B");
    assert!(marks(&view).iter().any(|m| match m {
        Mark::Line(path, _, _) => path.windows(2).any(|s| {
            s[0][1] < mid[1]
                && s[1][1] > mid[1]
                && (s[0][0] - mid[0]).abs() > 38.
                && (s[1][0] - mid[0]).abs() > 38.
        }),
        _ => false,
    }));
    Ok(())
}

#[test]
fn aligned_fields_share_sample_positions_and_reject_other_grid_sizes() -> Result<()> {
    let potential = Grid::new(3, &[0., 1., 2., 0., 1., 2., 0., 1., 2.])?;
    let flow = Grid::new(3, &[[1., 0.]; 9])?;
    let isoline = scalar::contours(potential, &[1.])?;
    let lines = vector::streamlines(flow, &[[1., 1.]])?;
    let center = flow.project([1., 1.]);
    assert!(
        marks(&isoline)
            .iter()
            .any(|m| matches!(m, Mark::Line(p, ..) if p.contains(&center)))
    );
    assert!(
        marks(&lines)
            .iter()
            .any(|m| matches!(m, Mark::Line(p, ..) if p.contains(&center)))
    );
    let arrows = vector::field(flow)?;
    let expected = marks(&arrows).len() + marks(&lines).len() + marks(&isoline).len();
    let all = arrows.overlay(lines)?.overlay(isoline)?;
    assert_eq!(marks(&all).len(), expected);
    assert!(
        all.overlay(vector::field(Grid::new(2, &[[0., 1.]; 6])?)?)
            .is_err()
    );
    assert!(
        scalar::contours(potential, &[0.5])?
            .overlay(scalar::contours(potential, &[1.])?)
            .is_err()
    );
    Ok(())
}

#[test]
fn constant_samples_stay_visible_and_wide_labels_fit() -> Result<()> {
    let plot = time_series::trend(&[[4., 2.]; 3])?;
    assert!(
        marks(&plot)
            .iter()
            .any(|m| matches!(m, Mark::Circle(_, _, MINT)))
    );
    let contours = scalar::contours(Grid::new(2, &[1.; 4])?, &[0.5])?;
    assert!(contours.to_svg().contains("no crossings"));
    let name = "调整渲染器参数并开始采样";
    let events = time_series::events(&[(5., name)])?;
    let text = fit(name, 16);
    assert!(text_width(&text) <= 16 && text.ends_with('…'));
    assert!(events.to_svg().contains(&text));
    Ok(())
}
