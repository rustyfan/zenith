use super::Gpu;
use super::pipeline_cache::{CachedPipeline, PipelineKey};
use super::shader_cache::{self, Cache, Compiled};
use anyhow::{Context, Result, ensure};
use ash::{vk, vk::TaggedStructure};
use std::ffi::CString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderStage {
    Vertex,
    Fragment,
    Compute,
    RayGeneration,
    Miss,
    ClosestHit,
    AnyHit,
    Intersection,
    Callable,
}

impl ShaderStage {
    pub(crate) fn ray_tracing_flag(self) -> Option<vk::ShaderStageFlags> {
        Some(match self {
            Self::RayGeneration => vk::ShaderStageFlags::RAYGEN_KHR,
            Self::Miss => vk::ShaderStageFlags::MISS_KHR,
            Self::ClosestHit => vk::ShaderStageFlags::CLOSEST_HIT_KHR,
            Self::AnyHit => vk::ShaderStageFlags::ANY_HIT_KHR,
            Self::Intersection => vk::ShaderStageFlags::INTERSECTION_KHR,
            Self::Callable => vk::ShaderStageFlags::CALLABLE_KHR,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Default)]
pub struct ShaderOptions<'a> {
    pub capabilities: &'a [&'a str],
    pub defines: &'a [(&'a str, &'a str)],
}

impl ShaderOptions<'_> {
    pub fn debug_from_env() -> Result<bool> {
        match std::env::var("ZENITH_SHADER_DEBUG").as_deref() {
            Ok("1") => Ok(true),
            Ok("0") => Ok(false),
            Err(std::env::VarError::NotPresent) => Ok(cfg!(debug_assertions)),
            _ => anyhow::bail!("ZENITH_SHADER_DEBUG must be 0 or 1"),
        }
    }
}

#[derive(Clone)]
pub struct Shader {
    pub(crate) code: Vec<u32>,
    pub(crate) stage: ShaderStage,
    pub(crate) entry: CString,
    pub(crate) heap_strides: (u64, u64),
    pub(crate) request: Option<Arc<super::shader_reload::CompileRequest>>,
    pub(crate) dependencies: Vec<PathBuf>,
    pub(crate) source: Option<Arc<super::shader_reload::Source>>,
    pub(crate) initial_watch: Option<super::shader_reload::Watch>,
}

pub(crate) struct Specialization {
    pub constants: Vec<(u32, u32)>,
    entries: Vec<vk::SpecializationMapEntry>,
    values: Vec<u32>,
}
impl Specialization {
    pub fn new(constants: &[(u32, u32)]) -> Result<Self> {
        ensure!(
            constants.len() <= u32::MAX as usize / 4,
            "too many specialization constants"
        );
        let mut constants = constants.to_vec();
        constants.sort_unstable_by_key(|v| v.0);
        ensure!(
            constants.windows(2).all(|p| p[0].0 != p[1].0),
            "duplicate specialization id"
        );
        let entries = constants
            .iter()
            .enumerate()
            .map(|(index, (id, _))| {
                vk::SpecializationMapEntry::default()
                    .constant_id(*id)
                    .offset(index as u32 * 4)
                    .size(4)
            })
            .collect();
        let values = constants.iter().map(|(_, value)| *value).collect();
        Ok(Self {
            constants,
            entries,
            values,
        })
    }
    pub fn info(&self) -> vk::SpecializationInfo<'_> {
        vk::SpecializationInfo::default()
            .map_entries(&self.entries)
            .data(bytemuck::cast_slice(&self.values))
    }
}

impl Shader {
    pub fn stage(&self) -> ShaderStage {
        self.stage
    }
}

impl Gpu {
    pub fn compile_shaders<const N: usize>(
        &self,
        requests: [(&str, &str, ShaderStage); N],
    ) -> Result<[Shader; N]> {
        compile_batch(&requests, |&(path, entry, stage)| {
            self.compile_shader(path, entry, stage)
        })
    }
    pub fn compile_shader(
        &self,
        path: impl AsRef<Path>,
        entry: &str,
        stage: ShaderStage,
    ) -> Result<Shader> {
        self.compile_shader_with_options(path, entry, stage, ShaderOptions::default())
    }

    pub fn compile_shader_with_options(
        &self,
        path: impl AsRef<Path>,
        entry: &str,
        stage: ShaderStage,
        options: ShaderOptions<'_>,
    ) -> Result<Shader> {
        ensure!(
            stage.ray_tracing_flag().is_none() || self.ray_tracing.is_some(),
            "ray tracing shaders require an enabled ray tracing pipeline device"
        );
        let heap_strides = self.descriptor_strides()?;
        let debug = ShaderOptions::debug_from_env()?;
        let reload = self.reload_service();
        let compiled = compile_shader_options(
            path.as_ref(),
            entry,
            stage,
            heap_strides,
            debug,
            options,
            reload.is_some(),
        );
        let Some(reload) = reload else {
            return compiled;
        };
        let shader = compiled.inspect_err(|error| {
            reload.failure(format!(
                "Shader compilation failed: {} ({entry}, {stage:?})\n{error:#}",
                path.as_ref().display()
            ));
        })?;
        reload.track_shader(shader)
    }
}

fn compile_batch<I: Sync, O: Send, const N: usize>(
    requests: &[I; N],
    compile: impl Fn(&I) -> Result<O> + Sync,
) -> Result<[O; N]> {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(N)
        .max(1);
    let results = std::thread::scope(|scope| {
        let jobs = requests
            .chunks(N.div_ceil(workers).max(1))
            .map(|chunk| {
                let compile = &compile;
                scope.spawn(move || chunk.iter().map(compile).collect::<Vec<_>>())
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .map_err(|_| anyhow::anyhow!("shader compilation worker panicked"))
            })
            .collect::<Vec<_>>()
    });
    let mut shaders = Vec::with_capacity(N);
    for result in results {
        shaders.extend(result?);
    }
    shaders
        .into_iter()
        .collect::<Result<Vec<_>>>()?
        .try_into()
        .map_err(|_| anyhow::anyhow!("shader batch length mismatch"))
}

#[cfg(test)]
fn compile_shader(
    path: &Path,
    entry: &str,
    stage: ShaderStage,
    heap_strides: (u64, u64),
    debug: bool,
) -> Result<Shader> {
    compile_shader_options(
        path,
        entry,
        stage,
        heap_strides,
        debug,
        ShaderOptions::default(),
        false,
    )
}

fn slang_path(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let text = path.to_str().context("non-UTF8 shader path")?;
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(path.to_owned())
}

fn compile_shader_options(
    path: &Path,
    entry: &str,
    stage: ShaderStage,
    heap_strides: (u64, u64),
    debug: bool,
    options: ShaderOptions<'_>,
    hot_reload: bool,
) -> Result<Shader> {
    let path = path
        .canonicalize()
        .with_context(|| format!("shader source {}", path.display()))?;
    let source_path = slang_path(&path)?;
    let entry_name = CString::new(entry).context("shader entry contains a NUL byte")?;
    ensure!(!entry.is_empty(), "shader entry is empty");
    let capture = heap_strides == (0, 0);
    ensure!(
        !capture || stage.ray_tracing_flag().is_none(),
        "ray tracing shaders are disabled in capture mode"
    );
    for stride in [heap_strides.0, heap_strides.1]
        .into_iter()
        .filter(|_| !capture)
    {
        ensure!(
            stride > 0 && stride <= i32::MAX as u64,
            "invalid shader descriptor stride"
        );
    }
    let compiler = std::env::var_os("ZENITH_SLANGC")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("SLANG_DIR").map(|dir| {
                PathBuf::from(dir).join("bin").join(if cfg!(windows) {
                    "slangc.exe"
                } else {
                    "slangc"
                })
            })
        })
        .unwrap_or_else(|| PathBuf::from("slangc"));
    let stage_name = match stage {
        ShaderStage::Vertex => "vertex",
        ShaderStage::Fragment => "fragment",
        ShaderStage::Compute => "compute",
        ShaderStage::RayGeneration => "raygeneration",
        ShaderStage::Miss => "miss",
        ShaderStage::ClosestHit => "closesthit",
        ShaderStage::AnyHit => "anyhit",
        ShaderStage::Intersection => "intersection",
        ShaderStage::Callable => "callable",
    };
    let mut command = Command::new(shader_cache::resolve_compiler(&compiler)?);
    command
        .arg(&source_path)
        .args(["-entry", entry, "-stage", stage_name])
        .args(["-target", "spirv", "-profile", "spirv_1_6"])
        .args([
            "-matrix-layout-column-major",
            "-fvk-use-scalar-layout",
            "-fvk-use-entrypoint-name",
        ])
        .args(["-warnings-as-errors", "38006"])
        .args(if debug {
            ["-O0", "-g3"]
        } else {
            ["-O3", "-g0"]
        })
        .arg("-I")
        .arg(
            source_path
                .parent()
                .context("shader source has no parent")?,
        )
        .args(["-o", "-"]);
    command
        .arg("-I")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders"));
    if capture {
        command.args(["-capability", "nonuniformqualifier", "-DZENITH_CAPTURE=1"]);
        if stage == ShaderStage::Fragment {
            command.arg("-DZENITH_FRAGMENT=1");
        }
    } else {
        command
            .args([
                "-capability",
                "spvDescriptorHeapEXT+nonuniformqualifier+spvRayQueryKHR",
            ])
            .arg("-spirv-resource-heap-stride")
            .arg(heap_strides.0.to_string())
            .arg("-spirv-sampler-heap-stride")
            .arg(heap_strides.1.to_string());
    }
    if stage.ray_tracing_flag().is_some() {
        command.args(["-capability", "spvRayTracingKHR"]);
    }
    for capability in options.capabilities {
        command.args(["-capability", capability]);
    }
    for (name, value) in options.defines {
        ensure!(
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "invalid shader define"
        );
        command.arg(format!("-D{name}={value}"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let root = std::env::var_os("ZENITH_SHADER_CACHE").unwrap_or_else(|| "asset/shaders".into());
    let cache_root = (root != "0").then(|| PathBuf::from(&root));
    let request = hot_reload.then(|| {
        Arc::new(super::shader_reload::CompileRequest::new(
            &command,
            &path,
            entry_name.clone(),
            stage,
            heap_strides,
            cache_root.clone(),
        ))
    });
    let initial_watch = request.as_ref().map(|request| {
        (
            SystemTime::now(),
            super::shader_reload::Watch::read(request, std::slice::from_ref(&path)),
        )
    });
    let compiled = compile_cached(&mut command, &path, cache_root.as_deref())?;
    let diagnostics = &compiled.diagnostics;
    if !diagnostics.trim().is_empty() {
        zenith_core::log::warn!("Slang {} ({entry}):\n{diagnostics}", path.display());
    }
    let code = ash::util::read_spv(&mut Cursor::new(&compiled.bytes))
        .with_context(|| format!("invalid Slang SPIR-V: {command:?}"))?;
    ensure!(code.len() >= 5, "truncated Slang SPIR-V header");
    if let Some(directory) = std::env::var_os("ZENITH_SHADER_DUMP_DIR") {
        let directory = PathBuf::from(directory);
        std::fs::create_dir_all(&directory)?;
        let mut hash = DefaultHasher::new();
        (&path, entry, stage, heap_strides, debug).hash(&mut hash);
        (options.capabilities, options.defines).hash(&mut hash);
        let output_path = directory.join(format!("shader-{:016x}.spv", hash.finish()));
        std::fs::write(&output_path, &compiled.bytes)?;
        std::fs::write(
            output_path.with_extension("txt"),
            format!("{command:?}\n{diagnostics}"),
        )?;
        zenith_core::log::debug!("Shader dump: {}", output_path.display());
    }
    Ok(Shader {
        code,
        stage,
        entry: entry_name,
        heap_strides,
        request,
        initial_watch: initial_watch
            .map(|(started, watch)| watch.compiled(&compiled.dependencies, started)),
        dependencies: compiled.dependencies,
        source: None,
    })
}

pub(crate) fn compile_cached(
    command: &mut Command,
    source: &Path,
    root: Option<&Path>,
) -> Result<Compiled> {
    let cache = root.and_then(|root| match Cache::open(root, command, source) {
        Ok(cache) => Some(cache),
        Err(error) => {
            zenith_core::log::warn!("Shader cache unavailable: {error:#}");
            None
        }
    });
    if let Some(cache) = &cache
        && let Ok(compiled) = cache.load()
    {
        zenith_core::log::debug!("Shader cache hit: {command:?}");
        return Ok(compiled);
    }
    let depfile = cache.as_ref().and_then(|cache| match cache.depfile() {
        Ok(depfile) => Some(depfile),
        Err(error) => {
            zenith_core::log::warn!("Shader cache dependency file unavailable: {error:#}");
            None
        }
    });
    let depfile = match depfile {
        Some(depfile) => depfile,
        None => shader_cache::Temporary::new(
            &std::env::temp_dir().join("zenith-shader-dependencies"),
            "d",
        )
        .context("create shader dependency file")?,
    };
    command.arg("-depfile").arg(&depfile.0);
    let started = SystemTime::now();
    zenith_core::log::debug!("Shader compiler: {command:?}");
    let output = command
        .output()
        .with_context(|| format!("start Slang compiler: {command:?}"))?;
    let diagnostics = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(
        output.status.success(),
        "Slang failed ({}): {command:?}\n{diagnostics}",
        output.status
    );
    shader_cache::validate_code(&output.stdout)?;
    let mut dependencies = shader_cache::dependencies(&std::fs::read_to_string(&depfile.0)?)?;
    dependencies.insert(source.to_owned());
    let compiled = Compiled {
        bytes: output.stdout,
        diagnostics,
        dependencies: dependencies
            .into_iter()
            .map(|path| path.canonicalize())
            .collect::<std::io::Result<_>>()?,
    };
    if let Some(cache) = &cache
        && let Err(error) = cache.store(&compiled, &depfile.0, started)
    {
        zenith_core::log::warn!("Shader cache write skipped: {error:#}");
    }
    Ok(compiled)
}

pub struct ComputePipeline {
    pub(crate) gpu: Arc<Gpu>,
    pub(crate) current: parking_lot::RwLock<Arc<super::shader_reload::PipelineVersion>>,
    pub(crate) recipe: super::shader_reload::PipelineRecipe,
    pub(crate) generation: std::sync::atomic::AtomicU64,
}

pub(crate) fn root_mapping(stage: ShaderStage) -> vk::DescriptorSetAndBindingMappingEXT<'static> {
    vk::DescriptorSetAndBindingMappingEXT::default()
        .descriptor_set(0)
        .first_binding(0)
        .binding_count(1)
        .resource_mask(vk::SpirvResourceTypeFlagsEXT::UNIFORM_BUFFER)
        .source(vk::DescriptorMappingSourceEXT::PUSH_ADDRESS)
        .source_data(vk::DescriptorMappingSourceDataEXT {
            push_address_offset: if stage == ShaderStage::Fragment { 8 } else { 0 },
        })
}

impl Gpu {
    pub fn compute(self: &Arc<Self>, shader: &Shader) -> Result<Arc<ComputePipeline>> {
        self.compute_specialized(shader, &[])
    }

    pub fn compute_specialized(
        self: &Arc<Self>,
        shader: &Shader,
        specialization: &[(u32, u32)],
    ) -> Result<Arc<ComputePipeline>> {
        let _scope = self.shader_reload_scope();
        let recipe = super::shader_reload::PipelineRecipe::Compute {
            shader: shader.clone(),
            specialization: Specialization::new(specialization)?.constants,
        };
        let key = recipe.key();
        if let Some(CachedPipeline::Compute(weak)) = self.pipelines.lock().entries.get(&key)
            && let Some(pipeline) = weak.upgrade()
        {
            return Ok(pipeline);
        }
        let version = recipe.build(self, &Default::default())?;
        let pipeline = Arc::new(ComputePipeline {
            gpu: self.clone(),
            current: parking_lot::RwLock::new(version),
            recipe,
            generation: std::sync::atomic::AtomicU64::new(0),
        });
        self.track_pipeline(super::shader_reload::Target::Compute(Arc::downgrade(
            &pipeline,
        )));
        self.pipelines
            .lock()
            .entries
            .insert(key, CachedPipeline::Compute(Arc::downgrade(&pipeline)));
        Ok(pipeline)
    }

    pub(crate) fn compute_version(
        self: &Arc<Self>,
        shader: &Shader,
        specialization: &[(u32, u32)],
    ) -> Result<Arc<super::shader_reload::PipelineVersion>> {
        ensure!(
            shader.stage == ShaderStage::Compute,
            "compute pipeline requires a compute shader"
        );
        let specialization = Specialization::new(specialization)?;
        ensure!(
            shader.heap_strides == self.descriptor_strides()?,
            "shader descriptor strides do not match the device"
        );
        let key = PipelineKey::Compute {
            code: shader.code.clone(),
            specialization: specialization.constants.clone(),
        };
        let mut cache = self.pipelines.lock();
        if let Some(weak) = cache.versions.get(&key) {
            if let Some(pipeline) = weak.upgrade() {
                return Ok(pipeline);
            }
        }
        cache.collect();
        let module = unsafe {
            self.raw.create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(&shader.code),
                None,
            )?
        };
        let mappings = [root_mapping(ShaderStage::Compute)];
        let mut mapping =
            vk::ShaderDescriptorSetAndBindingMappingInfoEXT::default().mappings(&mappings);
        let spec = specialization.info();
        let mut stage = vk::PipelineShaderStageCreateInfo::default()
            .module(module)
            .name(&shader.entry)
            .stage(vk::ShaderStageFlags::COMPUTE)
            .specialization_info(&spec);
        if self.capture.is_none() {
            stage = stage.push(&mut mapping);
        }
        let mut flags = vk::PipelineCreateFlags2CreateInfo::default()
            .flags(vk::PipelineCreateFlags2::DESCRIPTOR_HEAP_EXT);
        let mut info = vk::ComputePipelineCreateInfo::default().stage(stage);
        if let Some(capture) = &self.capture {
            info = info.layout(capture.pipeline);
        } else {
            info = info.push(&mut flags);
        }
        let result = unsafe {
            self.raw
                .create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
        };
        unsafe {
            self.raw.destroy_shader_module(module, None);
        }
        match result {
            Ok(pipelines) => {
                let pipeline = Arc::new(super::shader_reload::PipelineVersion {
                    gpu: self.clone(),
                    raw: pipelines[0],
                });
                if self.debug_utils.is_some() {
                    self.name_object(
                        pipeline.raw,
                        &format!("Compute/{}", shader.entry.to_string_lossy()),
                    )?;
                }
                cache.versions.insert(key, Arc::downgrade(&pipeline));
                Ok(pipeline)
            }
            Err((pipelines, error)) => {
                for pipeline in pipelines {
                    unsafe {
                        self.raw.destroy_pipeline(pipeline, None);
                    }
                }
                Err(error.into())
            }
        }
    }
}

impl ComputePipeline {
    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_batches_preserve_order_and_join_all_jobs_on_error() -> Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        assert_eq!(
            compile_batch(&[1, 2, 3, 4, 5], |value| Ok(value * 2))?,
            [2, 4, 6, 8, 10]
        );
        let completed = AtomicUsize::new(0);
        let result = compile_batch(&[0, 1, 2, 3, 4, 5], |value| {
            completed.fetch_add(1, Ordering::Relaxed);
            ensure!(*value != 0, "expected failure");
            Ok(*value)
        });
        assert!(result.is_err());
        assert_eq!(completed.load(Ordering::Relaxed), 6);
        Ok(())
    }

    #[test]
    #[ignore = "requires the Slang SDK"]
    fn slang_resolves_nested_imports_from_canonical_paths() -> Result<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/shaders/nested_import.slang")
            .canonicalize()?;
        for debug in [true, false] {
            compile_shader(&path, "main", ShaderStage::Compute, (64, 64), debug)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires the Slang SDK"]
    fn slang_profiles_and_diagnostics() -> Result<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/shaders/transform.slang");
        let debug = compile_shader(&path, "transform", ShaderStage::Compute, (64, 64), true)?;
        let release = compile_shader(&path, "transform", ShaderStage::Compute, (64, 64), false)?;
        assert_eq!(debug.entry.to_str()?, "transform");
        assert_ne!(debug.code, release.code);
        let debug_bytes = bytemuck::cast_slice::<u32, u8>(&debug.code);
        assert!(
            debug_bytes
                .windows(b"transform.slang".len())
                .any(|w| w == b"transform.slang")
        );
        let missing = compile_shader(
            &path,
            "missing_entry",
            ShaderStage::Compute,
            (64, 64),
            false,
        )
        .err()
        .expect("missing entry must fail")
        .to_string();
        assert!(missing.contains("missing_entry") && missing.contains("transform.slang"));
        let mismatch = compile_shader(&path, "transform", ShaderStage::Fragment, (64, 64), false)
            .err()
            .expect("wrong stage must fail")
            .to_string();
        assert!(mismatch.contains("38006"));
        Ok(())
    }
}
