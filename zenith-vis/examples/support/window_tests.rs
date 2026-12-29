use super::*;
use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape, epaint::ClippedShape, vec2};

fn draw(
    ctx: &egui::Context,
    dashboard: &mut Dashboard,
    width: f32,
    events: Vec<Event>,
) -> Vec<ClippedShape> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 640.))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| dashboard.show(ui));
    output.textures_delta.clear();
    output.shapes
}

fn label(shapes: &[ClippedShape], name: &str) -> Rect {
    shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text().trim() == name => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing label {name}"))
}

#[test]
fn playback_and_gallery_respond_to_input() -> Result<()> {
    let mut dashboard = Dashboard::new()?;
    let ctx = egui::Context::default();
    let click = |dashboard: &mut Dashboard, pos| {
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            draw(
                &ctx,
                dashboard,
                1216.,
                vec![Event::PointerMoved(pos), button],
            );
        }
    };

    let live = draw(&ctx, &mut dashboard, 1216., vec![]);
    click(&mut dashboard, label(&live, "Pause").center());
    assert!(dashboard.paused);
    dashboard.advance(0.5)?;
    assert_eq!(dashboard.phase, 0.);

    let paused = draw(&ctx, &mut dashboard, 1216., vec![]);
    let slider = label(&paused, "0.25").left_center() - vec2(45., 0.);
    click(&mut dashboard, slider);
    assert!(dashboard.hz > 0.5);
    click(&mut dashboard, label(&paused, "Resume").center());
    assert!(!dashboard.paused);
    dashboard.advance(0.5)?;
    let phase = TAU * dashboard.hz * 0.5;
    assert_eq!(dashboard.phase, phase);

    click(&mut dashboard, label(&live, "Gallery (24)").center());
    assert!(dashboard.show_gallery);
    dashboard.advance(0.5)?;
    assert_eq!(dashboard.phase, phase);
    let gallery = draw(&ctx, &mut dashboard, 1216., vec![]);
    label(&gallery, "Frame time");
    click(&mut dashboard, label(&gallery, "Live wave").center());
    assert!(!dashboard.show_gallery);
    Ok(())
}

#[test]
fn toolbar_and_charts_fit_the_window() -> Result<()> {
    let mut dashboard = Dashboard::new()?;
    let ctx = egui::Context::default();
    for width in [320., 375., 520., 800., 1216., 1920.] {
        let shapes = draw(&ctx, &mut dashboard, width, vec![]);
        for name in ["Gallery (24)", "Pause", "Hz", "length  1"] {
            let rect = label(&shapes, name);
            assert!(
                rect.left() >= 0. && rect.right() <= width,
                "{width}: {name} at {rect:?}"
            );
        }
        if width >= 1216. {
            assert!(label(&shapes, "count · 20 bins").right() > width - 50.);
        }
    }
    Ok(())
}
