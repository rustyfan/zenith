# Path tracing material comparisons

For every shading model change, run the complete `materials` sweep before editing and again after the change. This includes material parameter decoding, BRDF evaluation, sampling and energy compensation. Use the [engine measurement principles](../1.principle.md#engine-measurements) and [path tracing CLI](../../docs/cli.md#path-tracing).

## Coverage

`--model all` currently renders one Lit page (`ShadingModel::Opaque`). Inspect all 18 spheres. Roughness increases from left to right through 0, 0.2, 0.4, 0.6, 0.8 and 1. Metallic increases from top to bottom through 0, 0.5 and 1. Use `grid.cells` in `run.json` for the exact row, column, center and input values.

Keep the [standard scene](../../zenith-sandbox/examples/support/materials.rs) fixed. It uses a white directional light and procedural studio IBL, each at intensity 1, multiple scattering enabled, exposure 1 and ACES with sRGB display encoding. The camera fits the grid to the aspect ratio. Use **Materials · Lit** and **Reset Lit camera and lighting** in `world` for interactive inspection.

For ClearCoat, Hair or other models outside this grid, run the Lit sweep for shared regressions and add tests specific to the affected model. State the coverage limit. The lower-level BxDF tests run with `cargo test --locked -p zenith-renderer --lib bxdf_tests:: -- --include-ignored --test-threads=1`.

## Matched runs

Run this block from the workspace root on each revision. Change `before` to `after` for the candidate. The output directories must be new or empty. Keep the run IDs and record the revision and any local changes with the results.

```powershell
$variant = 'before'
$root = "target/materials-comparison/$variant"
$env:ZENITH_SHADER_DEBUG = '0'
$scene = @('--scene', 'materials', '--model', 'all', '--width', '320', '--height', '180', '--first-sample', '0', '--max-bounces', '8')
cargo run --locked -q -p zenith-sandbox --example path_tracing -- capture @scene --spp 16 --output "$root/capture"
if ($LASTEXITCODE -ne 0) { throw 'Material capture failed' }
cargo run --locked -q -p zenith-sandbox --example path_tracing -- measure @scene --spp 16,32,64,128 --trials 8 --reference-spp 4096 --output "$root/measure"
if ($LASTEXITCODE -ne 0) { throw 'Material measurement failed' }
```

1. Check both manifests for matching device, driver, build and shader settings, validation, dimensions, model, grid, camera, lights, exposure, tone mapping, bounce budget, sampler, seed and sample ranges. Record any intentional difference. Verify the first 16 SPP trial reproduces the capture PFM within each run. Use fresh outputs if controls differ.
   - For randomized Sobol, use independent scrambles across trials and the reference. Replay each image with its own seed and sample range from `trials.csv` or `run.json`. Match `--environment-mis on|off` across runs unless comparing that estimator. Use `off` when the manifest lacks `environment_mis`. For runs predating the sampler option also set `--sampler pcg --seed 0`. For equal-time comparisons, measure both variants with `--gpu-time` and compare the recorded path tracing pass times.
2. Run [`path_tracing compare --baseline <before.pfm> --candidate <after.pfm>`](../../docs/cli.md#path-tracing) for matched captures and high-SPP references. Compare corresponding cells at the same SPP for changes to brightness, color, highlights and noise. Check the whole grid, including the smooth, rough, dielectric and metallic limits. Capture a higher-SPP BMP on both revisions if the preview is too noisy.
3. Report before and after images, per-SPP RMSE and variance from `metrics.csv`, deltas, visible regressions and a conclusion against the acceptance criteria. These statistics cover the whole linear HDR frame. Each run has its own disjoint reference, so lower error alone cannot establish unchanged appearance. Inspect `trials.csv` for outliers. If results are inconclusive, say so and repeat both variants with matched additional sample ranges.
4. Keep the manifests, raw images, CSVs and test results together. Mark missing runs unverified. If further engine data or calculations are needed, extend the shared engine API first.
