mod support;

use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
use zenith_vis::View;

fn gallery() -> Result<View> {
    Ok(View::grid(4, support::views()?)?.title("Zenith   /   Visualization gallery"))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args
        .next()
        .unwrap_or_else(|| "target/zenith-vis/gallery.svg".into());
    if path == "--help" || path == "-h" {
        println!(
            "Render 24 Zenith views as a standalone SVG without a window or GPU.\n\
            cargo run -p zenith-vis --example gallery -- [OUTPUT.svg]\n\
            Creates parent directories and replaces OUTPUT.svg (default target/zenith-vis/gallery.svg)."
        );
        return Ok(());
    }
    let path = PathBuf::from(path);
    ensure!(
        args.next().is_none()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("svg")),
        "expected a single SVG output path. See --help"
    );
    let view = gallery()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, view.to_svg())
        .with_context(|| format!("could not write {}", path.display()))?;
    println!("{}", path.display());
    Ok(())
}

#[test]
fn gallery_contains_the_full_set_of_views() -> Result<()> {
    let svg = gallery()?.to_svg();
    assert_eq!(svg.matches(r#"font-size="16" "#).count(), 24);
    assert!(!svg.contains("NaN") && !svg.contains("inf"));
    assert!(svg.contains("Cache hit") && svg.contains("Lighting"));
    Ok(())
}

#[cfg(feature = "egui")]
#[test]
fn gallery_fits_ui_and_tessellates_without_a_window() -> Result<()> {
    use egui::{Context, RawInput, Rect, epaint::Primitive, pos2, vec2};
    let view = gallery()?;
    let ctx = Context::default();
    for scale in [1., 0.5] {
        let [w, h] = view.size().map(|v| v as f32 * scale);
        let rect = Rect::from_min_size(pos2(0., 0.), vec2(w, h));
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| {
                let bounds = ui.add(&view).rect;
                assert!((bounds.width() - w).abs() < 0.01 && (bounds.height() - h).abs() < 0.01);
            },
        );
        output.textures_delta.clear();
        let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
        assert!(!meshes.is_empty());
        for primitive in meshes {
            assert!(rect.contains_rect(primitive.clip_rect));
            let Primitive::Mesh(mesh) = primitive.primitive else {
                panic!("unexpected callback")
            };
            assert!(mesh.is_valid() && !mesh.vertices.is_empty());
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.pos.is_finite() && v.uv.is_finite())
            );
        }
    }
    Ok(())
}
