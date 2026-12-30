# Zenith CLI

Run from the workspace root. Use [`path_tracing`](#path-tracing) to capture frames or measure RMSE and variance. Use `neural_material` to inspect the learned material, compare one GPU backend with scalar FP32, or validate every enabled backend. Find other tools in the [example index](testing.md#when-to-run-another-example).

## Quick start

```powershell
cargo run -q -p zenith-sandbox --example neural_material -- --help
cargo run -q -p zenith-sandbox --example neural_material -- help compare
cargo run -q -p zenith-sandbox --example neural_material -- help validate
```

Use `-h` for a summary and `--help` for examples. Help and version output need no GPU, shader compiler or display.

For inference, install Slang and a Vulkan 1.3 driver that supports the selected [graphics mode](../zenith-rhi/src/device.rs). The model weights are bundled. Keep `content/shaders/` available at runtime.

## Command line

```text
neural_material [OPTIONS]
neural_material [OPTIONS] compare <BACKEND>
neural_material [OPTIONS] validate
neural_material help [compare|validate]
```

Cargo reads everything before `--`. Put engine options **after** that separator and **before** the command. On the Cargo side, `-q` hides build progress, `--locked` preserves the lockfile and `--release` optimizes the build. Use `--no-default-features` to omit the viewer. That build requires a command.

| Argument | Values and behavior |
| --- | --- |
| `-h`, `--help` | Show a summary or detailed help. Append either flag to `compare` or `validate` for that command. |
| `-V`, `--version` | Print the tool name and version. |
| `-l`, `--log-level <LOG_LEVEL>` | Choose `trace`, `debug`, `info` (default), `warn`, `error` or `off`. `RUST_LOG` can override log filters. Explicit error messages still go to stderr. |
| `--graphics-mode <GRAPHICS_MODE>` | Choose `full` or `capture`. The flag overrides `ZENITH_GRAPHICS_MODE`, which defaults to `full`. Capture disables the cooperative backends. |
| `compare <BACKEND>` | Required candidate, one of `cooperative-vector` (FP16), `cooperative-matrix` (KHR) or `cooperative-matrix2` (NV). No fallback. |
| `validate` | Takes no arguments. Tests scalar FP32 and every cooperative backend enabled on this device in the selected mode. |

## Compare one backend

```powershell
cargo run --locked -q -p zenith-sandbox --release --no-default-features --example neural_material -- --graphics-mode full compare cooperative-vector
```

Requires full mode, GPU timestamps and support for the candidate. The command runs without a window. It writes one [JSON v1 document](../zenith-sandbox/schemas/neural-material-compare.v1.json) to stdout and diagnostics to stderr. To save the result, append `> comparison.json`. This replaces that file.

Read `schema_version`, `command`, `run_id` and `status` first. On success, `result` records the device, build, controls, limits and paired measurements. On failure, read `error.code` and `error.message`.

Each entry in `result.cases` pairs `baseline` and `candidate` at the same texel centers and size (1×1, 19×7 or 256×256), using the same source weights. All error metrics combine normalized RGB and roughness in [0, 1].

| Field | Interpretation |
| --- | --- |
| `gpu_ms` | GPU inference time in milliseconds, excluding readback. |
| `gpu_delta_ms` | Candidate minus baseline in milliseconds. A negative value means the candidate took less time in this trial. |
| `cpu_rmse`, `max_cpu_error` | Root mean square and maximum absolute error against CPU inference. Must be below 0.003 and 0.025, respectively. |
| `reference_rmse` | Reconstruction error against the procedural target. Must be below 0.035. |

The baseline runs first, once per size, followed by one candidate run. Treat the result as exploratory. A single pair cannot establish a repeatable speedup.

| Exit | Comparison status or error | Next step |
| --- | --- | --- |
| 0 | `ok` | Inspect the paired measurements. |
| 1 | `run_failed` | Read stderr for configuration, compilation or quality failures. |
| 2 | `invalid_arguments` | Check option order and the candidate name with `help compare`. |
| 3 | `missing_input` | Check the working directory and missing shader path. |
| 4 | `unsupported_hardware` | Check the adapter, graphics mode, timestamps and backend support. |

## Validate all enabled backends

```powershell
cargo run -q -p zenith-sandbox --example neural_material -- -l info validate
```

Runs the same three sizes and quality checks without a window. Requires GPU timestamps and `VK_LAYER_KHRONOS_validation`, even with `ZENITH_VALIDATION=0`. It prints text and overwrites `target/neural-material/validation.csv` and one 1280×720 BMP per enabled backend. A failed run can leave partial files. Check the exit status before using them.

## Open the viewer

```powershell
cargo run -q -p zenith-sandbox --example neural_material
```

With the default `ui` feature and no command, a window shows the procedural target on the left and the reconstruction on the right. Use **Inference** to switch backends or **Reconstruction error ×12** to inspect differences.

## Path tracing

Run these commands without a window. Rendering requires Slang, `content/shaders/` and a Vulkan ray tracing device in `full` graphics mode. Use `help capture`, `help measure` or `help compare` after `--` to inspect the options without a GPU.

```powershell
cargo run -q -p zenith-sandbox --example path_tracing -- capture --scene materials --model lit --spp 16
cargo run -q -p zenith-sandbox --example path_tracing -- measure --scene materials --model all --spp 16,32,64,128 --trials 8 --reference-spp 4096
cargo run -q -p zenith-sandbox --example path_tracing -- measure --scene materials --model all --sampler pcg --seed 0 --gpu-time
cargo run -q -p zenith-sandbox --example path_tracing -- validate
```

`capture` and `measure` write `run.json` and print the same run metadata and artifact paths to stdout. Check the exit code before using the files. Failed runs can leave partial output.

| Option | Values and defaults |
| --- | --- |
| `--scene` | `materials` (default), `room` (colored room), `living-room-2` or `cerberus`, each with a fixed camera and lighting |
| `--model` | Only for `materials`. Choose `lit` (default) or `all` for the complete sweep. Both produce one Lit page today. |
| `--width`, `--height` | Positive pixel dimensions, default 320 × 180 |
| `--max-bounces` | 1–8, default 8 |
| `--first-sample` | Zero-based starting index, default 0. All sample indices must fit in `u32`. |
| `--sampler` | `sobol` (default, Owen-scrambled) or `pcg` (original sampler). Use `--sampler pcg --seed 0 --environment-mis off` for captures predating the sampler option. |
| `--environment-mis` | `on` (default) or `off`. On adds one sky sample at each surface bounce and combines it with BxDF sampling using MIS. Off replays the previous BxDF-only sky estimator. The camera background and directional light are unchanged. |
| `--seed` | Unsigned 32-bit seed, default 0. For measurements this is the initial seed. |
| `--gpu-time` | `measure` only, off by default. Requires GPU timestamps. Sums the `path_tracing` passes in milliseconds for each trial, excluding image readback and file output. |
| `--spp` | Samples per pixel. `capture` takes one positive integer (default 16). `measure` takes distinct positive integers (default `16,32,64,128`). |
| `--trials`, `--reference-spp` | `measure` only. At least 2 trials per level (default 8) and a positive reference SPP (default 4096). |
| `--output` | New or empty directory, default `target/path-tracing/<run-id>/` |

The [standard material grid](../skills/references/path-tracing-materials.md) displays 18 Lit spheres. Left to right, roughness is 0, 0.2, 0.4, 0.6, 0.8 and 1. Top to bottom, metallic is 0, 0.5 and 1. Directional light and studio IBL each have intensity 1. Multiple scattering is enabled, exposure is 1 and tone mapping is ACES. See `run.json` for camera, lighting, post-processing and individual `grid.cells` values. For a detailed preview add `--width 960 --height 540 --spp 4096` to `capture` in place of the default sample count.

In `cargo run -p zenith-sandbox --example world`, open **Controls**, select **Materials · Lit** and **Path tracing**, then use **Reset Lit camera and lighting** to restore the standard view. The two procedural scenes need no external models. `living-room-2` and `cerberus` need their glTF assets under `mesh/` and `texture/minedump_flats_4k.hdr` in `ZENITH_CONTENT` (default `content/`). The asset cache defaults to `asset/` and can be set with `ZENITH_ASSET_CACHE`.

`capture.pfm` stores linear HDR RGB as little-endian 32-bit floats, bottom row first. `capture.bmp` shows the same frame after tone mapping and sRGB encoding.

**Measure.** The engine computes both metrics on linear HDR RGB before exposure and tone mapping. `metrics.csv` reports RMSE and variance per SPP level. RMSE pools squared errors against `reference.pfm` over all trials, pixels and RGB channels before taking the square root. Variance averages the per-pixel, per-channel sample variances across trials (divisor N − 1).

Trials use disjoint sample ranges in SPP list order. The reference follows all trials. Each Sobol trial and the reference use a separate scramble. Its seed equals the initial seed plus the sample offset from the start of the run, wrapping at 2³². PCG keeps the same seed for all ranges. Splitting a single image across GPU dispatches preserves its seed.

`trials.csv` records each trial's starting index, RMSE, PFM path, seed, mean linear luminance and optional `gpu_ms`. To reproduce a trial with `capture`, match the scene, dimensions, bounce limit, shader settings and `--sampler` in `run.json`. Set `--environment-mis on` when `environment_mis` is true and `off` when false or absent. Pass that row's `--first-sample`, `--spp` and `--seed`. To reproduce the reference, use the corresponding values in `run.json` under `reference`.

To compare two existing [material captures](../skills/references/path-tracing-materials.md#matched-runs), check the settings and sample ranges in both manifests, then run the following command.

```powershell
cargo run --locked -q -p zenith-sandbox --example path_tracing -- compare --baseline target/materials-comparison/before/capture/capture.pfm --candidate target/materials-comparison/after/capture/capture.pfm
```

`compare` prints the paths, dimensions, linear HDR RGB RMSE and both images' mean linear luminance as JSON on stdout. It runs without a GPU and leaves both inputs untouched. It requires matching dimensions and Zenith's little-endian RGB PFM format with scale `-1.0`. It rejects malformed or nonfinite images. It does not check scene or sampling metadata.

`validate` or no subcommand checks progressive Lit convergence at 16, 128 and 512 SPP and indirect light in the colored room at one and eight bounces. It requires Vulkan validation and GPU timestamps, and overwrites the reference captures in `ZENITH_PATH_TRACING_DIR` or `target/path-tracing-validation/`.

## Environment overrides

| Variable | Default and effect |
| --- | --- |
| `ZENITH_ADAPTER` | First compatible adapter. Supply a case-insensitive substring of its name. |
| `ZENITH_SLANGC`, `SLANG_DIR` | An explicit compiler path takes precedence over the SDK's `bin/slangc`. With neither set, Zenith looks for `slangc` on `PATH`. |
| `VK_LAYER_PATH` | Set the directory containing the validation layer manifest if the Vulkan loader cannot find it. |
| `ZENITH_VALIDATION` | `1` requests Vulkan validation, `0` disables it. Defaults to on in debug and off in release. Check `result.device.vulkan_validation` for neural material comparisons or `vulkan_validation` in path tracing `run.json`. |
| `ZENITH_SHADER_DEBUG` | `1` builds debug shaders, `0` optimizes them. Defaults to the build's debug assertion setting. |
| `ZENITH_SHADER_CACHE` | Cache directory, default `asset/shaders/`. Set to `0` to disable it. |
| `ZENITH_SHADER_DUMP_DIR` | Unset by default. Set a directory to write SPIR-V and compiler diagnostics. |

Viewer-only settings are off by default. Set `ZENITH_TEST_FRAMES` to a positive frame count to exit automatically. Setting `ZENITH_TEST_RESIZE` exercises resizing and setting `ZENITH_PROFILE` enables GPU timing. Set `ZENITH_STARTUP_PROFILE` to a CSV path to record startup.

For development, use the [test checklist](testing.md) to select the examples affected by a change.
