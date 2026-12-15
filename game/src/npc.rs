use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::core::{CameraRig, LoopSet, Npc, PlayMode, Player, Vehicle};
use crate::police::FootCop;
use crate::vehicles::{CarType, CurrentCar};
use crate::world::{WorldMap, CELL, N, RD, WS};

// Sidewalk NPCs ported from js/characters/sidewalk-npc.js (ringP, spawnNpc),
// the ring branch and death state of npcStep in js/player/health.js:95-223,
// hurt in js/weapons/weapons.js:342-364 and hitting/flight in js/vehicles/collisions.js:160-214.
// Difference from JS: a flying or dead NPC does not walk its ring meanwhile.
// TODO: free, wander, gang, dance, cash and home kinds; human models and limb animation.

pub const RL: f32 = 37.0;
const RL4: f32 = 4.0 * RL;
/// Visibility radius squared (16900 = 130 m).
const VIS_DIST_SQ: f32 = 16900.0;
/// 110 from npc.js re-spawned as ring NPCs plus 150 more in sidewalk-npc.js.
const NPC_COUNT: usize = 260;

/// Ring walker state (fields of the JS NPC objects).
#[derive(Component, Debug, Default)]
pub struct Walker {
    pub bi: i32,
    pub bj: i32,
    pub s: f32,
    pub dir: f32,
    pub off: f32,
    pub sp: f32,
    pub flee: f32,
    pub ph: f32,
    pub hd: f32,
    pub hp: f32,
    pub dead: f32,
    // Flight after being hit by a car (fvx, fvz, fvy, fy, fsp, rh).
    pub fvx: f32,
    pub fvz: f32,
    pub fvy: f32,
    pub fy: f32,
    pub fsp: f32,
    pub rh: f32,
    pub spin: f32,
    /// Corpse loot (n.loot) and its timer (n.lt), sound-ammo.js:1907-1931.
    pub loot: Option<Loot>,
    pub lt: f32,
}

/// n.loot in sound-ammo.js:1917-1921: cash and whether ammo is inside (LOOTT items are not ported).
#[derive(Clone, Copy, Debug)]
pub struct Loot {
    pub c: u32,
    pub a: bool,
}

/// Deterministic stand-in for Math.random.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.next() * (b - a)
    }
}

#[derive(Resource)]
struct NpcRng(Rng);

/// ringP in sidewalk-npc.js: position (x, z) and walking direction (dx, dz) on the block ring.
pub fn ring_p(bi: i32, bj: i32, s: f32, off: f32) -> (f32, f32, f32, f32) {
    let off_rd = RD + 1.5;
    let bx = bi as f32 * CELL + off_rd;
    let bz = bj as f32 * CELL + off_rd;
    let mut s = s % RL4;
    if s < 0.0 {
        s += RL4;
    }
    let sd = (s / RL) as i32;
    let u = s - sd as f32 * RL;
    match sd {
        0 => (bx + u, bz + off, 1.0, 0.0),
        1 => (bx + RL - off, bz + u, 0.0, 1.0),
        2 => (bx + RL - u, bz + RL - off, -1.0, 0.0),
        _ => (bx + off, bz + RL - u, 0.0, -1.0),
    }
}

/// isBn in map-zones.js.
fn blocked_n(world: &WorldMap, x: f32, z: f32) -> bool {
    x < -25.0 || z < -25.0 || x > WS + 25.0 || z > WS + 25.0 || world.blocked(x, z) || world.water(x, z)
}

/// Random non-wild block, as in spawnNpc.
fn pick_block(world: &WorldMap, rng: &mut Rng) -> (i32, i32) {
    let n = N as f32;
    let (mut i, mut j) = (0, 0);
    for _ in 0..1000 {
        i = (rng.next() * n) as i32;
        j = (rng.next() * n) as i32;
        if !world.wild(i, j) {
            break;
        }
    }
    (i, j)
}

/// Ring placement part of spawnNpc; keeps sp and ph like the JS re-spawn.
fn place_on_ring(world: &WorldMap, rng: &mut Rng, n: &mut Walker) -> (f32, f32) {
    let (i, j) = pick_block(world, rng);
    n.bi = i;
    n.bj = j;
    n.s = rng.range(0.0, RL4);
    n.dir = if rng.next() < 0.5 { 1.0 } else { -1.0 };
    n.off = rng.range(-1.0, 1.0);
    n.hp = 3.0;
    n.dead = 0.0;
    n.flee = 0.0;
    n.hd = 0.0;
    n.fvx = 0.0;
    n.fvz = 0.0;
    n.fvy = 0.0;
    n.fy = 0.0;
    n.rh = 0.0;
    n.spin = 0.0;
    n.loot = None;
    n.lt = 0.0;
    let (x, z, _, _) = ring_p(n.bi, n.bj, n.s, n.off);
    (x, z)
}

/// hurt in weapons.js:342-364 (no hit flash yet).
pub fn hurt(n: &mut Walker, d: f32) {
    if n.dead > 0.0 {
        return;
    }
    n.hp -= d;
    n.flee = 6.0;
    if n.hp <= 0.0 {
        n.dead = 3.0;
    }
}

/// Closest ring parameters for a point (x, z): an ejected or killed driver
/// starts on the ring of the block he was dropped on (eject in vehicles-extra.js).
pub fn walker_at(x: f32, z: f32) -> Walker {
    let mut n = Walker::default();
    n.bi = ((x / CELL).floor() as i32).clamp(0, N as i32 - 1);
    n.bj = ((z / CELL).floor() as i32).clamp(0, N as i32 - 1);
    let off = 1.0;
    let bx = n.bi as f32 * CELL + RD + 1.5;
    let bz = n.bj as f32 * CELL + RD + 1.5;
    // Nearest point on each of the four ring sides (ring_p sides 0..3).
    let cands = [
        (0.0f32, (x - bx).clamp(0.0, RL)),
        (1.0, (z - bz).clamp(0.0, RL)),
        (2.0, (bx + RL - x).clamp(0.0, RL)),
        (3.0, (bz + RL - z).clamp(0.0, RL)),
    ];
    let (sd, u) = cands
        .into_iter()
        .min_by(|a, b| {
            let pa = ring_p(n.bi, n.bj, a.0 * RL + a.1, off);
            let pb = ring_p(n.bi, n.bj, b.0 * RL + b.1, off);
            let da = (pa.0 - x).powi(2) + (pa.1 - z).powi(2);
            let db = (pb.0 - x).powi(2) + (pb.1 - z).powi(2);
            da.total_cmp(&db)
        })
        .unwrap();
    n.s = sd * RL + u;
    n.off = off;
    n.dir = 1.0;
    n
}

/// Spawns a walker entity with the capsule visual used by spawn_npcs and
/// police.rs foot cops.
pub fn spawn_walker(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    x: f32,
    z: f32,
    n: Walker,
    shirt: u32,
) -> Entity {
    // mkNpcModel in characters/npc.js:16 — mkHumanX with the given shirt colour.
    let look = crate::human::HumanLook {
        shirt,
        pants: 0x1b1b22,
        skin: crate::human::skin_at(x, z),
        hair: 0x111111,
        hat: None,
        shoes: 0x222226,
        watch: false,
    };
    let root = commands
        .spawn((Npc, n, Transform::from_xyz(x, 0.0, z), Visibility::default()))
        .id();
    crate::human::spawn_human(commands, meshes, materials, root, &look);
    root
}

pub struct NpcPlugin;

impl Plugin for NpcPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(NpcRng(Rng(0x1b87_3593)))
            .add_systems(Startup, spawn_npcs)
            .add_systems(Update, npc_step.in_set(LoopSet::Simulation))
            .add_systems(Update, npc_car_hits.in_set(LoopSet::Simulation).after(npc_step));
    }
}

fn spawn_npcs(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world: Res<WorldMap>,
) {
    let mut rng = Rng(0x6c07_8965);
    for _ in 0..NPC_COUNT {
        let mut n = Walker::default();
        n.ph = rng.next() * 9.0;
        n.sp = rng.range(1.3, 2.4);
        let (x, z) = place_on_ring(&world, &mut rng, &mut n);
        // Shirt colour: setHSL(random, 0.4-0.8, 0.35-0.6) in mkNpcModel.
        let hue = ((rng.next() * 12.0) as u32 % 12) as f32 * 30.0;
        let _ = (rng.next(), rng.next());
        let color = crate::human::color_to_u32(Color::hsl(hue, 0.6, 0.48));
        let look = crate::human::HumanLook {
            shirt: color,
            pants: 0x1b1b22,
            skin: crate::human::skin_at(x, z),
            hair: 0x111111,
            hat: None,
            shoes: 0x222226,
            watch: false,
        };
        let root = commands
            .spawn((Npc, n, Transform::from_xyz(x, 0.0, z), Visibility::default()))
            .id();
        crate::human::spawn_human(&mut commands, &mut *meshes, &mut *materials, root, &look);
    }
}

/// Death state and ring branch of npcStep in health.js:111-197.
fn npc_step(
    time: Res<Time>,
    world: Res<WorldMap>,
    mut rng: ResMut<NpcRng>,
    players: Query<&Transform, (With<Player>, Without<Npc>)>,
    // Foot cops (police.rs) are Walker NPCs too, but police.rs moves them and removes them when they die.
    mut npcs: Query<
        (&mut Transform, &mut Visibility, &mut Walker),
        (With<Npc>, Without<FootCop>, Without<crate::gangs::Gang>),
    >,
) {
    let dt = time.delta_secs();
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    for (mut t, mut vis, mut n) in npcs.iter_mut() {
        let (dx, dz) = (t.translation.x - px, t.translation.z - pz);
        *vis = if dx * dx + dz * dz < VIS_DIST_SQ { Visibility::Inherited } else { Visibility::Hidden };

        if n.dead > 0.0 {
            // health.js:112-116: a corpse with loot stays down until the loot timer runs out.
            if n.loot.is_some() && n.lt > 0.0 {
                n.lt -= dt;
                n.dead = (n.dead - dt).max(0.02);
            } else {
                n.dead -= dt;
            }
            let f = ((3.0 - n.dead) * 4.0).min(1.0);
            t.rotation = Quat::from_euler(EulerRot::YXZ, n.hd, -FRAC_PI_2 * f, 0.0);
            t.translation.y = 0.15 * f;
            if n.dead <= 0.0 {
                let (x, z) = place_on_ring(&world, &mut rng.0, &mut n);
                t.translation = Vec3::new(x, 0.0, z);
                t.rotation = Quat::IDENTITY;
            }
            continue;
        }
        if n.fy > 0.0 {
            // Flight is handled by npc_car_hits.
            continue;
        }

        let mut sp = n.sp;
        if n.flee > 0.0 {
            n.flee -= dt;
            sp = 5.5;
            // Pick the ring direction that leads away from the player.
            let a = ring_p(n.bi, n.bj, n.s + 3.0, n.off);
            let b = ring_p(n.bi, n.bj, n.s - 3.0, n.off);
            let (adx, adz) = (a.0 - px, a.1 - pz);
            let (bdx, bdz) = (b.0 - px, b.1 - pz);
            n.dir = if adx * adx + adz * adz > bdx * bdx + bdz * bdz { 1.0 } else { -1.0 };
        }
        n.s += n.dir * sp * dt;
        let p = ring_p(n.bi, n.bj, n.s, n.off);
        t.translation = Vec3::new(p.0, 0.0, p.1);
        n.hd = (p.2 * n.dir).atan2(p.3 * n.dir);
        t.rotation = Quat::from_rotation_y(n.hd);
        n.ph += dt * sp * 1.7;
    }
}

/// Player's car hitting NPCs and their flight, collisions.js:160-214.
fn npc_car_hits(
    time: Res<Time>,
    world: Res<WorldMap>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    mut rng: ResMut<NpcRng>,
    mut rig: ResMut<CameraRig>,
    mut cars: Query<(&Transform, &mut Vehicle, &CarType), Without<Npc>>,
    mut npcs: Query<(&mut Transform, &Visibility, &mut Walker), With<Npc>>,
) {
    let dt = time.delta_secs();

    if *mode == PlayMode::Drive {
        if let Some(e) = cur.0 {
            if let Ok((ct, mut c, ty)) = cars.get_mut(e) {
                if c.v.abs() > 4.0 {
                    let (s, k) = c.heading.sin_cos();
                    let l2 = ty.l / 2.0 + 0.4;
                    let w2 = ty.w / 2.0 + 0.4;
                    let (cx, cz) = (ct.translation.x, ct.translation.z);
                    for (t, vis, mut n) in npcs.iter_mut() {
                        if n.dead > 0.0 || n.rh > 0.0 || *vis == Visibility::Hidden {
                            continue;
                        }
                        let (dx, dz) = (t.translation.x - cx, t.translation.z - cz);
                        if dx * dx + dz * dz > 36.0 {
                            continue;
                        }
                        let a = dx * s + dz * k;
                        let b = dx * k - dz * s;
                        if a.abs() < l2 && b.abs() < w2 {
                            let av = c.v.abs();
                            let sd = if b < 0.0 { -1.0 } else { 1.0 };
                            n.fvx = s * c.v * 0.8 + k * sd * av * 0.25;
                            n.fvz = k * c.v * 0.8 - s * sd * av * 0.25;
                            n.fvy = (3.0 + av * 0.45).min(13.0);
                            n.fy = 0.05;
                            let sign = if rng.0.next() < 0.5 { -1.0 } else { 1.0 };
                            n.fsp = sign * (av * 0.5).min(12.0);
                            n.rh = 0.6;
                            hurt(&mut n, if av > 9.0 { 99.0 } else { 2.0 });
                            c.v *= 0.92;
                            rig.shake += (av * 0.02).min(0.4);
                        }
                    }
                }
            }
        }
    }

    for (mut t, _, mut n) in npcs.iter_mut() {
        if n.rh > 0.0 {
            n.rh -= dt;
        }
        if !(n.fy > 0.0) {
            continue;
        }
        n.fvy -= 26.0 * dt;
        n.fy += n.fvy * dt;
        let nx = t.translation.x + n.fvx * dt;
        let nz = t.translation.z + n.fvz * dt;
        if !blocked_n(&world, nx, nz) {
            t.translation.x = nx;
            t.translation.z = nz;
        } else {
            n.fvx *= -0.3;
            n.fvz *= -0.3;
        }
        if n.fy <= 0.0 {
            n.fy = 0.0;
            n.fvx = 0.0;
            n.fvz = 0.0;
            n.fvy = 0.0;
            n.spin = 0.0;
            t.translation.y = 0.0;
            t.rotation = Quat::from_rotation_y(n.hd);
        } else {
            t.translation.y = n.fy;
            n.spin += n.fsp * dt;
            t.rotation = Quat::from_euler(EulerRot::YXZ, n.hd, 0.0, n.spin);
        }
    }
}
