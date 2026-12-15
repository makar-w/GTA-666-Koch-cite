use std::f32::consts::PI;

use bevy::prelude::*;

use crate::core::{LoopSet, Npc, PlayMode, Player, Vehicle};
use crate::fx::BeamQueue;
use crate::health::DamageQueue;
use crate::human::HumanLook;
use crate::npc::Walker;
use crate::police::FootCop;
use crate::player::Sneak;
use crate::vehicles::{CarType, CurrentCar, Kind, Rng};
use crate::world::{WorldMap, CELL};

/// Gang zone GZ in gangs.js: three gangs with home blocks, radius 48.
pub struct GangZone {
    pub x: f32,
    pub z: f32,
    pub r: f32,
    /// Shirt/hat colour.
    pub c: u32,
    /// G.quiet: stealth zones react quietly to noise (none in the base game).
    pub quiet: bool,
}

pub const GZ: [GangZone; 3] = [
    GangZone { x: 7.0 * CELL + 40.0, z: 2.0 * CELL + 40.0, r: 48.0, c: 0xcc2222, quiet: false },
    GangZone { x: 8.0 * CELL + 40.0, z: 4.0 * CELL + 40.0, r: 48.0, c: 0x8a2be2, quiet: false },
    GangZone { x: 6.0 * CELL + 40.0, z: 5.0 * CELL + 40.0, r: 48.0, c: 0xe07a1a, quiet: false },
];

/// Gang NPC (kind 'gang' in gangs.js): hp 6, speed 2.5.
#[derive(Component, Debug)]
pub struct Gang {
    pub zone: usize,
}

/// gangStep state (combat/stealth.js:224-370): st 0 calm / 1 suspicious / 2 alerted,
/// aw awareness meter, alT alert timer, sil stealth-takedown flag.
#[derive(Component, Debug, Default)]
pub struct GangAi {
    pub st: u8,
    pub aw: f32,
    pub al_t: f32,
    pub sil: bool,
    pub cd: f32,
    pub bh: f32,
    pub id: f32,
    pub home: (f32, f32),
    /// Head entity of the gMark alert sprite (stealth.js:211-231).
    pub mark: Option<Entity>,
}

/// The two gMark textures (MKT in stealth.js:212-227).
#[derive(Resource, Debug, Clone)]
pub struct GangMarkTex {
    q: Handle<Image>,
    ex: Handle<Image>,
}

/// Alert sprite of one gangster: per-entity material so opacity can vary.
#[derive(Component, Debug)]
struct GangMark {
    mat: Handle<StandardMaterial>,
}

/// G.alarm per zone.
#[derive(Resource, Debug, Default)]
pub struct GangZoneState {
    pub alarm: [f32; 3],
}

/// Queued gangNoise(x, z, r) calls: gunStep 60 (weapons.js:386), boom 90
/// (car-shooting.js:195), carHurt 30 (collisions.js:41).
#[derive(Resource, Debug, Default)]
pub struct ShotNoise(pub Vec<(f32, f32, f32)>);

#[derive(Resource)]
pub struct GangRng(pub Rng);

/// Player speed for the vision tables, tracked between frames (spd in gangStep).
#[derive(Resource, Debug, Default)]
pub struct LastPlayerState {
    pos: Vec2,
    spd: f32,
    init: bool,
}

/// gLos in combat/stealth.js:92-101: building line-of-sight, checked every 2.5 m.
fn los(world: &WorldMap, x1: f32, z1: f32, x2: f32, z2: f32) -> bool {
    let d = (x2 - x1).hypot(z2 - z1);
    if d < 1e-4 {
        return true;
    }
    let (ux, uz) = ((x2 - x1) * 2.5 / d, (z2 - z1) * 2.5 / d);
    let mut t = 2.5;
    while t < d {
        if world.blocked(x1 + ux * t, z1 + uz * t) {
            return false;
        }
        t += 2.5;
    }
    true
}

fn wrap_a(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn spawn_gangs(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let tex = GangMarkTex {
        q: images.add(crate::textures::alert_mark(false)),
        ex: images.add(crate::textures::alert_mark(true)),
    };
    commands.insert_resource(tex.clone());
    let mut rng = Rng(0x5dee_ce66);
    for (gi, g) in GZ.iter().enumerate() {
        for _ in 0..7 {
            let a = rng.range(0.0, 6.28);
            let r = rng.range(4.0, 13.0);
            let (px, pz) = (g.x + a.cos() * r, g.z + a.sin() * r);
            let mut n = crate::npc::walker_at(px, pz);
            n.sp = 2.5;
            n.hp = 6.0;
            let mut ai = GangAi {
                st: 0,
                aw: 0.0,
                al_t: 0.0,
                sil: false,
                cd: rng.range(0.0, 1.0),
                bh: rng.range(0.0, 6.28),
                id: rng.range(0.0, 6.28),
                home: (px, pz),
                mark: None,
            };
            let look = HumanLook {
                shirt: g.c,
                pants: 0x1b1b22,
                skin: crate::human::skin_at(px, pz),
                hair: 0x111111,
                hat: Some(g.c),
                shoes: 0xeeeeee,
                watch: true,
            };
            let root = commands
                .spawn((Npc, n, Transform::from_xyz(px, 0.0, pz), Visibility::default()))
                .id();
            crate::human::spawn_human(&mut commands, &mut meshes, &mut materials, root, &look);
            // gMark sprite above the head (n.mk, stealth.js:213-224).
            let mark = spawn_mark(&mut commands, &mut meshes, &mut materials, &tex);
            commands.entity(root).add_child(mark);
            ai.mark = Some(mark);
            commands.entity(root).insert((Gang { zone: gi }, ai));
        }
    }
}

/// n.mk in gMark (stealth.js:213-224): 0.55 quad 2.4 m above the feet,
/// transparent, unlit, no backface culling (billboarded every frame).
fn spawn_mark(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    tex: &GangMarkTex,
) -> Entity {
    let mat = materials.add(StandardMaterial {
        base_color_texture: Some(tex.q.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let mesh = meshes.add(Mesh::from(Rectangle::new(0.55, 0.55)));
    commands.spawn((
        GangMark { mat: mat.clone() },
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_xyz(0.0, 2.4, 0.0),
        Visibility::Hidden,
    ))
    .id()
}

/// gangStep in combat/stealth.js:224-370 (third-person path), plus the gAlert spread,
/// gangNoise consumption and the gMark billboard update. The shootP beam goes through
/// fx::BeamQueue.
#[allow(clippy::too_many_arguments)]
fn gang_step(
    time: Res<Time>,
    mode: Res<PlayMode>,
    world: Res<WorldMap>,
    light: Res<crate::night::DayLight>,
    sneak: Res<Sneak>,
    cur: Res<CurrentCar>,
    cars: Query<(&CarType, &Vehicle, &Transform)>,
    players: Query<&Transform, With<Player>>,
    mut pstate: ResMut<LastPlayerState>,
    mut zones: ResMut<GangZoneState>,
    mut noise: ResMut<ShotNoise>,
    mut dmg: ResMut<DamageQueue>,
    mut beams: ResMut<BeamQueue>,
    mut rng: ResMut<GangRng>,
    mut gangs: Query<
        (&mut Transform, &mut Walker, &Gang, &mut GangAi, &mut Visibility),
        (With<Npc>, Without<FootCop>, Without<Player>, Without<Vehicle>),
    >,
) {
    let dt = time.delta_secs();
    let tm = time.elapsed_secs();
    let Ok(pt) = players.single() else { return };
    let p = Vec2::new(pt.translation.x, pt.translation.z);
    pstate.spd = if pstate.init { p.distance(pstate.pos) / dt.max(1e-4) } else { 0.0 };
    pstate.pos = p;
    pstate.init = true;
    let (px, pz) = (p.x, p.y);
    let is_drive = *mode == PlayMode::Drive;
    let drive_v = if is_drive {
        cur.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |(_, v, _)| v.v.abs())
    } else {
        0.0
    };
    // can = !INT.on && !(drive && heli && y > 3); INT (panels/focus) is not ported.
    let can = if is_drive {
        cur.0.and_then(|e| cars.get(e).ok())
            .map_or(true, |(ty, _, t)| !(matches!(ty.kind, Kind::Heli) && t.translation.y > 3.0))
    } else {
        true
    };

    // gangNoise calls queued this frame.
    let noises: Vec<(f32, f32, f32)> = noise.0.drain(..).collect();
    // Zone alarm tick (the G.ft once-per-frame guard in gangStep).
    for a in zones.alarm.iter_mut() {
        if *a > 0.0 {
            *a -= dt;
        }
    }

    for (mut t, mut n, gi, mut ai, mut vis) in gangs.iter_mut() {
        // m.visible = dx² + dz² < 16900 in npcStep (130 m culling).
        *vis = if (t.translation.x - px) * (t.translation.x - px)
            + (t.translation.z - pz) * (t.translation.z - pz)
            < 16900.0
        {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if n.dead > 0.0 {
            continue;
        }
        let g = &GZ[gi.zone];
        n.flee = 0.0;
        let (nx, nz) = (t.translation.x, t.translation.z);
        let (dx0, dz0) = (px - nx, pz - nz);
        let pd = (dx0 * dx0 + dz0 * dz0).sqrt();
        let (pgx, pgz) = (px - g.x, pz - g.z);
        let pgd2 = pgx * pgx + pgz * pgz;
        let gr6 = g.r + 6.0;
        let in_z = pgd2 < gr6 * gr6;
        let (mut tx, mut tz) = ai.home;
        let mut seen = 0.0f32;
        let mut heard = 0.0f32;
        let mut dir_p = f32::NAN;

        if ai.st < 2 && zones.alarm[gi.zone] > 0.0 && in_z && can {
            ai.st = 2;
            ai.aw = 1.0;
            ai.al_t = 14.0;
        }
        if ai.st < 2 {
            if can && in_z {
                // Vision/hearing tables from gangStep (stealth.js:273-297):
                // sn = sneak && mode == 'walk'; sneak_step resets Sneak off walk mode.
                let sn = sneak.0;
                let still = !is_drive && pstate.spd < 0.3;
                let (mut vis, hear) = if is_drive {
                    (20.0f32, if drive_v > 2.0 { 16.0 } else { 6.0 })
                } else if sn {
                    if still { (5.0, 1.5) } else { (7.0, 2.5) }
                } else if pstate.spd > 6.0 {
                    (24.0, 12.0)
                } else if pstate.spd > 0.3 {
                    (15.0, 6.0)
                } else {
                    (9.0, 2.5)
                };
                // stealth.js:298: vis *= 1 - NIGHT * .35.
                vis *= 1.0 - light.night * 0.35;
                if pd < vis {
                    dir_p = dx0.atan2(dz0);
                    let a = wrap_a(dir_p - n.hd);
                    if a.abs() < if ai.st == 1 { 1.9 } else { 1.2 } && los(&world, nx, nz, px, pz) {
                        seen = 1.0 - pd / vis * 0.6;
                    }
                }
                if pd < hear {
                    heard = 1.0;
                }
                if pd < 1.1 {
                    heard = 3.0;
                }
            }
            if seen > 0.0 || heard > 0.0 {
                ai.aw = (ai.aw + dt * (seen * 1.6 + heard * 0.9)).min(1.2);
            } else {
                ai.aw = (ai.aw - dt * 0.3).max(0.0);
            }
            if ai.aw >= 1.0 {
                // gAlert(n, 0) on self; the spread pass wakes the zone mates.
                ai.st = 2;
                ai.aw = 1.0;
                ai.al_t = 18.0;
                ai.sil = false;
            } else {
                ai.st = if ai.aw > 0.3 { 1 } else { 0 };
            }
        }
        if ai.st == 2 {
            let los = can && pd < 50.0 && los(&world, nx, nz, px, pz);
            if los {
                ai.al_t = ai.al_t.max(10.0);
                if zones.alarm[gi.zone] < 8.0 {
                    zones.alarm[gi.zone] = 8.0;
                }
            }
            ai.al_t -= dt;
            let gr25 = g.r + 25.0;
            if ai.al_t <= 0.0 || !can || pgd2 > gr25 * gr25 {
                ai.st = 0;
                ai.aw = 0.45;
                ai.bh = n.hd;
            } else {
                if dir_p.is_nan() {
                    dir_p = dx0.atan2(dz0);
                }
                n.hd = dir_p;
                if pd > 16.0 {
                    tx = px;
                    tz = pz;
                }
                ai.cd -= dt;
                if los && pd < 45.0 && ai.cd <= 0.0 {
                    ai.cd = rng.0.range(0.6, 1.3);
                // shootP in player/health.js:87-93: beam (0xff9944, r .05, .08 s),
                // BV = 2 (car-shooting.js:1): 12 on foot, 6 in a car per hit.
                beams.0.push((
                    Vec3::new(t.translation.x, 1.3, t.translation.z),
                    Vec3::new(px, 1.1 + pt.translation.y, pz),
                    Color::srgb_u8(0xff, 0x99, 0x44),
                    0.05,
                    0.08,
                ));
                if rng.0.next() < 0.4 {
                    let d = if is_drive { 6.0 } else { 12.0 };
                    dmg.0.push((d, None));
                }
                }
            }
        }
        let (dx, dz) = (tx - nx, tz - nz);
        let dl2 = dx * dx + dz * dz;
        let mut sp = 0.0f32;
        if ai.st == 2 {
            sp = if dl2 > 1.44 { 4.5 } else { 0.0 };
        } else if ai.st == 1 {
            if seen > 0.0 || heard > 0.0 {
                if dir_p.is_nan() {
                    dir_p = dx0.atan2(dz0);
                }
                let a = wrap_a(dir_p - n.hd);
                n.hd += a.clamp(-1.6 * dt, 1.6 * dt);
            }
        } else if dl2 > 1.44 {
            sp = 2.5;
            n.hd = dx.atan2(dz);
        } else {
            n.hd = ai.bh + (tm * 0.5 + ai.id).sin() * 0.9;
        }
        if sp > 0.0 && dl2 > 1e-6 {
            let scale = sp * dt / dl2.sqrt();
            let mx = nx + dx * scale;
            let mz = nz + dz * scale;
            if !world.blocked(mx, nz) {
                t.translation.x = mx;
            }
            if !world.blocked(t.translation.x, mz) {
                t.translation.z = mz;
            }
        }
        t.rotation = Quat::from_rotation_y(n.hd);
    }

    // gAlert spread (combat/stealth.js:102-125): an alerted gangster wakes zone mates
    // within 16 m (dx² + dz² < 256). Applied continuously — same outcome, ≤1 frame lag.
    let wakers: Vec<(usize, f32, f32)> = {
        let mut out = Vec::new();
        for (t, _, gi, ai, _) in gangs.iter() {
            if ai.st == 2 && !ai.sil {
                out.push((gi.zone, t.translation.x, t.translation.z));
            }
        }
        out
    };
    if !wakers.is_empty() {
        for (t, _, gi, mut ai, _) in gangs.iter_mut() {
            if ai.st == 2 {
                continue;
            }
            for &(wz, wx, wzz) in &wakers {
                if wz != gi.zone {
                    continue;
                }
                let (dx, dz) = (t.translation.x - wx, t.translation.z - wzz);
                if dx * dx + dz * dz < 256.0 {
                    ai.st = 2;
                    ai.aw = 1.0;
                    ai.al_t = 14.0;
                    break;
                }
            }
        }
    }

    // gangNoise in combat/stealth.js:127-167.
    for &(qx, qz, r) in &noises {
        for (t, n, gi, mut ai, _) in gangs.iter_mut() {
            if n.dead > 0.0 {
                continue;
            }
            let g = &GZ[gi.zone];
            let (gdx, gdz) = (qx - g.x, qz - g.z);
            let gr = g.r + 6.0;
            if gdx * gdx + gdz * gdz > gr * gr {
                continue;
            }
            if g.quiet {
                if r < 90.0 {
                    let (dx, dz) = (t.translation.x - qx, t.translation.z - qz);
                    let d2 = dx * dx + dz * dz;
                    if d2 < 49.0 {
                        ai.st = 2;
                        ai.aw = 1.0;
                        ai.al_t = 18.0;
                    } else if r > 0.0 && d2 < r * r && ai.aw < 0.8 {
                        ai.aw = 0.8;
                    }
                }
                continue;
            }
            zones.alarm[gi.zone] = 25.0;
            if ai.st != 2 && r > 0.0 {
                let (dx, dz) = (t.translation.x - qx, t.translation.z - qz);
                if dx * dx + dz * dz < r * r {
                    ai.st = 2;
                    ai.aw = 1.0;
                    ai.al_t = 18.0;
                }
            }
        }
    }

    // gAlert spread (combat/stealth.js:102-125): an alerted gangster wakes zone mates.
}

/// gMark (stealth.js:211-231): billboard '?'/'!' above the head. Visible when
/// alerted or awareness is rising (aw > .12), hidden on dead or culled gangsters.
fn gang_marks(
    gangs: Query<(&Transform, &Walker, &GangAi, &Visibility), With<Gang>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    tex: Res<GangMarkTex>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut marks: Query<(&GangMark, &mut Transform, &mut Visibility), Without<Gang>>,
) {
    let Ok(cam) = cameras.single() else {
        return;
    };
    let cam_rot = cam.rotation();
    for (_t, n, ai, vis) in gangs.iter() {
        let Some(mark) = ai.mark else { continue };
        let Ok((mk, mut mt, mut mv)) = marks.get_mut(mark) else { continue };
        let alerted = ai.st == 2;
        let show = (alerted || ai.aw > 0.12) && n.dead <= 0.0 && *vis != Visibility::Hidden;
        *mv = if show { Visibility::Inherited } else { Visibility::Hidden };
        if !show {
            continue;
        }
        // Face the camera; the extra half turn keeps the texture unmirrored.
        mt.rotation = cam_rot * Quat::from_rotation_y(PI);
        if let Some(mut m) = materials.get_mut(&mk.mat) {
            m.base_color_texture = Some(if alerted { tex.ex.clone() } else { tex.q.clone() });
            m.base_color = Color::WHITE.with_alpha(if alerted { 1.0 } else { (ai.aw * 1.7).min(1.0) });
        }
    }
}

pub struct GangsPlugin;

impl Plugin for GangsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GangZoneState>()
            .init_resource::<ShotNoise>()
            .init_resource::<LastPlayerState>()
            .insert_resource(GangRng(Rng(0x7a11_5d3b)))
            .add_systems(Startup, spawn_gangs)
            // After gun_step so shot noise queued this frame lands in the same tick.
            .add_systems(
                Update,
                gang_step
                    .in_set(LoopSet::Simulation)
                    .after(crate::weapons::gun_step),
            )
            .add_systems(Update, gang_marks.after(gang_step));
    }
}
