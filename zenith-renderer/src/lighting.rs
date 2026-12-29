use crate::{
    ambient_occlusion::AmbientOcclusionSettings,
    defer_shading::SceneTextures,
    hair::HairShadow,
    helpers::*,
    ibl::IblResources,
    path_tracing::PathTracingScene,
    world::{DebugMode, GpuViewData},
};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::sync::Arc;
use zenith_rendergraph::{ImageId, RenderGraphBuilder};
use zenith_rhi::*;

#[derive(Clone, Copy, Debug)]
pub struct DirectionalLight {
    pub direction_to_light: Vec3,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ShadowSettings {
    pub enabled: bool,
    pub bias: f32,
    pub max_distance: f32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bias: 0.001,
            max_distance: 10000.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LightingSettings {
    pub local_reflections: bool,
    pub directional: DirectionalLight,
    pub sky_intensity: f32,
    pub multiple_scattering: bool,
    pub shadows: ShadowSettings,
    pub ambient_occlusion: AmbientOcclusionSettings,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            local_reflections: true,
            directional: DirectionalLight {
                direction_to_light: Vec3::new(0.5, -0.5, 1.0).normalize(),
                color: Vec3::ONE,
                intensity: 1.0,
            },
            sky_intensity: 1.0,
            multiple_scattering: true,
            shadows: ShadowSettings::default(),
            ambient_occlusion: AmbientOcclusionSettings::default(),
        }
    }
}

impl LightingSettings {
    pub(crate) fn validated(mut self) -> anyhow::Result<Self> {
        let light = &mut self.directional;
        anyhow::ensure!(
            light.direction_to_light.is_finite()
                && light.direction_to_light.length_squared().is_finite()
                && light.direction_to_light.length_squared() > 1e-12
                && light.color.is_finite()
                && light.color.min_element() >= 0.0
                && [light.intensity, self.sky_intensity]
                    .iter().all(|value| value.is_finite() && *value >= 0.0)
                && (light.color * light.intensity).is_finite(),
            "lighting requires a nonzero finite direction and nonnegative finite color and intensities"
        );
        if !light.direction_to_light.is_normalized() {
            light.direction_to_light = light.direction_to_light.normalize();
        }
        anyhow::ensure!(
            self.shadows.bias.is_finite()
                && self.shadows.bias > 0.0
                && self.shadows.max_distance.is_finite()
                && self.shadows.max_distance > self.shadows.bias,
            "shadows require a positive finite bias and a finite distance greater than the bias"
        );
        self.ambient_occlusion.validate()?;
        Ok(self)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Root {
    view: GpuAddress,
    sh: GpuAddress,
    gbuffer_b: u32,
    gbuffer_a: u32,
    depth: u32,
    skybox: u32,
    specular: u32,
    brdf_lut: u32,
    linear_sampler: u32,
    debug_mode: u32,
    direction_to_light: [f32; 4],
    light_radiance: [f32; 4],
    sky_intensity: f32,
    max_mip: f32,
    acceleration: u64,
    shadow_bias: f32,
    shadow_distance: f32,
    shadows_enabled: u32,
    global_illumination: u32,
    brdf_average: u32,
    gbuffer_d: u32,
    hair_acceleration: u64,
    hair_materials: u64,
    gbuffer_c: u32,
    padding: u32,
    gbuffer_e: u32,
    emissive: u32,
    reflection_instances: u64,
    reflection_acceleration: u64,
}

pub struct DirectLightingRenderer {
    linear: Arc<Sampler>,
    pipelines: [Arc<RasterPipeline>; 4],
}
impl DirectLightingRenderer {
    pub const COLOR_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

    pub fn new(
        gpu: &Arc<Gpu>,
        [vertex, fragment]: [&Shader; 2],
        linear: Arc<Sampler>,
    ) -> anyhow::Result<Self> {
        let desc = RasterDesc {
            vertex,
            fragment,
            colors: &[Self::COLOR_FORMAT],
            depth: vk::Format::UNDEFINED,
            stencil: vk::Format::UNDEFINED,
            samples: vk::SampleCountFlags::TYPE_1,
            topology: vk::PrimitiveTopology::TRIANGLE_LIST,
            blend: &[Blend::default()],
            dynamic_blend: false,
        };
        let pipeline = |furnace, multiple_scattering| {
            gpu.raster_specialized(&desc, &[], &[(0, furnace), (1, multiple_scattering)])
        };
        Ok(Self {
            linear,
            pipelines: [
                pipeline(0, 0)?,
                pipeline(0, 1)?,
                pipeline(1, 0)?,
                pipeline(1, 1)?,
            ],
        })
    }
    pub fn render(
        &self,
        builder: &mut RenderGraphBuilder<'_>,
        acceleration: Option<Arc<AccelerationStructure>>,
        hair_shadow: Option<HairShadow>,
        scene: SceneTextures,
        ibl: IblResources,
        view_data: GpuViewData,
        settings: LightingSettings,
        debug_mode: u32,
        output: ImageId,
        reflections: Option<Arc<PathTracingScene>>,
    ) -> anyhow::Result<()> {
        let desc = builder.image_desc(output)?;
        let furnace = debug_mode & DebugMode::WHITE_FURNACE.bits() != 0;
        let pipeline = self.pipelines
            [usize::from(furnace) * 2 + usize::from(settings.multiple_scattering)]
        .clone();
        let linear = self.linear.clone();
        let extent = vk::Extent2D {
            width: desc.extent.width,
            height: desc.extent.height,
        };
        let mut uses = vec![
            scene.gbuffer_b.read(FRAGMENT_READ),
            scene.gbuffer_a.read(FRAGMENT_READ),
            scene.gbuffer_d.read(FRAGMENT_READ),
            scene.gbuffer_c.read(FRAGMENT_READ),
            scene.gbuffer_e.read(FRAGMENT_READ),
            scene.emissive.read(FRAGMENT_READ),
            scene.depth.read(FRAGMENT_READ),
            scene.global_illumination.read(FRAGMENT_READ),
            ibl.skybox.read(FRAGMENT_READ),
            ibl.sh.read(FRAGMENT_READ),
            ibl.specular.read(FRAGMENT_READ),
            ibl.brdf_lut.read(FRAGMENT_READ),
            ibl.brdf_average.read(FRAGMENT_READ),
            output.write(COLOR_WRITE),
        ];
        if let Some(structure) = &acceleration {
            let id = builder.import_buffer(structure.storage().clone());
            uses.push(id.read(Access::AS_FRAGMENT_READ));
        }
        if let Some(reflections) = &reflections {
            if let Some(buffer) = reflections.instance_buffer() {
                uses.push(builder.import_buffer(buffer.clone()).read(FRAGMENT_READ));
            }
            if let Some(structure) = reflections.acceleration() {
                uses.push(
                    builder
                        .import_buffer(structure.storage().clone())
                        .read(Access::AS_FRAGMENT_READ),
                );
            }
            for instance in reflections.instances() {
                uses.extend([
                    builder
                        .import_buffer(instance.geometry.vertices.clone())
                        .read(FRAGMENT_READ),
                    builder
                        .import_buffer(instance.geometry.indices.clone())
                        .read(FRAGMENT_READ),
                ]);
                for image in instance.textures.iter().flatten() {
                    uses.push(builder.import_sampled(image.clone())?.read(FRAGMENT_READ));
                }
            }
        }
        let hair_materials = if let Some(shadow) = &hair_shadow {
            let structure = builder.import_buffer(shadow.acceleration.storage().clone());
            let buffer = builder.import_buffer(shadow.materials.clone());
            uses.extend([
                structure.read(Access::AS_FRAGMENT_READ),
                buffer.read(FRAGMENT_READ),
            ]);
            Some(buffer)
        } else {
            None
        };
        builder.pass("lighting", uses, move |ctx| {
            if let Some(reflections) = &reflections {
                reflections.retain(ctx.commands)?;
            }
            if let Some(shadow) = &hair_shadow {
                ctx.commands
                    .retain_acceleration_structure(&shadow.acceleration)?;
            }
            let hair_materials = hair_materials.map(|id| ctx.buffer(id)).transpose()?;
            if let Some(structure) = &acceleration {
                ctx.commands.retain_acceleration_structure(structure)?;
            }
            let view = ctx.arguments(&view_data)?;
            let sh = ctx.buffer(ibl.sh)?;
            let data = Root {
                view: view.address(),
                sh: sh.address(),
                gbuffer_b: ctx.sampled(scene.gbuffer_b)?,
                gbuffer_a: ctx.sampled(scene.gbuffer_a)?,
                depth: ctx.sampled(scene.depth)?,
                skybox: ctx.sampled(ibl.skybox)?,
                specular: ctx.sampled(ibl.specular)?,
                brdf_lut: ctx.sampled(ibl.brdf_lut)?,
                linear_sampler: ctx.sampler(&linear)?,
                debug_mode,
                direction_to_light: settings
                    .directional
                    .direction_to_light
                    .extend(0.0)
                    .to_array(),
                light_radiance: (settings.directional.color * settings.directional.intensity)
                    .extend(0.0)
                    .to_array(),
                sky_intensity: settings.sky_intensity,
                max_mip: ibl.max_mip,
                acceleration: acceleration
                    .as_ref()
                    .map_or(0, |structure| structure.address().value()),
                shadow_bias: settings.shadows.bias,
                shadow_distance: settings.shadows.max_distance,
                shadows_enabled: u32::from(settings.shadows.enabled),
                global_illumination: ctx.sampled(scene.global_illumination)?,
                brdf_average: ctx.sampled(ibl.brdf_average)?,
                gbuffer_d: ctx.sampled(scene.gbuffer_d)?,
                gbuffer_c: ctx.sampled(scene.gbuffer_c)?,
                padding: 0,
                gbuffer_e: ctx.sampled(scene.gbuffer_e)?,
                emissive: ctx.sampled(scene.emissive)?,
                reflection_instances: reflections
                    .as_ref()
                    .and_then(|s| s.instance_buffer())
                    .map_or(0, |b| b.address().value()),
                reflection_acceleration: reflections
                    .as_ref()
                    .and_then(|s| s.acceleration())
                    .map_or(0, |a| a.address().value()),
                hair_acceleration: hair_shadow
                    .as_ref()
                    .map_or(0, |s| s.acceleration.address().value()),
                hair_materials: hair_materials.as_ref().map_or(0, |m| m.address().value()),
            };
            let root = ctx.arguments(&data)?;
            let target = ctx.view(output)?;
            ctx.commands.begin_rendering(
                &[Attachment {
                    view: &target,
                    clear: Some([0.02, 0.02, 0.02, 1.0]),
                    store: true,
                    resolve: None,
                }],
                None,
                extent,
            )?;
            viewport(ctx.commands, extent)?;
            let mut keep = vec![view, sh];
            keep.extend(hair_materials);
            unsafe {
                ctx.commands
                    .draw(&pipeline, &root, &root, 0..3, 0..1, &keep)?;
            }
            ctx.commands.end_rendering()
        })
    }
}
