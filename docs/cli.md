# Zenith CLI

Use `neural_material` to inspect the learned material, compare one GPU backend with scalar FP32, or validate every enabled backend. Run from the workspace root. Find other tools by name or task in the [example index](testing.md#when-to-run-another-example).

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

## Environment overrides

| Variable | Default and effect |
| --- | --- |
| `ZENITH_ADAPTER` | First compatible adapter. Supply a case-insensitive substring of its name. |
| `ZENITH_SLANGC`, `SLANG_DIR` | An explicit compiler path takes precedence over the SDK's `bin/slangc`. With neither set, Zenith looks for `slangc` on `PATH`. |
| `VK_LAYER_PATH` | Set the directory containing the validation layer manifest if the Vulkan loader cannot find it. |
| `ZENITH_VALIDATION` | `1` requests Vulkan validation, `0` disables it. Defaults to on in debug and off in release. Check `result.device.vulkan_validation` for the effective state. |
| `ZENITH_SHADER_DEBUG` | `1` builds debug shaders, `0` optimizes them. Defaults to the build's debug assertion setting. |
| `ZENITH_SHADER_CACHE` | Cache directory, default `asset/shaders/`. Set to `0` to disable it. |
| `ZENITH_SHADER_DUMP_DIR` | Unset by default. Set a directory to write SPIR-V and compiler diagnostics. |

Viewer-only settings are off by default. Set `ZENITH_TEST_FRAMES` to a positive frame count to exit automatically. Setting `ZENITH_TEST_RESIZE` exercises resizing and setting `ZENITH_PROFILE` enables GPU timing. Set `ZENITH_STARTUP_PROFILE` to a CSV path to record startup.

For development, use the [test checklist](testing.md) to select the examples affected by a change.
