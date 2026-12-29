use super::materials;
use clap::ValueEnum;
use glam::{Mat4, Vec3};
use materials::sphere_mesh;
use serde::Serialize;
use zenith::{
    asset::{
        material::Material,
        mesh::{Mesh, MeshInstance, Scene, SceneNode, Vertex},
        texture::Texture,
        AssetServer, Handle,
    },
    core::{
        camera::{Camera, NEAR_PLANE},
        math::Degree,
    },
    renderer::{LightingSettings, WorldRenderer},
};

pub const HDR_MAP: &str = "texture/minedump_flats_4k.hdr";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum ExampleScene {
    /// Cerberus model under the Minedump Flats environment
    Cerberus,
    /// Standard Lit grid under a directional light and studio IBL
    Materials,
    /// Colored room with directional and environment lighting
    #[serde(rename = "room")]
    #[value(name = "room")]
    ColoredRoom,
    /// Living Room 2 under the Minedump Flats environment
    #[serde(rename = "living-room-2")]
    #[value(name = "living-room-2")]
    LivingRoom2,
}

impl ExampleScene {
    pub fn load(self, assets: &AssetServer) -> anyhow::Result<Handle<Scene>> {
        Ok(match self {
            Self::Materials => materials::lit(assets),
            Self::ColoredRoom => room(assets),
            Self::Cerberus => assets.load("mesh/cerberus/scene.gltf")?,
            Self::LivingRoom2 => assets.load("mesh/living-room-2/living-room-2.gltf")?,
        })
    }

    pub fn camera(self, aspect: f32) -> Camera {
        let (fov, position, target) = match self {
            Self::Materials => return materials::camera(aspect),
            Self::ColoredRoom => (60.0, Vec3::new(0.0, -8.0, 1.2), Vec3::new(0.0, 0.0, 1.2)),
            Self::LivingRoom2 => (
                91.0,
                Vec3::new(2.25009, -6.17872, 1.31171),
                Vec3::new(1.8156, -5.27823, 1.27508),
            ),
            Self::Cerberus => (90.0, Vec3::new(0.0, -90.0, 0.0), Vec3::ZERO),
        };
        let mut camera = Camera::new(Degree::new(fov), aspect, NEAR_PLANE);
        camera.set_position(position);
        camera.look_at(target);
        camera
    }

    pub fn set_lighting(self, renderer: &mut WorldRenderer) -> anyhow::Result<()> {
        if self == Self::Materials {
            return materials::set_standard(renderer);
        }
        let mut lighting = renderer.lighting_settings();
        let default = LightingSettings::default();
        lighting.directional = default.directional;
        lighting.sky_intensity = default.sky_intensity;
        if self == Self::ColoredRoom {
            lighting.directional.direction_to_light = Vec3::new(-0.3, -0.8, 1.0);
            lighting.directional.intensity = 2.0;
            lighting.sky_intensity = 0.5;
        }
        renderer.set_lighting(lighting)
    }
}

pub fn frame_cerberus(scene: &Scene, camera: &mut Camera) -> bool {
    let mut minimum = Vec3::splat(f32::INFINITY);
    let mut maximum = Vec3::splat(f32::NEG_INFINITY);
    for instance in &scene.instances {
        let Some(mesh) = instance.mesh.get() else {
            return false;
        };
        let transform = Mat4::from_cols_array(&instance.transform);
        for vertex in &mesh.vertices {
            let position = transform.transform_point3(Vec3::from_array(vertex.position));
            minimum = minimum.min(position);
            maximum = maximum.max(position);
        }
    }
    if !minimum.is_finite() || !maximum.is_finite() {
        return false;
    }
    let center = (minimum + maximum) * 0.5;
    let distance = (maximum - minimum).length().max(1.0) * 1.25;
    camera.set_position(center - Vec3::Y * distance);
    camera.look_at(center);
    true
}

pub fn room_environment(assets: &AssetServer) -> Handle<Texture> {
    materials::cubemap(assets, 32, |direction| {
        let light = direction
            .dot(Vec3::new(-0.5, -0.7, 0.5).normalize())
            .max(0.0)
            .powf(40.0);
        Vec3::new(0.08, 0.12, 0.2)
            + Vec3::new(0.35, 0.3, 0.23) * direction.z.max(0.0)
            + Vec3::new(6.0, 5.0, 3.5) * light
    })
}

fn room(assets: &AssetServer) -> Handle<Scene> {
    let sphere = sphere_mesh::sphere_mesh(assets);
    let mut instances = Vec::new();
    for (positions, normal, color) in [
        (
            [
                [-3.0, -2.0, -1.0],
                [3.0, -2.0, -1.0],
                [3.0, 6.0, -1.0],
                [-3.0, 6.0, -1.0],
            ],
            Vec3::Z,
            [0.7, 0.7, 0.7, 1.0],
        ),
        (
            [
                [-3.0, 6.0, -1.0],
                [3.0, 6.0, -1.0],
                [3.0, 6.0, 4.0],
                [-3.0, 6.0, 4.0],
            ],
            -Vec3::Y,
            [0.7, 0.7, 0.7, 1.0],
        ),
        (
            [
                [-3.0, 0.0, -1.0],
                [-3.0, 6.0, -1.0],
                [-3.0, 6.0, 4.0],
                [-3.0, 0.0, 4.0],
            ],
            Vec3::X,
            [0.75, 0.08, 0.03, 1.0],
        ),
        (
            [
                [3.0, 0.0, -1.0],
                [3.0, 6.0, -1.0],
                [3.0, 6.0, 4.0],
                [3.0, 0.0, 4.0],
            ],
            -Vec3::X,
            [0.03, 0.12, 0.75, 1.0],
        ),
    ] {
        instances.push(MeshInstance {
            node: 0,
            mesh: assets.add(Mesh::new(
                positions
                    .into_iter()
                    .map(|position| Vertex {
                        position,
                        normal: normal.to_array(),
                        tex_coord: [0.0; 2],
                        tangent: [0.0; 4],
                    })
                    .collect(),
                vec![0, 1, 2, 0, 2, 3],
            )),
            material: assets.add(Material {
                base_color: color,
                metallic: 0.0,
                roughness: 1.0,
                ..Default::default()
            }),
            transform: Mat4::IDENTITY.to_cols_array(),
        });
    }
    for (position, color, metallic, roughness) in [
        (Vec3::new(-1.1, 1.5, -0.15), [0.7, 0.7, 0.7, 1.0], 0.0, 0.8),
        (Vec3::new(1.1, 3.0, -0.15), [0.95, 0.64, 0.3, 1.0], 1.0, 0.2),
    ] {
        instances.push(MeshInstance {
            node: 0,
            mesh: sphere.clone(),
            material: assets.add(Material {
                base_color: color,
                metallic,
                roughness,
                ..Default::default()
            }),
            transform: Mat4::from_translation(position).to_cols_array(),
        });
    }
    assets.add(Scene {
        nodes: vec![SceneNode {
            source_index: 0,
            parent: None,
            transform: Mat4::IDENTITY.to_cols_array(),
        }],
        instances,
    })
}
