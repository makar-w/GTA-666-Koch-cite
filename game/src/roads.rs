use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::batch::StaticBatch;
use crate::textures;
use crate::world::{Rng, WorldMap, CELL, N, RD};

pub struct RoadsPlugin;

impl Plugin for RoadsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_roads);
    }
}

const F_HS: u8 = 1;
const F_VS: u8 = 2;
const F_IS: u8 = 4;
const F_HW: u8 = 8;
const F_HN: u8 = 16;

struct Cell {
    x0: f32,
    z0: f32,
    mh: [Vec2; 2],
    flags: u8,
}

fn side(rng: &mut Rng) -> f32 {
    if rng.next() < 0.5 { -4.0 } else { 4.0 }
}

fn layout(world: &WorldMap) -> Vec<Cell> {
    let mut cells = Vec::new();
    let mut rng = Rng(0x85eb_ca6b);
    for i in 0..N as i32 {
        for j in 0..N as i32 {
            if world.wild(i, j) {
                continue;
            }
            let x0 = i as f32 * CELL;
            let z0 = j as f32 * CELL;
            let mut flags = 0u8;
            if world.lf(x0 + 40.0, z0 + 10.0) > 0.5 {
                flags |= F_HS;
            }
            if world.lf(x0 + 10.0, z0 + 40.0) > 0.5 {
                flags |= F_VS;
            }
            if world.lf(x0 + 10.0, z0 + 10.0) > 0.5 {
                flags |= F_IS;
            }
            if i > 0 && !world.wild(i - 1, j) {
                flags |= F_HW;
            }
            if j > 0 && !world.wild(i, j - 1) {
                flags |= F_HN;
            }
            let m0 = Vec2::new(x0 + rng.range(24.0, 56.0), z0 + 10.0 + side(&mut rng));
            let m1 = Vec2::new(x0 + 10.0 + side(&mut rng), z0 + rng.range(24.0, 56.0));
            cells.push(Cell { x0, z0, mh: [m0, m1], flags });
        }
    }
    cells
}

fn lambert(m: &mut Assets<StandardMaterial>, c: Color) -> Handle<StandardMaterial> {
    m.add(StandardMaterial { base_color: c, perceptual_roughness: 1.0, ..default() })
}

fn textured(m: &mut Assets<StandardMaterial>, tex: Handle<Image>, rx: f32, ry: f32) -> Handle<StandardMaterial> {
    m.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(tex),
        uv_transform: textures::uv_repeat(rx, ry),
        perceptual_roughness: 1.0,
        ..default()
    })
}

fn basic(m: &mut Assets<StandardMaterial>, c: Color) -> Handle<StandardMaterial> {
    m.add(StandardMaterial { base_color: c, unlit: true, ..default() })
}

fn spawn_roads(
    mut commands: Commands,
    world: Res<WorldMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let cells = layout(&world);
    let flat = Quat::from_rotation_x(-FRAC_PI_2);
    let turn = Quat::from_rotation_y(FRAC_PI_2);

    let mut trng = Rng(0x27d4_eb2f);
    let at = images.add(textures::asphalt(&mut trng));
    let tt = images.add(textures::sidewalk_tile(&mut trng));
    let asphalt = textured(&mut materials, at.clone(), 4.0, 2.0);
    let asphalt2 = textured(&mut materials, at, 2.0, 2.0);
    let paint = basic(&mut materials, Color::srgb_u8(0xcf, 0xcf, 0xd6));
    let mh_rim = lambert(&mut materials, Color::srgb_u8(0x3a, 0x3d, 0x45));
    let mh_lid = lambert(&mut materials, Color::srgb_u8(0x22, 0x24, 0x2a));
    let tile = textured(&mut materials, tt, 1.0, 1.0);
    let curb = lambert(&mut materials, Color::srgb_u8(0xd9, 0xd9, 0xdf));
    let hydrant = lambert(&mut materials, Color::srgb_u8(0xd0, 0x2a, 0x2a));

    // Шаблонные меши: их копии с трансформами сливаются в общие меши по чанкам (batch.rs).
    let road = Mesh::from(Plane3d::default().mesh().size(40.0, 20.0));
    let cross = Mesh::from(Plane3d::default().mesh().size(20.0, 20.0));
    let unit = Mesh::from(Plane3d::default().mesh().size(1.0, 1.0));
    let rim = Mesh::from(Circle::new(0.65));
    let lid = Mesh::from(Circle::new(0.4));
    let slab = Mesh::from(Plane3d::default().mesh().size(4.0, 4.0));
    let kerb = Mesh::from(Cuboid::new(1.0, 0.1, 1.0));
    let hy_body = Mesh::from(ConicalFrustum { radius_top: 0.22, radius_bottom: 0.28, height: 0.8 });
    let hy_cap = Mesh::from(Cylinder::new(0.3, 0.1));

    let mut batch = StaticBatch::new();
    let mut put = |mesh: &Mesh, mat: &Handle<StandardMaterial>, t: Transform| {
        batch.add(mesh, mat, t);
    };

    for c in &cells {
        if c.flags & F_HS != 0 {
            put(&road, &asphalt, Transform::from_xyz(c.x0 + 40.0, 0.03, c.z0 + 10.0));
        }
    }
    for c in &cells {
        if c.flags & F_VS != 0 {
            put(&road, &asphalt, Transform::from_xyz(c.x0 + 10.0, 0.03, c.z0 + 40.0).with_rotation(turn));
        }
    }
    for c in &cells {
        if c.flags & F_IS != 0 {
            put(&cross, &asphalt2, Transform::from_xyz(c.x0 + 10.0, 0.03, c.z0 + 10.0));
        }
    }
    for c in &cells {
        let (x0, z0) = (c.x0, c.z0);
        for o in [-8.7f32, 8.7] {
            put(&unit, &paint, Transform::from_xyz(x0 + 40.0, 0.05, z0 + 10.0 + o).with_scale(Vec3::new(40.0, 1.0, 0.22)));
            put(&unit, &paint, Transform::from_xyz(x0 + 10.0 + o, 0.05, z0 + 40.0).with_scale(Vec3::new(0.22, 1.0, 40.0)));
        }
    }
    for c in &cells {
        let (x0, z0) = (c.x0, c.z0);
        let hw = c.flags & F_HW != 0;
        let hn = c.flags & F_HN != 0;
        for (dx, dz, ok) in [(1.0f32, 0.0f32, true), (0.0, 1.0, true), (-1.0, 0.0, hw), (0.0, -1.0, hn)] {
            if !ok {
                continue;
            }
            let cx = x0 + 10.0 + dx * 13.5;
            let cz = z0 + 10.0 + dz * 13.5;
            for k in -4..=4 {
                let k = k as f32 * 2.0;
                let t = if dx != 0.0 {
                    Transform::from_xyz(cx, 0.052, cz + k).with_scale(Vec3::new(3.0, 1.0, 0.9))
                } else {
                    Transform::from_xyz(cx + k, 0.052, cz).with_scale(Vec3::new(0.9, 1.0, 3.0))
                };
                put(&unit, &paint, t);
            }
        }
    }
    for c in &cells {
        for p in &c.mh {
            put(&rim, &mh_rim, Transform::from_xyz(p.x, 0.055, p.y).with_rotation(flat));
            put(&lid, &mh_lid, Transform::from_xyz(p.x, 0.058, p.y).with_rotation(flat));
        }
    }
    for c in &cells {
        let (bx, bz) = (c.x0 + RD, c.z0 + RD);
        for k in 0..10 {
            let k = k as f32;
            put(&slab, &tile, Transform::from_xyz(bx + 2.0 + 4.0 * k, 0.165, bz + 1.0));
            put(&slab, &tile, Transform::from_xyz(bx + 2.0 + 4.0 * k, 0.165, bz + 39.0));
        }
        for k in 0..9 {
            let k = k as f32;
            put(&slab, &tile, Transform::from_xyz(bx + 1.0, 0.165, bz + 5.0 + 4.0 * k));
            put(&slab, &tile, Transform::from_xyz(bx + 39.0, 0.165, bz + 5.0 + 4.0 * k));
        }
    }
    for c in &cells {
        let (bx, bz) = (c.x0 + RD, c.z0 + RD);
        put(&kerb, &curb, Transform::from_xyz(bx + 20.0, 0.11, bz - 1.3).with_scale(Vec3::new(42.6, 2.2, 0.6)));
        put(&kerb, &curb, Transform::from_xyz(bx + 20.0, 0.11, bz + 41.3).with_scale(Vec3::new(42.6, 2.2, 0.6)));
        put(&kerb, &curb, Transform::from_xyz(bx - 1.3, 0.11, bz + 20.0).with_scale(Vec3::new(0.6, 2.2, 42.0)));
        put(&kerb, &curb, Transform::from_xyz(bx + 41.3, 0.11, bz + 20.0).with_scale(Vec3::new(0.6, 2.2, 42.0)));
    }
    for c in &cells {
        let (bx, bz) = (c.x0 + RD, c.z0 + RD);
        for (x, z) in [(bx + 2.2, bz + 2.2), (bx + 37.8, bz + 37.8)] {
            put(&hy_body, &hydrant, Transform::from_xyz(x, 0.56, z));
            put(&hy_cap, &hydrant, Transform::from_xyz(x, 0.9, z));
        }
    }
    drop(cells);

    let yellow = basic(&mut materials, Color::srgb_u8(0xe8, 0xc5, 0x47));
    let dash = Mesh::from(Plane3d::default().mesh().size(2.0, 0.4));
    for i in 0..N {
        for j in 0..N {
            let (x0, z0) = (i as f32 * CELL, j as f32 * CELL);
            if !world.road_or_bridge_at(x0 + 1.0, z0 + 1.0) {
                continue;
            }
            let bridge = world.zone_at(x0 + 1.0, z0 + 1.0) == b'u';
            for k in 0..15 {
                let o = k as f32 * 4.0 + 1.0;
                put(&dash, &yellow, Transform::from_xyz(x0 + o, 0.04, z0 + 10.0));
                if !bridge {
                    put(&dash, &yellow, Transform::from_xyz(x0 + 10.0, 0.04, z0 + CELL - o).with_rotation(turn));
                }
            }
        }
    }
    batch.spawn(&mut commands, &mut meshes);
}