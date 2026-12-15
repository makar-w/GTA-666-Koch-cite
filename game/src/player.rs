use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::core::{CameraRig, LoopSet, Npc, PlayMode, Player, Vehicle, PLAYER_START};
use crate::human;
use crate::vehicles::{Kind, car_ok, CarType};
use crate::world::WorldMap;

// Input and on-foot movement ported from js/core/input.js and
// the walk branch of the main loop in js/combat/stealth.js:453-525.

/// Keyboard movement axes (jx, jy) and a pending jump (jumpReq).
#[derive(Resource, Default, Debug)]
pub struct MoveInput {
    pub x: f32,
    pub y: f32,
    pub jump: bool,
}

/// autoRun in state.js, toggled by Shift (toggleRun in input.js).
#[derive(Resource, Default, Debug)]
pub struct AutoRun(pub bool);

/// sneak in state.js: toggle by Ctrl/C (the bK touch button in the JS UI),
/// only on foot; turning it on disables auto-run (toggleSneak, stealth.js:70-77).
#[derive(Resource, Default, Debug)]
pub struct Sneak(pub bool);

/// sneakK in stealth.js:380: sneak eased over ~1/8 s, drives the crouch pose.
#[derive(Resource, Default, Debug)]
pub struct SneakK(pub f32);

const WALK_SPEED: f32 = 4.2;
const RUN_SPEED: f32 = 8.5;
const JUMP_VELOCITY: f32 = 9.0;
const GRAVITY: f32 = 26.0;

/// wrapAngle from stealth.js:5.
fn wrap_angle(a: f32) -> f32 {
    let mut a = (a + PI) % TAU;
    if a < 0.0 {
        a += TAU;
    }
    a - PI
}

/// gnd() from terrain.js: MT stays empty because MASK has no 'g' zones,
/// so outside interiors the ground is flat.
fn ground_height(_x: f32, _z: f32) -> f32 {
    0.0
}

/// ch.visible = false and ch.rotation.y = camYaw while in first person.
fn fp_player_vis(
    fp: Res<crate::fp::FirstPerson>,
    mode: Res<PlayMode>,
    rig: Res<CameraRig>,
    players: Query<(Entity, &Children), With<Player>>,
    mut vis_q: Query<&mut Visibility>,
    mut transforms: Query<&mut Transform, With<Player>>,
) {
    let on = fp.on && *mode == PlayMode::Walk;
    for (_, children) in players.iter() {
        for c in children.iter() {
            if let Ok(mut v) = vis_q.get_mut(c) {
                *v = if on { Visibility::Hidden } else { Visibility::Inherited };
            }
        }
    }
    if on {
        if let Ok(mut t) = transforms.single_mut() {
            t.rotation = Quat::from_rotation_y(rig.yaw);
        }
    }
}

/// spK в speed-fov.js:13 — сглаженный коэффициент скорости для FOV.
#[derive(Resource, Default, Debug)]
pub struct SpdK(pub f32);

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MoveInput>()
            .init_resource::<AutoRun>()
            .init_resource::<Sneak>()
            .init_resource::<SneakK>()
            .add_systems(Startup, spawn_player)
            .add_systems(Update, read_input.in_set(LoopSet::Input))
            .add_systems(Update, sneak_step.in_set(LoopSet::Input).after(read_input))
            .add_systems(Update, walk.in_set(LoopSet::Movement))
            .add_systems(Update, human::animate_hero.in_set(LoopSet::Movement).after(walk))
            .init_resource::<SpdK>()
            .add_systems(Update, camera_follow.in_set(LoopSet::Camera))
            .add_systems(Update, fp_player_vis.in_set(LoopSet::Camera));
    }
}

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // PR = mkHero(0) in stealth.js:41.
    let root = commands
        .spawn((
            Player::default(),
            Transform::from_translation(PLAYER_START),
            Visibility::default(),
        ))
        .id();
    human::spawn_hero(&mut commands, &mut meshes, &mut materials, root);
}

fn axis(keys: &ButtonInput<KeyCode>, pos: [KeyCode; 2], neg: [KeyCode; 2]) -> f32 {
    let p = if keys.any_pressed(pos) { 1.0 } else { 0.0 };
    let n = if keys.any_pressed(neg) { 1.0 } else { 0.0 };
    p - n
}

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<PlayMode>,
    cur: Res<crate::vehicles::CurrentCar>,
    helis: Query<&crate::vehicles::Heli>,
    mut input: ResMut<MoveInput>,
    mut auto_run: ResMut<AutoRun>,
    mut sneak: ResMut<Sneak>,
    mut toasts: ResMut<crate::hud::ToastQueue>,
) {
    input.x = axis(&keys, [KeyCode::KeyD, KeyCode::ArrowRight], [KeyCode::KeyA, KeyCode::ArrowLeft]);
    input.y = axis(&keys, [KeyCode::KeyW, KeyCode::ArrowUp], [KeyCode::KeyS, KeyCode::ArrowDown]);
    if keys.just_pressed(KeyCode::Space) {
        input.jump = true;
    }
    // toggleRun in input.js:117-123: no auto-run toggling while flying a heli.
    let heli_flying = *mode == PlayMode::Drive
        && cur.0
            .map(|e| helis.get(e).map(|h| h.y > 2.4).unwrap_or(false))
            .unwrap_or(false);
    if keys.any_just_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) && !heli_flying {
        auto_run.0 = !auto_run.0;
        if auto_run.0 {
            sneak.0 = false; // input.js:120: auto-run cancels sneaking.
        }
    }
    // toggleSneak in stealth.js:70-77: on foot only, cancels auto-run.
    if keys.any_just_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::KeyC]) {
        if *mode == PlayMode::Walk {
            sneak.0 = !sneak.0;
            if sneak.0 {
                auto_run.0 = false;
            }
            toasts.0.push(if sneak.0 {
                "Крадёшься: медленно, но тихо".into()
            } else {
                "Обычный шаг".into()
            });
        } else {
            toasts.0.push("Красться можно только пешком".into());
        }
    }
}

/// The gunStep wrapper in stealth.js:379-381: sneak resets outside walk mode
/// and sneakK eases toward the toggle for the crouch pose.
fn sneak_step(time: Res<Time>, mode: Res<PlayMode>, mut sneak: ResMut<Sneak>, mut k: ResMut<SneakK>) {
    if *mode != PlayMode::Walk {
        sneak.0 = false;
    }
    let target = if sneak.0 { 1.0 } else { 0.0 };
    k.0 += (target - k.0) * (time.delta_secs() * 8.0).min(1.0);
}

fn walk(
    time: Res<Time>,
    mode: Res<PlayMode>,
    auto_run: Res<AutoRun>,
    sneak: Res<Sneak>,
    world: Res<WorldMap>,
    mut input: ResMut<MoveInput>,
    mut rig: ResMut<CameraRig>,
    mut cam_dist: ResMut<crate::vehicles::CameraDist>,
    mut players: Query<(&mut Transform, &mut Player)>,
    cars: Query<(&Transform, &Vehicle, &CarType), Without<Player>>,
    npcs: Query<(&Transform, &Visibility), (With<Npc>, Without<Player>, Without<Vehicle>)>,
) {
    if *mode != PlayMode::Walk {
        return;
    }
    cam_dist.0 = 7.0; // dist = 7 on foot (stealth.js:662)
    let Ok((mut t, mut player)) = players.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    let (jx, jy) = (input.x.clamp(-1.0, 1.0), input.y.clamp(-1.0, 1.0));

    let fx0 = rig.yaw.sin();
    let fz0 = rig.yaw.cos();
    let mut mx = fx0 * jy - fz0 * jx;
    let mut mz = fz0 * jy + fx0 * jx;
    let m2 = mx * mx + mz * mz;
    if m2 > 0.0025 {
        let m = m2.sqrt();
        let mag = m.min(1.0);
        mx /= m;
        mz /= m;
        // stealth.js:466: sneak speed 1.9 overrides auto-run (toggleSneak clears it).
        let spd = (if sneak.0 { 1.9 } else if auto_run.0 { RUN_SPEED } else { WALK_SPEED }) * mag;
        // hit + cOK + lamp part of blockW, stealth.js:505-506.
        // NPC part of blockW: stealth.js:494-502. TODO: swimming speed in water, dead NPCs.
        let bodies: Vec<(f32, f32, f32, f32, f32)> = cars
            .iter()
            .map(|(ct, v, ty)| (ct.translation.x, ct.translation.z, v.heading, ty.w, ty.l))
            .collect();
        let npc_pos: Vec<(f32, f32)> = npcs
            .iter()
            .filter(|(_, vis)| **vis != Visibility::Hidden)
            .map(|(nt, _)| (nt.translation.x, nt.translation.z))
            .collect();
        // Block a step that moves closer to an NPC within 0.7 m (d2 < .49).
        let npc_blocks = |x: f32, z: f32, ox: f32, oz: f32| {
            npc_pos.iter().any(|&(nx, nz)| {
                let (dx, dz) = (x - nx, z - nz);
                let d2 = dx * dx + dz * dz;
                if d2 < 0.49 {
                    let (ex, ez) = (ox - nx, oz - nz);
                    d2 < ex * ex + ez * ez
                } else {
                    false
                }
            })
        };
        let py = t.translation.y;
        let (px, pz) = (t.translation.x, t.translation.z);
        let nx = px + mx * spd * dt;
        let nz = pz + mz * spd * dt;
        if !world.hit(nx, pz, 0.5)
            && car_ok(&bodies, py, px, pz, nx, pz)
            && !world.lamp_blocks(nx, pz, px, pz)
            && !npc_blocks(nx, pz, px, pz)
        {
            t.translation.x = nx;
        }
        let px2 = t.translation.x;
        if !world.hit(px2, nz, 0.5)
            && car_ok(&bodies, py, px2, pz, px2, nz)
            && !world.lamp_blocks(px2, nz, px2, pz)
            && !npc_blocks(px2, nz, px2, pz)
        {
            t.translation.z = nz;
        }

        let (cur, _, _) = t.rotation.to_euler(EulerRot::YXZ);
        let d = wrap_angle(mx.atan2(mz) - cur);
        let new_yaw = cur + d * (dt * 12.0).min(1.0);
        t.rotation = Quat::from_rotation_y(new_yaw);

        if jy > -0.3 {
            let dc = wrap_angle(new_yaw - rig.yaw);
            rig.yaw += dc * (dt * 2.2 * mag).min(1.0);
        }
    }

    let gy = ground_height(t.translation.x, t.translation.z);
    if input.jump && t.translation.y <= gy + 0.01 {
        player.vy = JUMP_VELOCITY;
    }
    input.jump = false;
    player.vy -= GRAVITY * dt;
    t.translation.y += player.vy * dt;
    if t.translation.y <= gy {
        t.translation.y = gy;
        player.vy = 0.0;
    }
}

fn camera_follow(
    time: Res<Time>,
    rig: Res<CameraRig>,
    mode: Res<PlayMode>,
    cam_dist: Res<crate::vehicles::CameraDist>,
    fp: Res<crate::fp::FirstPerson>,
    world: Res<WorldMap>,
    cur: Res<crate::vehicles::CurrentCar>,
    cars: Query<(&CarType, &Vehicle), Without<Player>>,
    mut spk: ResMut<SpdK>,
    players: Query<&Transform, With<Player>>,
    mut cameras: Query<(&mut Transform, &mut Projection), (With<Camera3d>, Without<Player>)>,
) {
    let Ok(p) = players.single() else {
        return;
    };
    let Ok((mut cam, mut proj)) = cameras.single_mut() else {
        return;
    };
    let Projection::Perspective(persp) = proj.as_mut() else {
        return;
    };
    let (tx, tz) = (p.translation.x, p.translation.z);

    // speedFx в speed-fov.js:15-28: spK тянется к |v|/45 в машине (не вертолёт).
    let dr = *mode == PlayMode::Drive
        && cur.0
            .and_then(|e| cars.get(e).ok())
            .is_some_and(|(ty, _)| !matches!(ty.kind, Kind::Heli));
    let t = if dr {
        cur.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |(_, v)| (v.v.abs() / 45.0).min(1.0))
    } else {
        0.0
    };
    if spk.0 >= 0.002 || t > 0.0 {
        spk.0 += (t - spk.0) * (time.delta_secs() * 3.0).min(1.0);
        if spk.0 < 0.002 {
            spk.0 = 0.0;
        }
    }

    // fpStep camera part (first-person.js:446-462): eye at 1.62 m, swim -0.7,
    // look direction (yaw, fpP). The sneak crouch and head bob are not ported yet.
    if fp.on && *mode == PlayMode::Walk {
        // newFov = aspect > 1.3 ? 68 : 76.
        persp.fov = if persp.aspect_ratio > 1.3 {
            68f32.to_radians()
        } else {
            76f32.to_radians()
        };
        let swim = world.water(tx, tz);
        let eye = Vec3::new(tx, p.translation.y.max(0.0) + if swim { -0.7 } else { 0.0 } + 1.62, tz);
        let cp = fp.pitch.cos();
        let target = eye + Vec3::new(rig.yaw.sin() * cp, fp.pitch.sin(), rig.yaw.cos() * cp);
        cam.translation = eye;
        cam.look_at(target, Vec3::Y);
        return;
    }
    // Third-person FOV 62 (main.rs setup) + speed-fov.js:26: base + spK^2 * 16.
    let base = if persp.aspect_ratio > 1.3 { 54.0 } else { 62.0 };
    persp.fov = (base + spk.0 * spk.0 * 16.0).to_radians();
    let dist = cam_dist.0.max(0.1);
    // P.y * PYK(): 1 while flying a heli, .6 otherwise (islands.js:3).
    let focus = if *mode == PlayMode::Walk { p.translation.y * 0.6 } else { 0.0 };
    let cp2 = rig.pitch.cos();
    let lk = (-rig.pitch).max(0.0);
    // TODO: camShake rnd terms from stealth.js:664-669.
    cam.translation = Vec3::new(
        tx - rig.yaw.sin() * cp2 * dist,
        (rig.pitch.sin() * dist + 1.6 + focus).max(0.45),
        tz - rig.yaw.cos() * cp2 * dist,
    );
    cam.look_at(Vec3::new(tx, 1.5 + focus + lk * dist * 1.4, tz), Vec3::Y);
}
