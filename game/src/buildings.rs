use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use bevy::prelude::*;

use crate::batch::StaticBatch;
use crate::night::{FacadeMaterials, GlowPoint, GlowPoints, LampMaterial};
use crate::textures;
use crate::world::{Rng, WorldMap, CELL, N, RD};

pub struct BuildingsPlugin;

impl Plugin for BuildingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_buildings);
    }
}

const BASE_HUES: [f32; 6] = [190.0, 230.0, 270.0, 300.0, 320.0, 0.0];
const PASTEL: [u32; 6] = [0xf2c6a0, 0xf7e6a8, 0xa8d8c8, 0xf0a8b8, 0xb8c4f0, 0xe8e8e8];
const ROOF: [u32; 4] = [0xa8382a, 0x5a3a2a, 0x3a4a6a, 0x7a4a2a];

fn hex(c: u32) -> Color {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn zone_color(z: u8) -> u32 {
    match z {
        b't' => 0x555a6a,
        b'b' => 0xe3d29a,
        b'h' => 0x4f8a3f,
        b'i' => 0x55555a,
        b'p' => 0x3f8f45,
        b'g' => 0x4a6a3a,
        b'd' => 0xd8b46a,
        _ => 0x666a7a,
    }
}

fn pick(rng: &mut Rng, n: usize) -> usize {
    ((rng.next() * n as f32) as usize).min(n - 1)
}

struct Kit {
    cube: Handle<Mesh>,
    plane: Handle<Mesh>,
    solid: Vec<(u32, Handle<StandardMaterial>)>,
    basic_cache: Vec<(u32, Handle<StandardMaterial>)>,
    neon_cache: [Option<Handle<StandardMaterial>>; 12],
    facades: Vec<Handle<Image>>,
    building: HashMap<(usize, Option<u32>), Handle<StandardMaterial>>,
    parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Transform, Vec2)>,
    glow: Vec<GlowPoint>,
}

impl Kit {
    fn new(meshes: &mut Assets<Mesh>, images: &mut Assets<Image>) -> Self {
        let mut trng = Rng(0x1656_67b1);
        let mut facades = Vec::with_capacity(BASE_HUES.len());
        for &h in BASE_HUES.iter() {
            facades.push(images.add(textures::facade(h, &mut trng)));
        }
        Self {
            cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
            plane: meshes.add(Plane3d::default().mesh().size(1.0, 1.0)),
            solid: Vec::new(),
            basic_cache: Vec::new(),
            neon_cache: std::array::from_fn(|_| None),
            facades,
            building: HashMap::new(),
            parts: Vec::new(),
            glow: Vec::new(),
        }
    }

    fn solid(&mut self, m: &mut Assets<StandardMaterial>, c: u32) -> Handle<StandardMaterial> {
        if let Some((_, h)) = self.solid.iter().find(|(k, _)| *k == c) {
            return h.clone();
        }
        let h = m.add(StandardMaterial { base_color: hex(c), perceptual_roughness: 1.0, ..default() });
        self.solid.push((c, h.clone()));
        h
    }

    fn basic(&mut self, m: &mut Assets<StandardMaterial>, c: u32) -> Handle<StandardMaterial> {
        if let Some((_, h)) = self.basic_cache.iter().find(|(k, _)| *k == c) {
            return h.clone();
        }
        let h = m.add(StandardMaterial { base_color: hex(c), unlit: true, ..default() });
        self.basic_cache.push((c, h.clone()));
        h
    }

    fn bmat(
        &mut self,
        m: &mut Assets<StandardMaterial>,
        hue: usize,
        col: Option<u32>,
    ) -> Handle<StandardMaterial> {
        let hue = hue % 6;
        let facades = &self.facades;
        self.building
            .entry((hue, col))
            .or_insert_with(|| {
                let tex = facades[hue].clone();
                m.add(StandardMaterial {
                    base_color: col.map(hex).unwrap_or(Color::WHITE),
                    base_color_texture: Some(tex.clone()),
                    emissive: LinearRgba::rgb(0.5, 0.5, 0.5),
                    emissive_texture: Some(tex),
                    perceptual_roughness: 1.0,
                    ..default()
                })
            })
            .clone()
    }

    fn neon(&mut self, m: &mut Assets<StandardMaterial>, rng: &mut Rng, at: Vec3) -> Handle<StandardMaterial> {
        let idx = ((rng.next() * 12.0) as usize) % 12;
        let c = Color::hsl(idx as f32 * 30.0, 1.0, 0.6);
        let s = c.to_srgba();
        self.glow.push(GlowPoint::neon(at, [s.red, s.green, s.blue]));
        self.neon_cache[idx]
            .get_or_insert_with(|| m.add(StandardMaterial { base_color: c, unlit: true, ..default() }))
            .clone()
    }

    fn put(&mut self, mesh: Handle<Mesh>, mat: Handle<StandardMaterial>, t: Transform) {
        self.parts.push((mesh, mat, t, Vec2::ONE));
    }

    fn bx(&mut self, mat: Handle<StandardMaterial>, w: f32, h: f32, d: f32, x: f32, y: f32, z: f32) {
        let cube = self.cube.clone();
        self.put(cube, mat, Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, h, d)));
    }

    fn bx_uv(&mut self, mat: Handle<StandardMaterial>, w: f32, h: f32, d: f32, x: f32, y: f32, z: f32, rx: u32, ry: u32) {
        let cube = self.cube.clone();
        self.parts.push((
            cube,
            mat,
            Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, h, d)),
            Vec2::new(rx.max(1) as f32, ry.max(1) as f32),
        ));
    }

    fn flat(&mut self, mat: Handle<StandardMaterial>, w: f32, d: f32, x: f32, y: f32, z: f32) {
        let plane = self.plane.clone();
        self.put(plane, mat, Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, 1.0, d)));
    }
}

fn spawn_buildings(
    mut commands: Commands,
    world: Res<WorldMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mats: &mut Assets<StandardMaterial> = &mut materials;
    let mut kit = Kit::new(&mut meshes, &mut images);
    let mut rng = Rng(0xc2b2_ae35);
    let mut wrng = Rng(0x9e37_79b9);

    let flat = Quat::from_rotation_x(-FRAC_PI_2);
    let pool = meshes.add(Circle::new(7.0));
    let lawn = meshes.add(Circle::new(22.0));
    let mast = meshes.add(Cylinder::new(0.15, 10.0));
    let tank = meshes.add(Cylinder::new(1.2, 2.4));
    let chimney = meshes.add(ConicalFrustum { radius_top: 1.1, radius_bottom: 1.5, height: 22.0 });
    let chimney_cap = meshes.add(Cylinder::new(1.2, 1.2));
    let roof = meshes.add(Cone { radius: 10.2, height: 4.0 }.mesh().resolution(4));

    let mut trees: Vec<Vec2> = Vec::new();
    let mut palms: Vec<Vec2> = Vec::new();
    let mut lamps: Vec<Vec2> = Vec::new();
    let mut mangroves: Vec<Vec2> = Vec::new();
    let hummock = meshes.add(ConicalFrustum { radius_top: 0.8, radius_bottom: 1.0, height: 0.8 });
    let roof_rot = Quat::from_rotation_y(FRAC_PI_4);

    for i in 0..N {
        for j in 0..N {
            let (x0, z0) = (i as f32 * CELL, j as f32 * CELL);
            let zn = world.zone_at(x0 + 1.0, z0 + 1.0);
            let (bx, bz) = (x0 + RD, z0 + RD);
            let (cx, cz) = (bx + 20.0, bz + 20.0);
            match zn {
                b'.' => continue,
                b's' => {
                    let m = kit.solid(mats, 0x5a4a2e);
                    for _ in 0..5 {
                        let x = x0 + rng.range(6.0, 54.0);
                        let z = z0 + rng.range(6.0, 54.0);
                        let r = rng.range(2.5, 5.0);
                        if world.lfs(x, z) < 0.55 || world.lf(x, z) > 0.2 {
                            continue;
                        }
                        kit.put(hummock.clone(), m.clone(), Transform::from_xyz(x, 0.05, z).with_scale(Vec3::new(r, 1.0, r)));
                        for _ in 0..2 {
                            let mx = x + rng.range(-r, r) * 0.6;
                            let mz = z + rng.range(-r, r) * 0.6;
                            mangroves.push(Vec2::new(mx, mz));
                        }
                    }
                    continue;
                }
                b'u' => {
                    let zc = z0 + 10.0;
                    let m = kit.solid(mats, 0x2b2e3a);
                    kit.flat(m, CELL, 18.4, x0 + 30.0, 0.03, zc);
                    let rail = kit.solid(mats, 0xc8c8d0);
                    for o in [-9.4f32, 9.4] {
                        kit.bx(rail.clone(), CELL, 1.0, 0.4, x0 + 30.0, 0.5, zc + o);
                    }
                    let pil = kit.solid(mats, 0x888890);
                    for o in [10.0f32, 30.0, 50.0] {
                        for p in [-8.0f32, 8.0] {
                            kit.bx(pil.clone(), 1.6, 4.0, 1.6, x0 + o, -1.8, zc + p);
                        }
                    }
                    continue;
                }
                b'k' => {
                    let (x, z) = (x0 + 30.0, z0 + 30.0);
                    let g = kit.solid(mats, 0x4f9a45);
                    kit.put(lawn.clone(), g, Transform::from_xyz(x, 0.03, z).with_rotation(flat));
                    for k in 0..7 {
                        let a = k as f32 * 0.9;
                        palms.push(Vec2::new(x + a.cos() * 17.0, z + a.sin() * 17.0));
                    }
                    let dock = kit.solid(mats, 0x8a6a3a);
                    kit.bx(dock, 3.0, 0.3, 16.0, x, 0.1, z + 34.0);
                    let pad = kit.basic(mats, 0x3a3d46);
                    kit.flat(pad, 11.0, 11.0, x, 0.08, z);
                    continue;
                }
                _ => {}
            }

            let kerb = kit.solid(mats, 0x8d8d92);
            kit.flat(kerb, 42.4, 42.4, cx, 0.012, cz);
            let ground = kit.solid(mats, zone_color(zn));
            kit.flat(ground, 40.0, 40.0, cx, 0.02, cz);
            lamps.push(Vec2::new(bx + 1.5, bz + 1.5));

            match zn {
                b't' => {
                    let hue = pick(&mut rng, 6);
                    let h = rng.range(40.0, 110.0);
                    let w = wrng.range(22.0, 30.0);
                    let h2 = rng.range(10.0, 24.0);
                    let w2 = w * 0.6;
                    let m = kit.bmat(mats, hue, None);
                    kit.bx_uv(m, w, h, w, cx, h / 2.0, cz, (w / 8.0).round() as u32, (h / 8.5).round() as u32);
                    let m = kit.bmat(mats, hue, None);
                    kit.bx_uv(m, w2, h2, w2, cx, h + h2 / 2.0, cz, 2, 2);
                    let n = kit.neon(mats, &mut rng, Vec3::new(cx, h + h2 + 0.5, cz));
                    kit.bx(n, w2 + 0.6, 1.0, w2 + 0.6, cx, h + h2 + 0.5, cz);
                    let grey = kit.solid(mats, 0x999999);
                    kit.put(mast.clone(), grey, Transform::from_xyz(cx, h + h2 + 5.0, cz));
                    let unit = kit.solid(mats, 0x8a8f99);
                    for _ in 0..3 {
                        let sx = rng.range(1.5, 3.0);
                        let sy = rng.range(1.0, 2.0);
                        let sz = rng.range(1.5, 3.0);
                        let ox = rng.range(-w2 / 2.0 + 2.0, w2 / 2.0 - 2.0);
                        let oz = rng.range(-w2 / 2.0 + 2.0, w2 / 2.0 - 2.0);
                        kit.bx(unit.clone(), sx, sy, sz, cx + ox, h + h2 + 2.0, cz + oz);
                    }
                    let tm = kit.solid(mats, 0x6a5a4a);
                    kit.put(tank.clone(), tm, Transform::from_xyz(cx + w2 / 2.0 - 2.0, h + h2 + 2.2, cz - w2 / 2.0 + 2.0));
                }
                b'h' if i == 3 && j == 3 => {
                    trees.push(Vec2::new(bx + 5.0, bz + 6.0));
                    trees.push(Vec2::new(bx + 16.0, bz + 8.0));
                    trees.push(Vec2::new(bx + 8.0, bz + 16.0));
                }
                b'h' => {
                    for a in 0..4 {
                        let ox = if a % 2 == 1 { 10.5 } else { -10.5 };
                        let oz = if a >> 1 == 1 { 10.5 } else { -10.5 };
                        let h = rng.range(4.5, 6.5);
                        let hue = pick(&mut rng, 6);
                        let col = PASTEL[pick(&mut rng, 6)];
                        let m = kit.bmat(mats, hue, Some(col));
                        kit.bx(m, 13.0 * 0.72, h, 13.0 * 0.72, cx + ox, h / 2.0, cz + oz);
                        let rm = kit.solid(mats, ROOF[pick(&mut rng, 4)]);
                        kit.put(
                            roof.clone(),
                            rm,
                            Transform::from_xyz(cx + ox, h + 2.0, cz + oz)
                                .with_rotation(roof_rot)
                                .with_scale(Vec3::new(0.72, 1.0, 0.72)),
                        );
                    }
                    trees.push(Vec2::new(cx, cz));
                    let hedge = kit.solid(mats, 0x2f6f35);
                    for q in [[0.0f32, -17.0, 34.0, 0.7], [0.0, 17.0, 34.0, 0.7], [-17.0, 0.0, 0.7, 34.0], [17.0, 0.0, 0.7, 34.0]] {
                        kit.bx(hedge.clone(), q[2], 0.9, q[3], cx + q[0], 0.45, cz + q[1]);
                    }
                }
                b'b' => {
                    let m = kit.solid(mats, 0xf4f1ea);
                    kit.bx(m, 16.0, 5.0, 12.0, cx - 5.0, 2.5, cz - 4.0);
                    let m = kit.solid(mats, 0x777777);
                    kit.bx(m, 17.0, 0.5, 13.0, cx - 5.0, 5.2, cz - 4.0);
                    let m = kit.solid(mats, 0x6ec6ff);
                    kit.bx(m, 10.0, 2.4, 0.3, cx - 5.0, 2.6, cz + 2.2);
                    let m = kit.solid(mats, 0x2aa8e0);
                    kit.flat(m, 9.0, 6.0, cx + 9.0, 0.06, cz + 8.0);
                    for _ in 0..5 {
                        let x = cx + rng.range(-16.0, 16.0);
                        let z = cz + rng.range(-16.0, 16.0);
                        palms.push(Vec2::new(x, z));
                    }
                }
                b'i' => {
                    let m = kit.solid(mats, 0x8a8f99);
                    kit.bx(m, 30.0, 10.0, 14.0, cx, 5.0, cz - 10.0);
                    let top = kit.solid(mats, 0x555a66);
                    kit.bx(top.clone(), 31.0, 0.6, 15.0, cx, 10.3, cz - 10.0);
                    let m = kit.solid(mats, 0x9a8f85);
                    kit.bx(m, 30.0, 8.0, 12.0, cx, 4.0, cz + 10.0);
                    kit.bx(top, 31.0, 0.6, 13.0, cx, 8.3, cz + 10.0);
                    let m = kit.solid(mats, 0xb0b0b0);
                    kit.put(chimney.clone(), m, Transform::from_xyz(cx + 12.0, 11.0, cz));
                    let m = kit.solid(mats, 0xc03030);
                    kit.put(chimney_cap.clone(), m, Transform::from_xyz(cx + 12.0, 22.0, cz));
                    for (k, c) in [0xc0392b, 0x2e86c1, 0xd4ac0d].into_iter().enumerate() {
                        let m = kit.solid(mats, c);
                        kit.bx(m, 6.0, 2.6, 2.4, cx - 10.0 + k as f32 * 8.0, 1.3, cz + 0.5);
                    }
                }
                b'g' | b'd' => {}
                b'p' => {
                    let m = kit.solid(mats, 0x2a9fd8);
                    kit.put(pool.clone(), m, Transform::from_xyz(cx, 0.06, cz).with_rotation(flat));
                    for _ in 0..12 {
                        let a = rng.range(0.0, 6.28);
                        let r = rng.range(10.0, 18.0);
                        trees.push(Vec2::new(cx + a.cos() * r, cz + a.sin() * r));
                    }
                }
                _ => {
                    let h = rng.range(14.0, 28.0);
                    let h2 = rng.range(10.0, 20.0);
                    let m = kit.bmat(mats, i % 6, None);
                    kit.bx_uv(m, 15.0, h, 28.0, cx - 9.0, h / 2.0, cz, 2, (h / 8.0).round() as u32);
                    let m = kit.bmat(mats, (i + 2) % 6, None);
                    kit.bx_uv(m, 15.0, h2, 28.0, cx + 9.0, h2 / 2.0, cz, 2, (h2 / 8.0).round() as u32);
                    let n = kit.neon(mats, &mut rng, Vec3::new(cx - 9.0, h + 0.4, cz));
                    kit.bx(n, 16.0, 0.8, 29.0, cx - 9.0, h + 0.4, cz);
                }
            }
        }
    }

    for i in 0..N as i32 {
        for j in 0..N as i32 {
            if world.wild(i, j) {
                continue;
            }
            for o in [26.0f32, 50.0] {
                let odd = (i + j + if o > 30.0 { 1 } else { 0 }) & 1 == 1;
                let sd = if odd { 11.4 } else { -11.4 };
                let (x, z) = (i as f32 * CELL + o, j as f32 * CELL + 10.0 + sd);
                if !world.water(x, z) {
                    lamps.push(Vec2::new(x, z));
                }
                let (x, z) = (i as f32 * CELL + 10.0 + sd, j as f32 * CELL + o);
                if !world.water(x, z) {
                    lamps.push(Vec2::new(x, z));
                }
            }
        }
    }

    let trunk = meshes.add(ConicalFrustum { radius_top: 0.3, radius_bottom: 0.45, height: 3.0 });
    let crown = meshes.add(Sphere::new(2.4).mesh().ico(1).expect("ico"));
    let crown2 = meshes.add(Sphere::new(1.7).mesh().ico(1).expect("ico"));
    let tm = kit.solid(mats, 0x6b4a2a);
    let c1 = kit.solid(mats, 0x2f8a3f);
    let c2 = kit.solid(mats, 0x49a850);
    for (k, p) in trees.iter().enumerate() {
        kit.put(trunk.clone(), tm.clone(), Transform::from_xyz(p.x, 1.5, p.y));
        let s = 0.8 + (k % 5) as f32 * 0.12;
        kit.put(crown.clone(), c1.clone(), Transform::from_xyz(p.x, 4.4, p.y).with_scale(Vec3::splat(s)));
        let s = 0.8 + (k % 4) as f32 * 0.12;
        kit.put(crown2.clone(), c2.clone(), Transform::from_xyz(p.x + 1.2, 5.4, p.y - 0.8).with_scale(Vec3::splat(s)));
    }
    drop(trees);

    let palm_trunk = meshes.add(ConicalFrustum { radius_top: 0.22, radius_bottom: 0.38, height: 8.0 });
    let pt = kit.solid(mats, 0x8a6a3a);
    let leaf = kit.solid(mats, 0x2fa84a);
    let leaf_scale = Vec3::new(0.55, 0.08, 4.2);
    for p in &palms {
        kit.put(palm_trunk.clone(), pt.clone(), Transform::from_xyz(p.x, 4.0, p.y));
        for k in 0..7 {
            let a = k as f32 * TAU / 7.0 + p.x;
            let cube = kit.cube.clone();
            kit.put(
                cube,
                leaf.clone(),
                Transform::from_xyz(p.x + a.sin() * 2.1 * 0.9, 8.2 - 2.1 * 0.43, p.y + a.cos() * 2.1 * 0.9)
                    .with_rotation(Quat::from_euler(EulerRot::YXZ, a, 0.45, 0.0))
                    .with_scale(leaf_scale),
            );
        }
    }
    drop(palms);

    let mang_trunk = meshes.add(ConicalFrustum { radius_top: 0.3, radius_bottom: 0.45, height: 3.0 });
    let mang_crown = meshes.add(Sphere::new(2.3).mesh().ico(0).expect("ico"));
    let mt = kit.solid(mats, 0x4a3a28);
    let mc = kit.solid(mats, 0x2d5a2a);
    for (k, p) in mangroves.iter().enumerate() {
        kit.put(mang_trunk.clone(), mt.clone(), Transform::from_xyz(p.x, 1.4, p.y));
        let q = 0.8 + (k % 4) as f32 * 0.15;
        kit.put(mang_crown.clone(), mc.clone(), Transform::from_xyz(p.x, 3.9, p.y).with_scale(Vec3::new(q, 0.8 * q, q)));
    }
    drop(mangroves);

    let pole = meshes.add(Cylinder::new(0.12, 7.0));
    let bulb = meshes.add(Sphere::new(0.5));
    let pm = kit.solid(mats, 0x444444);
    let bm = kit.basic(mats, 0x777777);
    commands.insert_resource(LampMaterial(Some(bm.clone())));
    for p in &lamps {
        kit.put(pole.clone(), pm.clone(), Transform::from_xyz(p.x, 3.5, p.y));
        kit.put(bulb.clone(), bm.clone(), Transform::from_xyz(p.x, 7.2, p.y));
    }

    let mut glow: Vec<GlowPoint> = Vec::with_capacity(lamps.len() + kit.glow.len());
    glow.extend(lamps.iter().map(|p| GlowPoint::lamp(*p)));
    drop(lamps);
    glow.append(&mut kit.glow);
    commands.insert_resource(GlowPoints(glow));
    commands.insert_resource(FacadeMaterials(kit.building.values().cloned().collect()));

    // Детали сливаются в общие меши по чанкам и материалам (batch.rs); то, что слить нельзя, спавнится отдельно.
    let mut batch = StaticBatch::new();
    for (mesh, mat, t, uv) in kit.parts {
        let merged = meshes.get(&mesh).is_some_and(|m| batch.add_uv(m, &mat, t, uv));
        if !merged {
            commands.spawn((Mesh3d(mesh), MeshMaterial3d(mat), t));
        }
    }
    batch.spawn(&mut commands, &mut meshes);
}