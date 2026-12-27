use super::*;
use zenith_core::camera::Camera;
use zenith_rendergraph::ResourceCache;
use zenith_rhi::{vk, Access, Instance, MemoryDomain, TextureDesc};

fn capture(
    analyzer: &mut Analyzer,
    gpu: &Arc<Gpu>,
    descriptors: &Arc<Descriptors>,
    cache: &mut ResourceCache,
    value: f32,
    width: u32,
    format: vk::Format,
) -> Result<usize> {
    let mut graph = RenderGraphBuilder::new(gpu, descriptors, cache)?;
    let hdr = graph.create_image(TextureDesc::color(width, 8, format))?;
    let display = analyzer.live_target(&mut graph, width, 8)?;
    graph.pass(
        "test_live",
        vec![
            hdr.write(Access::COPY_WRITE),
            display.write(Access::COPY_WRITE),
        ],
        move |ctx| {
            ctx.commands
                .clear_color(&ctx.image(hdr)?, [value, value, value, 1.0])?;
            ctx.commands
                .clear_color(&ctx.image(display)?, [value.min(1.0); 4])
        },
    )?;
    let slot = analyzer.capture(
        &mut graph,
        hdr,
        display,
        SnapshotMetadata {
            camera: Camera::default().view_data(),
            render_mode: crate::RenderMode::Raster,
            samples_per_pixel: 0,
            exposure: 1.0,
        },
    )?;
    graph.record()?.submit()?.wait(10_000_000_000)?;
    Ok(slot)
}

fn finish(analyzer: &mut Analyzer) -> Result<()> {
    let start = std::time::Instant::now();
    while analyzer.rmse_pending() {
        analyzer.poll_rmse()?;
        ensure!(start.elapsed().as_secs() < 10, "RMSE readback timed out");
        std::thread::yield_now();
    }
    Ok(())
}

fn read_pixels(mut graph: RenderGraphBuilder<'_>, output: ImageId) -> Result<Vec<u8>> {
    let extent = graph.image_desc(output)?.extent;
    let readback = graph.gpu().allocate(
        u64::from(extent.width) * u64::from(extent.height) * 4,
        MemoryDomain::Readback,
    )?;
    let target = graph.import_buffer(readback.clone());
    graph.pass(
        "test_readback",
        vec![
            output.read(Access::COPY_READ),
            target.write(Access::COPY_WRITE),
        ],
        move |ctx| {
            let region = vk::BufferImageCopy::default()
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(extent);
            unsafe {
                ctx.commands
                    .read_image(&ctx.image(output)?, &ctx.buffer(target)?, &[region])
            }
        },
    )?;
    graph.record()?.submit()?.wait(10_000_000_000)?;
    let mut pixels = vec![0; readback.size() as usize];
    readback.read(0, &mut pixels)?;
    Ok(pixels)
}

#[test]
#[ignore = "requires Vulkan validation, Slang, and a supported GPU"]
fn gpu_snapshots_comparison_and_rmse() -> Result<()> {
    std::env::set_current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let _ = zenith_core::log::initialize(zenith_core::log::LevelFilter::Info);
    let instance = Instance::new(&[], true)?;
    ensure!(
        instance.validation_enabled(),
        "analysis test requires Vulkan validation"
    );
    let gpu = Gpu::new(
        instance.clone(),
        std::env::var("ZENITH_ADAPTER").ok().as_deref(),
    )?;
    {
        let descriptors = Descriptors::new(&gpu, 128, 16)?;
        let mut analyzer = Analyzer::default();
        let mut cache = ResourceCache::default();
        let formats = [
            vk::Format::R16G16B16A16_SFLOAT,
            vk::Format::R32G32B32A32_SFLOAT,
        ];
        assert_eq!(
            capture(
                &mut analyzer,
                &gpu,
                &descriptors,
                &mut cache,
                0.0,
                8,
                formats[0]
            )?,
            0
        );
        assert_eq!(
            capture(
                &mut analyzer,
                &gpu,
                &descriptors,
                &mut cache,
                0.5,
                8,
                formats[1]
            )?,
            1
        );
        analyzer.request_rmse(&gpu, &descriptors, 0, 1)?;
        assert!(analyzer.request_rmse(&gpu, &descriptors, 1, 0).is_err());
        finish(&mut analyzer)?;
        assert_eq!(analyzer.rmse_result().unwrap().value, 0.5);
        analyzer.request_rmse(&gpu, &descriptors, 0, 1)?;
        assert!(!analyzer.rmse_pending());
        assert!(analyzer.request_rmse(&gpu, &descriptors, 0, 2).is_err());
        assert_eq!(analyzer.rmse_result().unwrap().value, 0.5);
        for (format, right, split, expected) in
            [vk::Format::R8G8B8A8_UNORM, vk::Format::R8G8B8A8_SRGB]
                .into_iter()
                .flat_map(|format| {
                    [
                        (format, Some(ImageSource::Snapshot(1)), 0.5, [0, 128]),
                        (format, Some(ImageSource::Live), 0.5, [0, 128]),
                        (format, Some(ImageSource::Live), 0.0, [128, 128]),
                        (format, Some(ImageSource::Live), 1.0, [0, 0]),
                        (format, None, 0.5, [0, 0]),
                    ]
                })
        {
            let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
            let output = graph.create_image(TextureDesc::color(16, 8, format))?;
            analyzer.present(&mut graph, output, ImageSource::Snapshot(0), right, split)?;
            let pixels = read_pixels(graph, output)?;
            assert!(pixels[0] <= 1);
            assert!(pixels[15 * 4] <= 1);
            let samples = if split == 0.0 { [9, 11] } else { [4, 11] };
            for (x, value) in samples.into_iter().zip(expected) {
                assert!(
                    (i32::from(pixels[x * 4]) - value).abs() <= 1,
                    "unexpected comparison pixel at {x}: {:?}",
                    &pixels[x * 4..(x + 1) * 4]
                );
            }
        }
        for format in [vk::Format::R8G8B8A8_UNORM, vk::Format::R8G8B8A8_SRGB] {
            for (split, center, border) in [(0.0, 2, 0), (0.5, 64, 62), (1.0, 125, 123)] {
                let mut graph = RenderGraphBuilder::new(&gpu, &descriptors, &mut cache)?;
                let live = analyzer.live_target(&mut graph, 128, 128)?;
                graph.pass(
                    "white_background",
                    vec![live.write(Access::COPY_WRITE)],
                    move |ctx| ctx.commands.clear_color(&ctx.image(live)?, [1.0; 4]),
                )?;
                let output = graph.create_image(TextureDesc::color(128, 128, format))?;
                analyzer.present(
                    &mut graph,
                    output,
                    ImageSource::Live,
                    Some(ImageSource::Live),
                    split,
                )?;
                let pixels = read_pixels(graph, output)?;
                assert_eq!(
                    pixels[(8 * 128 + center) * 4],
                    255,
                    "divider center at {split}"
                );
                assert_eq!(
                    pixels[(8 * 128 + border) * 4],
                    0,
                    "divider border at {split}"
                );
                assert_eq!(
                    pixels[(64 * 128 + center) * 4],
                    0,
                    "divider grip at {split}"
                );
            }
        }
        capture(
            &mut analyzer,
            &gpu,
            &descriptors,
            &mut cache,
            2.0,
            8,
            formats[0],
        )?;
        assert_eq!(analyzer.rmse_result().unwrap().value, 0.5);
        analyzer.request_rmse(&gpu, &descriptors, 1, 0)?;
        let first = Arc::downgrade(analyzer.snapshot(0).unwrap().display());
        for slot in 3..=SNAPSHOT_CAPACITY {
            assert_eq!(
                capture(
                    &mut analyzer,
                    &gpu,
                    &descriptors,
                    &mut cache,
                    slot as f32,
                    8,
                    formats[0]
                )?,
                slot % SNAPSHOT_CAPACITY
            );
        }
        assert_eq!(
            analyzer.snapshot(0).unwrap().id,
            SNAPSHOT_CAPACITY as u64 + 1
        );
        analyzer.poll_rmse()?;
        assert!(!analyzer.rmse_pending());
        assert!(analyzer.rmse_result().is_none());
        assert!(first.upgrade().is_some());
        analyzer.request_rmse(&gpu, &descriptors, 0, 1)?;
        finish(&mut analyzer)?;
        assert_eq!(
            analyzer.rmse_result().unwrap().value,
            SNAPSHOT_CAPACITY as f64 - 0.5
        );
        cache.clear();
        assert!(first.upgrade().is_none());
        capture(
            &mut analyzer,
            &gpu,
            &descriptors,
            &mut cache,
            0.0,
            16,
            formats[0],
        )?;
        assert!(analyzer.rmse_result().is_none());
        assert!(!analyzer.comparison_available(ImageSource::Snapshot(0), ImageSource::Snapshot(1)));
        assert!(analyzer.request_rmse(&gpu, &descriptors, 0, 1).is_err());
    }
    gpu.wait_idle()?;
    drop(gpu);
    ensure!(
        instance.validation_errors().is_empty(),
        "analysis validation: {:?}",
        instance.validation_errors()
    );
    Ok(())
}
