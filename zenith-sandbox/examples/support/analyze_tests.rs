use super::*;
use winit::{dpi::PhysicalPosition, event::DeviceId};
use zenith::core::camera::Camera;
use zenith::renderer::RenderMode;
use zenith::rendergraph::ResourceCache;
use zenith::rhi::{Access, Descriptors, Gpu, Instance, TextureDesc};

fn draw(
    state: &mut AnalyzeUi,
    context: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 1000.0),
            )),
            events,
            ..Default::default()
        },
        |root| {
            root.set_max_width(480.0);
            state.show(root);
        },
    );
    output.textures_delta.clear();
    output
}

fn button(state: &mut AnalyzeUi, context: &egui::Context, label: &str) {
    let output = draw(state, context, Vec::new());
    let position = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing button: {label}"));
    draw(
        state,
        context,
        vec![egui::Event::PointerMoved(position), pointer(position, true)],
    );
    draw(state, context, vec![pointer(position, false)]);
}

fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
#[ignore = "requires Vulkan validation and a supported GPU"]
fn analyze_controls_shortcuts_and_comparison_drag() -> anyhow::Result<()> {
    let instance = Instance::new(&[], true)?;
    anyhow::ensure!(
        instance.validation_enabled(),
        "Analyze UI test requires Vulkan validation"
    );
    let gpu = Gpu::new(
        instance.clone(),
        std::env::var("ZENITH_ADAPTER").ok().as_deref(),
    )?;
    {
        let descriptors = Descriptors::new(&gpu, 64, 16)?;
        let mut cache = ResourceCache::default();
        let mut state = AnalyzeUi::default();
        let context = egui::Context::default();
        for value in [0.0, 0.5] {
            button(&mut state, &context, "Capture snapshot");
            assert!(state.capture);
            let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
            let live = state.prepare(
                &mut graph,
                vk::Extent2D {
                    width: 8,
                    height: 8,
                },
            )?;
            let hdr =
                graph.create_image(TextureDesc::color(8, 8, vk::Format::R16G16B16A16_SFLOAT))?;
            graph.pass(
                "test_live",
                vec![
                    hdr.write(Access::COPY_WRITE),
                    live.write(Access::COPY_WRITE),
                ],
                move |ctx| {
                    ctx.commands
                        .clear_color(&ctx.image(hdr)?, [value, value, value, 1.0])?;
                    ctx.commands
                        .clear_color(&ctx.image(live)?, [value, value, value, 1.0])
                },
            )?;
            state.capture(
                &mut graph,
                hdr,
                live,
                SnapshotMetadata {
                    camera: Camera::default().view_data(),
                    render_mode: RenderMode::Raster,
                    samples_per_pixel: 0,
                    exposure: 1.0,
                },
            )?;
            graph.record()?.submit()?.wait(10_000_000_000)?;
        }
        let output = draw(&mut state, &context, Vec::new());
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if matches!(mesh.texture_id, egui::TextureId::User(_)))));
        state.ctrl = true;
        let key = PhysicalKey::Code(KeyCode::Digit0);
        assert!(state.key_pressed(key, false, false));
        assert_eq!(state.viewport, ImageSource::Snapshot(0));
        assert!(!state.camera_active());
        assert!(!state.key_pressed(key, true, false));
        assert!(!state.key_pressed(key, false, true));
        assert_eq!(state.viewport, ImageSource::Snapshot(0));
        assert!(state.key_pressed(key, false, false));
        assert_eq!(state.viewport, ImageSource::Live);
        assert!(state.camera_active());
        button(&mut state, &context, "Compare");
        assert!(state.comparing());
        let output = draw(&mut state, &context, Vec::new());
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh) if matches!(mesh.texture_id, egui::TextureId::User(_)))));
        let rect = Some(egui::Rect::from_min_size(
            egui::pos2(280.0, 0.0),
            egui::vec2(720.0, 720.0),
        ));
        let moved = |x| WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(x, 360.0),
        };
        let pressed = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button: MouseButton::Left,
            state: ElementState::Pressed,
        };
        let released = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button: MouseButton::Left,
            state: ElementState::Released,
        };
        assert!(!state.viewport_pointer_event(&moved(640.0), rect, 1.0, false));
        assert!(!state.viewport_pointer_event(&pressed, rect, 1.0, true));
        assert!(!state.dragging);
        assert!(state.viewport_pointer_event(&pressed, rect, 1.0, false));
        assert!(state.viewport_pointer_event(&moved(820.0), rect, 1.0, true));
        assert_eq!(state.split, 0.75);
        assert!(state.viewport_pointer_event(&released, rect, 1.0, true));
        assert!(!state.dragging);
        state.viewport_pointer_event(&moved(840.0), rect, 2.0, false);
        assert!(state.viewport_pointer_event(&pressed, rect, 2.0, false));
        assert!(state.viewport_pointer_event(&moved(1500.0), rect, 2.0, false));
        assert_eq!(state.split, 1.0);
        state.viewport_pointer_event(&WindowEvent::Focused(false), rect, 2.0, false);
        assert!(!state.dragging);
        button(&mut state, &context, "Compare");
        button(&mut state, &context, "Compare");
        assert_eq!(state.split, 0.5);
        button(&mut state, &context, "Calculate RMSE");
        assert!(state.calculate);
        let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
        state.prepare(
            &mut graph,
            vk::Extent2D {
                width: 8,
                height: 8,
            },
        )?;
        drop(graph);
        let start = std::time::Instant::now();
        while state.analyzer.rmse_pending() {
            state.analyzer.poll_rmse()?;
            anyhow::ensure!(start.elapsed().as_secs() < 10, "RMSE readback timed out");
            std::thread::yield_now();
        }
        assert_eq!(state.analyzer.rmse_result().unwrap().value, 0.5);
        button(&mut state, &context, "Live view");
        assert!(!state.compare);
        assert_eq!(state.viewport, ImageSource::Live);
    }
    gpu.wait_idle()?;
    drop(gpu);
    anyhow::ensure!(
        instance.validation_errors().is_empty(),
        "Analyze UI validation: {:?}",
        instance.validation_errors()
    );
    Ok(())
}
