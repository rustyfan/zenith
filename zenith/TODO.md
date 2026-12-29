# Zenith engine TODO

**First experiment.** Which neural material backend, if any, improves on scalar FP32 inference time while keeping color and roughness errors within the chosen tolerances?

AI should be able to design, run, revise, and explain the comparison from a terminal. A reviewer should be able to challenge the conclusion from the saved data alone.

## P0 — Complete one reproducible comparison from the CLI

### Discover and run

- [x] Add a headless entry point alongside [windowed launch](src/lib.rs). Reuse [EngineArgs](../zenith-core/src/cli.rs) and run a complete comparison without opening a window or answering prompts.
- [x] Expose [searchable tool names and descriptions](../docs/cli.md). Include inputs, outputs, units, ranges, defaults, prerequisites, side effects, and a runnable example for each command.
- [x] Return versioned JSON on stdout, diagnostics on stderr, and stable exit codes. Test invalid options, missing assets, unsupported hardware, and failed runs.
- [ ] Extend the [adapter capability report](../zenith-rhi/examples/capabilities.rs) with available inference backends and reasons for exclusions. Fail explicitly if the requested candidate is unavailable.

### Compare implementations

- [ ] Define a small experiment file with the question, prediction, baseline, candidate, controlled inputs, metrics, budget, and acceptance criteria. Add a dry run that shows the resolved configuration and differences.
- [x] Adapt [neural material validation](../zenith-sandbox/examples/support/neural_material_validation.rs) to compare scalar FP32 with a supported alternative using identical weights, UV samples, and output sizes. Preserve the existing validation cases.
- [ ] Report per-channel RGB and roughness errors against CPU inference separately from reconstruction errors against the target material. Include maxima and their texel coordinates.
- [ ] Reuse the [benchmark runner](../scripts/benchmark-cpu.ps1) approach to warm up, alternate A/B order, and repeat trials. Store individual GPU pass times and end-to-end times separately. Record profiling, validation, and readback overhead.
- [ ] Extend [paired analysis](../scripts/analyze-cpu-bench.py) to GPU measurements. Report absolute and relative changes, independent pair counts, and uncertainty. Flag missing pairs or insufficient evidence for a speedup.

### Audit and repeat

- [ ] Give every run a unique directory and ID. Save resolved inputs, Git revision and local changes, shader and model identities, asset versions, build settings, toolchain, device, driver, and random seeds where applicable.
- [ ] Preserve raw outputs, per-trial samples, logs, and completion status. Keep partial and failed runs inspectable and exclude them from successful comparisons.
- [ ] Expose run, compare, and replay as independent commands. Accept saved run IDs so a reviewer can query a measurement or rerun just one variant.
- [ ] Produce a short comparison table with units, trade-offs, counterexamples, and limitations. Show the design difference, prediction, and observed outcome together. Link each claim to its source data and replay command.
- [ ] Label AI recommendations separately from reviewer decisions. Leave the decision open until the reviewer provides one, even if a candidate wins every measured metric.
- [ ] Test the full path with a saved fixture. Recompute the comparison without a GPU, then rerun on supported hardware and check numerical tolerances. Detect missing inputs, changed versions, and mismatched controls.

## P1 — Reuse experiments and reduce iteration cost

### Control the engine and extend tools

- [ ] Expose scene, camera, renderer, shader, and parameter state through the CLI. Support load, inspect, set, save, restore, pause, step, resume, and stop. Report the effective state after each operation.
- [ ] Record parameter edits and capture requests as replayable commands. Verify that equivalent CLI and viewer actions produce the same effective inputs and outputs within tolerance.
- [ ] Support queued experiments, parameter sweeps, and single-factor ablations. Preview the run count and cost, limit time and samples, cancel or resume work, and retry only failed variants.
- [ ] Add a minimal example of a tool with typed inputs, outputs, a command, and a fixture. Verify an AI can find, add, change, test, replace, and remove it without editing unrelated tools.
- [ ] Demonstrate composition by adding one offline metric and one data producer independently. Reuse the same measurement code from the CLI, tests, and any existing viewer.

### Make captures comparable

- [ ] Extend [SnapshotMetadata](../zenith-renderer/src/analyze/snapshot.rs) with scene and asset identity, lighting, materials, shader generation, algorithm settings, sampling history, and color space. Persist HDR data and display images beyond the in-memory slots.
- [ ] Give [AnalyzeUi](../zenith-sandbox/examples/support/analyze.rs) and [Analyzer](../zenith-renderer/src/analyze/mod.rs) one default A/B selection for display and measurement. Label explicit overrides, freeze live inputs for measurement, and test slot replacement.
- [ ] Validate dimensions, camera, frame, sample budget, exposure, and units as appropriate for the metric. Distinguish intended variations from confounders and show the exact mismatches.
- [x] Reuse [linear RGB RMSE](../zenith-renderer/src/analyze/rmse.rs) in the [path tracing example](../zenith-sandbox/examples/path_tracing.rs). Test equal, mismatched, empty, and nonfinite inputs against known results.
- [ ] Export pixel, region, and whole-image comparisons with signed, absolute, and relative differences, MAE, RMSE, and peak error. Define how zero denominators, masks, and invalid samples affect the result.

### Validate scientific claims

- [ ] Support three benchmark questions. Compare cost at equal work, error at equal time, and time to reach equal quality. Report when a target is unreachable within budget.
- [ ] Separate quick convergence checks from independent reference measurements. Add independent sample streams to [path tracing](../content/shaders/path_tracing.slang), run multiple seeds, and record reference quality and sample overlap.
- [ ] Export error versus samples and time, bias estimates, variance, and convergence rates for the existing sphere, white furnace, and room scenes. Flag regressions on held-out scenes.
- [ ] Report counts, mean, median, standard deviation, percentiles, histograms, and paired effect sizes. Test confidence intervals and optional hypothesis tests on known datasets using independent runs as the sampling unit.
- [ ] Turn [BxDF checks](../zenith-renderer/src/bxdf_tests.rs) and [energy tests](../zenith-renderer/src/ibl/tests/energy.rs) into repeatable sweeps over roughness, metallic fraction, refractive index, and angles. Report reciprocity, conservation, white furnace response, and lobe integrals separately.
- [ ] Export lighting components, per-bounce contributions, sample directions, and expected PDFs. Check direct versus indirect lighting and measured sampling distributions against their expected CDFs.

### Shorten feedback cycles

- [ ] Test [shader reload](../zenith-rhi/src/shader_reload.rs) across successful edits, compile failures, and recovery. Preserve camera, selections, and valid captures. Expose the active generation so a failed edit cannot pass as a new result.
- [ ] Invalidate only affected outputs. Verify that changing a palette redraws the view, changing a region recomputes metrics, and changing lighting restarts affected rendering. Mark stale outputs and record cache hits.
- [ ] Keep intermediate data on the GPU when practical. Compare GPU reductions and asynchronous readback against the CPU reference for accuracy, transfer volume, and stalls.
- [ ] Correlate CPU profiles, GPU pass timings, allocations, memory peaks, bandwidth, resource lifetimes, and synchronization waits by frame. Measure profiling overhead with instrumentation enabled and disabled.
- [ ] Establish cold and warm baselines for incremental builds, edit-to-feedback latency, and time to a reviewable A/B result. Track median and tail latency, AI calls, context usage where available, retries, manual steps, and files touched per tool change.

### Retain what people learn

- [ ] Index experiments locally by question, variant, revision, and finding. Reopen a result, fork its configuration, and show differences from its parent without overwriting either run.
- [ ] Save the reviewer's preference, rejected alternatives, counterexamples, and conditions that would change the decision. Let a later experiment confirm or challenge a prior finding.
- [ ] Export a Markdown report with its artifacts, annotations, and replay instructions. Move the bundle and verify that its relative links still work.
- [ ] Turn a reviewed finding into a regression fixture with an explicit tolerance. Demonstrate both a passing implementation and a controlled failure.

## P2 — Extend the toolkit for specific research questions

Pick a task when a real experiment needs it. Start with data that the CLI can export and a reviewer can inspect. Add interactive controls only where they help resolve a question.

### Specialized analysis

- [ ] Add PSNR, SSIM, LDR-FLIP, and HDR-FLIP to offline comparison. Record input range, color transform, exposure, and viewing assumptions. Test against known image pairs.
- [ ] Compare fixed camera paths for flicker, ghosting, and temporal stability. Export frame differences, spatial and temporal spectra, and filtered signals for selected regions.
- [ ] Add numerical integration, differentiation, interpolation, fitting, and root finding for measured curves. Check each operation against an analytic example with a documented tolerance.
- [ ] Estimate parameter sensitivity from local perturbations. Search parameter ranges and report the Pareto frontier for quality, time, and memory with links to the underlying runs.
- [ ] Check normals, tangents, curvature, and mesh density. Relate anomalous regions to the source geometry, shading model, and material parameters.
- [ ] Measure HDR luminance distributions, exposure response, and clipping. Compare histograms before and after tone mapping using the same capture.

### Review and explanation

- [ ] Generate side-by-side images, overlays, signed differences, error heatmaps, region crops, and parameter grids. Include scales, units, and run IDs. Reuse the existing split view and add synchronized blink comparison when needed.
- [ ] Render scalar fields, contours, vector fields, streamlines, and matrix heatmaps from recorded data. Include plots of functions, surfaces, and polar BRDF lobes alongside the sampled values.
- [ ] Generate distribution, box, time-series, scatter, correlation, and convergence plots. Show uncertainty and sample counts, and expose the raw rows behind an outlier.
- [ ] Export resource and timing hierarchies as trees or treemaps and render pass dependencies as a graph. Select a pass to inspect resource lifetimes and waits.
- [ ] Add overlays for points, lines, arrows, coordinate axes, bounds, meshes, point clouds, volumes, and slices. Verify coordinate transforms with a known scene.
- [ ] Inspect buffers, textures, G-buffer channels, depth, shadow maps, and intermediate passes. Trace a selected pixel to material values, hit positions, normals, reflection and refraction rays, sampling hemispheres, and per-bounce lighting.
- [ ] Link picking, probing, region selection, zoom, filtering, and camera motion across A/B images and plots. Show raw values and sample counts for a selection and support reset and undo.
- [ ] Record time-stamped data and parameter changes. Scrub a synchronized timeline, bookmark a frame, annotate a region, and restore the same view after reopening an experiment.
- [ ] Export a portable interactive report with linked results, saved view state, and a static fallback. Verify that a reviewer can inspect it without rebuilding Zenith.

### AI model experiments

- [ ] Generate, sample, label, version, and split material datasets. Record seeds and verify that held-out inputs remain separate from training.
- [ ] Exchange tensors with Python tools, preserving shape, stride, type, device, and channel meaning. Validate a round trip with a known tensor before optimizing GPU transfers.
- [ ] Extend the [neural material training example](../scripts/train-neural-material.rs) with configurable losses, optimizers, training curves, and resumable checkpoints. Compare resumed and uninterrupted runs.
- [ ] Benchmark batched CPU and GPU inference across precisions and supported [backends](../zenith-renderer/src/neural_material.rs). Report model size, throughput, latency, memory, and held-out quality. Isolate precision from backend effects where possible.
- [ ] Export selected weights, activations, gradients, and features for failed samples. Connect them to reconstruction errors and compare checkpoints on identical inputs.
- [ ] Prototype differentiable parameter fitting on a known material. Compare gradients to finite differences and check whether the fitted parameters reproduce held-out views.

### Optional integrations

- [ ] If a research client needs MCP, expose the existing tool descriptions and commands through an adapter. Test that CLI and MCP return the same values, errors, and artifact IDs.
- [ ] If scene variants require frequent component changes, compare a small ECS prototype with the existing scene representation. Measure change scope, iteration time, and runtime cost before adopting it.
