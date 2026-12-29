#[path = "sphere_mesh.rs"]
pub mod sphere_mesh;

use glam::{Mat4, Vec3};
use serde::Serialize;
use zenith::{
    asset::{
        material::{Material, ShadingModel},
        mesh::{MeshInstance, Scene, SceneNode},
        texture::{Texture, TextureFormat},
        AssetServer, Handle,
    },
    core::{
        camera::{Camera, NEAR_PLANE},
        math::Degree,
    },
    renderer::{LightingSettings, PostProcessingSettings, WorldRenderer},
};

pub const ROUGHNESS: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
pub const METALLIC: [f32; 3] = [0.0, 0.5, 1.0];
pub const BASE_COLOR: [f32; 4] = [0.8, 0.35, 0.08, 1.0];
const SPACING: f32 = 2.1;
const FOV: f32 = 32.0;

#[derive(Serialize)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
    pub roughness: f32,
    pub metallic: f32,
    pub center: [f32; 3],
}

fn offset(index: usize, count: usize) -> f32 {
    (index as f32 - (count - 1) as f32 * 0.5) * SPACING
}

pub fn grid() -> impl Iterator<Item = Cell> {
    METALLIC
        .into_iter()
        .enumerate()
        .flat_map(|(row, metallic)| {
            ROUGHNESS
                .into_iter()
                .enumerate()
                .map(move |(column, roughness)| Cell {
                    row,
                    column,
                    roughness,
                    metallic,
                    center: [
                        offset(column, ROUGHNESS.len()),
                        0.0,
                        -offset(row, METALLIC.len()),
                    ],
                })
        })
}

pub fn lit(assets: &AssetServer) -> Handle<Scene> {
    let mesh = sphere_mesh::sphere_mesh(assets);
    let instances = grid()
        .map(|cell| MeshInstance {
            node: 0,
            mesh: mesh.clone(),
            material: assets.add(Material {
                shading_model: ShadingModel::Opaque,
                base_color: BASE_COLOR,
                metallic: cell.metallic,
                roughness: cell.roughness,
                ..Default::default()
            }),
            transform: Mat4::from_translation(Vec3::from_array(cell.center)).to_cols_array(),
        })
        .collect();
    assets.add(Scene {
        nodes: vec![SceneNode {
            source_index: 0,
            parent: None,
            transform: Mat4::IDENTITY.to_cols_array(),
        }],
        instances,
    })
}

pub fn camera(aspect: f32) -> Camera {
    let half_width = -offset(0, ROUGHNESS.len()) + sphere_mesh::RADIUS;
    let half_height = -offset(0, METALLIC.len()) + sphere_mesh::RADIUS;
    // Fit the nearest side of the grid with an 8% margin, including on wide viewports.
    let distance = sphere_mesh::RADIUS
        + half_width.max(half_height * aspect) * 1.08 / (0.5 * FOV).to_radians().tan();
    let mut camera = Camera::new(Degree::new(FOV), aspect, NEAR_PLANE);
    camera.set_position(-Vec3::Y * distance);
    camera.look_at(Vec3::ZERO);
    camera
}

pub fn set_standard(renderer: &mut WorldRenderer) -> anyhow::Result<()> {
    let mut lighting = LightingSettings::default();
    lighting.directional.direction_to_light = Vec3::new(0.5, -0.5, 1.0).normalize();
    lighting.directional.color = Vec3::ONE;
    lighting.directional.intensity = 1.0;
    lighting.sky_intensity = 1.0;
    lighting.multiple_scattering = true;
    renderer.set_lighting(lighting)?;
    renderer.set_post_processing(PostProcessingSettings { exposure: 1.0 })
}

pub fn studio(assets: &AssetServer) -> Handle<Texture> {
    cubemap(assets, 128, |d| {
        // A neutral backdrop and two softboxes give smooth and rough surfaces distinct reflections.
        let mut color = Vec3::new(0.052, 0.065, 0.085) * (1.0 + 0.65 * d.z);
        color += Vec3::splat(0.32 * d.z.max(0.0));
        let panel = |normal: Vec3, half_width: f32, half_height: f32| {
            let normal = normal.normalize();
            let right = normal.cross(Vec3::Z).normalize();
            let up = right.cross(normal);
            let depth = d.dot(normal).max(0.0);
            let edge = (half_width * depth - d.dot(right).abs())
                .min(half_height * depth - d.dot(up).abs());
            (edge / 0.045).clamp(0.0, 1.0)
        };
        color += Vec3::new(3.8, 3.65, 3.45) * panel(Vec3::new(-1.0, -1.0, 1.15), 0.72, 0.37);
        color += Vec3::new(2.4, 2.7, 3.0) * panel(Vec3::new(1.0, 0.28, 0.3), 0.16, 0.9);
        color
    })
}

pub fn cubemap(assets: &AssetServer, size: u32, sample: impl Fn(Vec3) -> Vec3) -> Handle<Texture> {
    let mut pixels = Vec::with_capacity((6 * size * size * 16) as usize);
    for face in 0..6 {
        for y in 0..size {
            for x in 0..size {
                let u = 2.0 * (x as f32 + 0.5) / size as f32 - 1.0;
                let v = 2.0 * (y as f32 + 0.5) / size as f32 - 1.0;
                let direction = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                }
                .normalize();
                for value in sample(direction).extend(1.0).to_array() {
                    pixels.extend(value.to_le_bytes());
                }
            }
        }
    }
    assets.add(Texture {
        width: size,
        height: size,
        mip_levels: 1,
        is_cubemap: true,
        format: TextureFormat::Rgba32Float,
        pixels,
    })
}
