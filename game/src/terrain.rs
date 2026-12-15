use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::textures;
use crate::world::{Rng, WorldMap, CELL, N, WS};

// Рельеф берега и болота: mkField из js/world/buildings.js.
// Горы, лес и пустыня из js/world/terrain.js не нужны: в MASK нет зон 'g' и 'd'.
// Кочки и мангры болота (swampCell) живут в buildings.rs, море здесь же ниже.

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_terrain);
    }
}

/// mkField(x0, z0, w, h, f, thr, y0, k, colFn): сетка с шагом 6 м,
/// высота вершины y0 + clamp((f(x, z) - thr) * k, -2.5, 0).
fn field(
    x0: f32,
    z0: f32,
    w: f32,
    h: f32,
    f: impl Fn(f32, f32) -> f32,
    thr: f32,
    y0: f32,
    k: f32,
    col: Option<&dyn Fn(f32, f32, f32) -> [f32; 4]>,
) -> Mesh {
    // PlaneGeometry(w, h, w / 6, h / 6): число сегментов округляется вниз.
    let sx = ((w / 6.0).floor() as usize).max(1);
    let sz = ((h / 6.0).floor() as usize).max(1);
    let mut pos = Vec::with_capacity((sx + 1) * (sz + 1));
    let mut colors = Vec::with_capacity(if col.is_some() { (sx + 1) * (sz + 1) } else { 0 });
    for iz in 0..=sz {
        let z = z0 + h * iz as f32 / sz as f32;
        for ix in 0..=sx {
            let x = x0 + w * ix as f32 / sx as f32;
            let v = f(x, z);
            pos.push([x, y0 + ((v - thr) * k).clamp(-2.5, 0.0), z]);
            if let Some(c) = col {
                colors.push(c(x, z, v));
            }
        }
    }
    let row = sx as u32 + 1;
    let mut idx = Vec::with_capacity(sx * sz * 6);
    for iz in 0..sz as u32 {
        for ix in 0..sx as u32 {
            let a = iz * row + ix;
            let b = a + row;
            let c = a + 1;
            let d = b + 1;
            idx.extend_from_slice(&[a, b, c, c, b, d]);
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    if col.is_some() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh.insert_indices(Indices::U32(idx));
    mesh.compute_normals();
    mesh
}

fn rgba(c: u32) -> [f32; 4] {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear().to_f32_array()
}

fn spawn_terrain(
    mut commands: Commands,
    world: Res<WorldMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let sand = rgba(0xe3d29a);
    let deep = rgba(0x1b1d26);
    let shore_col = |x: f32, z: f32, v: f32| {
        let key = x >= 0.0 && z >= 0.0 && x < WS && z < WS && {
            let (i, j) = (((x / CELL) as usize).min(N - 1), ((z / CELL) as usize).min(N - 1));
            world.zone_at(i as f32 * CELL + 1.0, j as f32 * CELL + 1.0) == b'k'
        };
        if key || v < 0.4 { sand } else { deep }
    };
    let shore = field(-100.0, -100.0, WS + 200.0, WS + 200.0, |x, z| world.lf(x, z), 0.28, 0.0, 14.0, Some(&shore_col));
    commands.spawn((
        Mesh3d(meshes.add(shore)),
        MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, ..default() })),
        Transform::IDENTITY,
    ));

    // swampM: MeshPhongMaterial 0x4f7040, opacity .92, shininess 50.
    let swamp = field(0.0, 420.0, 420.0, 300.0, |x, z| world.lfs(x, z), 0.3, -0.12, 8.0, None);
    commands.spawn((
        Mesh3d(meshes.add(swamp)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba_u8(0x4f, 0x70, 0x40, 235),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.5,
            ..default()
        })),
        Transform::IDENTITY,
    ));

    // Море из js/world/sea-markings.js: PlaneGeometry(WS + 1800, WS + 1800) на y = -0.3,
    // MeshPhongMaterial 0x13a0c8, opacity .93, shininess 90.
    // Текстура волн wt (repeat 100x100) из textures.rs. TODO: specular 0x99ddff.
    let wt = images.add(textures::waves(&mut Rng(0xd3a2_646c)));
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(WS + 1800.0, WS + 1800.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba_u8(0x13, 0xa0, 0xc8, 237),
            base_color_texture: Some(wt),
            uv_transform: textures::uv_repeat(100.0, 100.0),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.25,
            ..default()
        })),
        Transform::from_xyz(WS / 2.0, -0.3, WS / 2.0),
    ));
}
