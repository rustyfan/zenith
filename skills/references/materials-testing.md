# Material test scene

Zenith's built-in [Materials · Lit](../../zenith-sandbox/examples/support/materials.rs) scene shows how roughness and metalness affect highlights and reflections. Its 18 spheres share one base color and use the Lit model (`ShadingModel::Opaque`).

- **Six columns, left to right** — Roughness 0, 0.2, 0.4, 0.6, 0.8 and 1.
- **Three rows, top to bottom** — Metallic 0, 0.5 and 1.
- **Lighting and display** — White directional light and procedural studio IBL at intensity 1 each, multiple scattering enabled, exposure 1, ACES tone mapping and sRGB display.

## Opening the scene

From the workspace root, `cargo run -p zenith-sandbox --example world` opens the viewer. The scene is under **Controls → Scene → Materials · Lit**. **Render mode** offers **Raster** and, on supported devices, **Path tracing**. **Reset Lit camera and lighting** restores the standard view.

The [path tracing CLI](../../docs/cli.md#path-tracing) also renders the scene without a window. Both `--model lit` and `--model all` currently select the same Lit grid.

```powershell
cargo run -p zenith-sandbox --example path_tracing -- capture --scene materials --model lit
cargo run -p zenith-sandbox --example path_tracing -- measure --scene materials --model lit --gpu-time
```

## Outputs and metrics

Each run writes to `target/path-tracing/<run-id>/` by default. `run.json` records scene settings and individual sphere parameters in `grid.cells`. `capture` produces a display preview (`capture.bmp`) and linear HDR image (`capture.pfm`).

`measure` records individual trials in `trials.csv` and summarizes the whole frame by samples per pixel (SPP) in `metrics.csv`. With GPU timestamp support, `--gpu-time` records path tracing time in milliseconds per trial.

| Metric | Meaning |
| --- | --- |
| `rmse` | Root mean squared error against the reference image in linear HDR RGB. |
| `variance` | Average per-channel pixel variance across trials. |
| `gpu_ms` | Path tracing time per trial in `trials.csv` with `--gpu-time`. |

At each SPP, MSE is `rmse²` and mean GPU time in seconds is `t = mean(gpu_ms) / 1000`. The derived Monte Carlo and MSE efficiencies are `1 / (variance × t)` and `1 / (MSE × t)`, respectively. Higher is better.
