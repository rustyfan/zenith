# Choosing Zenith test examples

Start with the behavior that changed. Select the smallest check that can reveal a regression. Expand to other examples only when they exercise a different affected path.

## Neural material checklist

Use [`neural_material`](cli.md) for feature checks. Select the rows that apply.

- [ ] **Help, arguments or metric calculations** — Run the CPU tests below. For help changes, check `-h`, `--help`, `help compare` and `help validate` without a GPU. Check both feature configurations if the instructions depend on the viewer.
- [ ] **JSON, exit codes or backend selection** — Run the CLI checks below. They cover invalid arguments, missing inputs, unsupported hardware, runtime failure and three candidates. A hardware skip leaves that candidate unverified.
- [ ] **Inference shader or weights** — Run `compare` with the affected candidate. Check all three sizes against CPU inference and the procedural target. Run `validate` when changing the shared model, scalar baseline or capture path.
- [ ] **Viewer or display shader** — Open the viewer. Switch backends and inspect the error view. Run `validate` for changes shared with BMP capture.
- [ ] **Headless device lifetime** — Run `cargo test --locked -p zenith --test headless -- --ignored` for initialization, cleanup or retry changes. This requires Vulkan validation.

### CPU tests

```powershell
cargo test --locked -p zenith-sandbox --no-default-features --example neural_material
```

### CLI checks with Vulkan

Run from the workspace root with Slang, a compatible adapter and full graphics mode. PowerShell 7.4 or later also checks the [JSON schema](../zenith-sandbox/schemas/neural-material-compare.v1.json).

```powershell
cargo build --locked -p zenith-sandbox --no-default-features --example neural_material
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
$logs = New-Item -ItemType Directory -Force -Path target/validation/neural
& ./zenith-sandbox/tests/neural_material.ps1 -Logs $logs.FullName
```

## When to run another example

Run `cargo run -q -p <PACKAGE> --example <NAME>` and append any arguments after `--`. For example, `cargo run -q -p zenith-rhi --example capabilities` lists adapters. The sandbox binary uses `cargo run -p zenith-sandbox` without `--example`. Some standalone examples start work immediately and ignore `--help`.

| Changed behavior | Package and entry point | What to check |
| --- | --- | --- |
| Adapter enumeration | `zenith-rhi` · `capabilities` | Device and feature reporting |
| Vulkan commands and resources | `zenith-rhi` · `minimal_smoke` | GPU API contracts and resource lifetime |
| Swapchain | `zenith-rhi` · `minimal_window` | Present and resize |
| Render graph | `zenith-rendergraph` · `graph_smoke` | Dependencies, barriers and readback |
| Asset packaging | `zenith-asset` · `assets` | Run `cook <source> <cache> <paths...>` then `inspect <cache> <paths...>` with source-relative paths |
| Engine window loop | `zenith-sandbox` (binary) | Clear, present and exit |
| Basic drawing | `zenith-sandbox` · `triangle` | Raster pipeline and draw submission |
| Scene and interactive rendering | `zenith-sandbox` · `world` | Scene loading, interaction and resize with `ui` enabled |
| Shading model changes | `zenith-sandbox` · [standard material grid](../skills/references/path-tracing-materials.md) | Run `path_tracing` with `capture` and `measure` using `--scene materials --model all` before and after. Compare all 18 Lit cells under the same conditions. |
| PBR preview | `zenith-sandbox` · `pbr_preview` | Raster captures of the Lit grid by default. Optional arguments are `cerberus`, `closeup`, `furnace` (debug view) and `benchmark` |
| Path tracing | `zenith-sandbox` · [`path_tracing`](cli.md#path-tracing) | Use `capture` for BMP and HDR PFM, `measure` for linear RGB RMSE and variance, and `validate` for reference scenes. Match the sample range to check that a capture reproduces a trial PFM. |
| CPU measurements | `zenith-sandbox` · `cpu_benchmark` | Set `ZENITH_BENCH_OUTPUT` to a CSV path or use [benchmark-cpu.ps1](../scripts/benchmark-cpu.ps1) |

### Material and scene checks

Run from the workspace root with Vulkan validation, Slang, ray tracing and the assets for the [retained scenes](cli.md#path-tracing). These checks cover the grid, directional light and IBL, white furnace energy, CLI replay, scene switching and lower-level shading tests including ClearCoat and Hair.

```powershell
cargo test --locked -p zenith-sandbox --example path_tracing -- --include-ignored --test-threads=1
cargo test --locked -p zenith-sandbox --example world -- --include-ignored --test-threads=1
cargo test --locked -p zenith-renderer --lib bxdf_tests:: -- --include-ignored --test-threads=1
```

## Full regression

Use [validate-vulkan.ps1](../scripts/validate-vulkan.ps1) for broad changes to shared rendering infrastructure or release checks.

```powershell
pwsh -File scripts/validate-vulkan.ps1 -WindowTests
```

Omit `-WindowTests` to skip native UI and window runs. Use `-GraphOnly` for just the debug and release graph checks. `-Offline` uses Cargo's local cache. Supply `-SlangDir` and `-ValidationDir` to override the Slang SDK root and Vulkan validation layer directory.

The full window suite reports 38 steps on hardware supporting all candidates. It launches eight distinct Cargo examples and the sandbox binary. Builds, test groups, error cases, repeated profiles and resize runs account for the other steps. A Cargo test harness for an example runs its tests, while `cargo run --example` exercises its entry point.

Disabling `ui` removes `zenith-ui` and egui. The [engine](../zenith/Cargo.toml) still depends on `winit` and `zenith-asset`, so they contribute to build time. A CLI text change can be checked without opening windows or loading scenes.
