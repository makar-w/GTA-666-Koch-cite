use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::core::{CameraRig, Cash, LoopSet, Npc, PlayMode, Player, Vehicle};
use crate::gangs::{Gang, GangAi, ShotNoise};
use crate::npc::{hurt, Walker};
use crate::vehicles::{kill_driver, CarType, CurrentCar, Driver, Kind, MyCar, Traffic};
use crate::world::WorldMap;

// Weapons ported from js/weapons/weapons.js (WP, selW, gunStep), meleeHit from
// js/combat/stealth.js:171 (plain hurt for non-gang NPCs) and rayCars from js/combat/car-shooting.js:3-73.
// TODO: shop prices and buying, ammo (sound-ammo.js), first-person fire, auto-aim (aimTgt),
// beams/sparks/muzzle flash, sounds, rocket flight, carShot damage and wreck, gang noise.

pub struct Weapon {
    pub name: &'static str,
    pub cd: f32,
    pub r: f32,
    pub d: f32,
    pub melee: bool,
    pub pel: u32,
    pub sp: f32,
    pub aoe: f32,
    pub sk: f32,
}

const fn wp(name: &'static str, cd: f32, r: f32, d: f32, melee: bool, pel: u32, sp: f32, aoe: f32, sk: f32) -> Weapon {
    Weapon { name, cd, r, d, melee, pel, sp, aoe, sk }
}

/// WP in weapons.js:2-113.
pub const WP: [Weapon; 9] = [
    wp("Кулак", 0.45, 2.4, 1.5, true, 1, 0.0, 0.0, 0.0),
    wp("Бита", 0.6, 3.2, 3.0, true, 1, 0.0, 0.0, 0.0),
    wp("Пистолет", 0.35, 55.0, 1.5, false, 1, 0.0, 0.0, 0.05),
    wp("Револьвер", 0.7, 60.0, 3.0, false, 1, 0.0, 0.0, 0.15),
    wp("Помповый дробовик", 0.9, 25.0, 1.1, false, 6, 0.18, 0.0, 0.25),
    wp("Автомат", 0.09, 55.0, 0.8, false, 1, 0.0, 0.0, 0.04),
    wp("Винтовка", 0.2, 90.0, 1.6, false, 1, 0.0, 0.0, 0.08),
    wp("Снайперка", 1.1, 140.0, 6.0, false, 1, 0.0, 0.0, 0.3),
    wp("РПГ-7", 1.6, 80.0, 5.0, false, 1, 0.0, 7.0, 0.3),
];

/// Ammo spec from SPEC in sound-ammo.js:258-265: magazine, starting reserve, max reserve,
/// shell-by-shell loading (class 'pump') and reload time T.
#[derive(Clone, Copy)]
pub struct AmmoSpec {
    pub mag: u32,
    pub res0: u32,
    pub cap: u32,
    pub shell: bool,
    pub t: f32,
}

const fn am(mag: u32, res0: u32, cap: u32, shell: bool, t: f32) -> Option<AmmoSpec> {
    Some(AmmoSpec { mag, res0, cap, shell, t })
}

/// Per WP index; melee weapons have no ammo.
pub const AMMO: [Option<AmmoSpec>; 9] = [
    None,
    None,
    am(12, 48, 240, false, 1.5),
    am(6, 24, 120, false, 2.4),
    am(6, 24, 96, true, 0.55),
    am(30, 90, 360, false, 2.2),
    am(20, 60, 240, false, 2.2),
    am(5, 15, 60, false, 2.6),
    am(1, 3, 12, false, 3.0),
];

/// RL in sound-ammo.js.
struct Reload {
    i: usize,
    need: u32,
    t: f32,
    total: f32,
    loaded: u32,
    shell: bool,
}

/// startReload in sound-ammo.js:407-456 (no sounds or messages yet).
fn start_reload(a: &mut Arsenal) -> bool {
    if a.reload.is_some() {
        return false;
    }
    let i = a.wi;
    let Some(s) = AMMO[i] else {
        return false;
    };
    let (mag, res) = (a.mag[i], a.res[i]);
    if mag >= s.mag || res == 0 {
        return false;
    }
    let need = (s.mag - mag).min(res);
    let total = if s.shell { need as f32 * s.t + if mag == 0 { 0.55 } else { 0.2 } } else { s.t };
    a.reload = Some(Reload { i, need, t: 0.0, total, loaded: 0, shell: s.shell });
    true
}

/// tickAmmo in sound-ammo.js:457-499.
fn tick_ammo(a: &mut Arsenal, dt: f32, walk: bool) {
    if a.dry_t > 0.0 {
        a.dry_t -= dt;
    }
    if a.auto_t > 0.0 {
        a.auto_t -= dt;
        if a.auto_t <= 0.0 && a.reload.is_none() && walk && AMMO[a.wi].is_some() {
            let i = a.wi;
            if a.mag[i] == 0 && !start_reload(a) && a.res[i] == 0 {
                info!("🔋 Патроны кончились");
            }
        }
    }
    let Some(mut r) = a.reload.take() else {
        return;
    };
    // cancelReload: left walk mode or switched weapon.
    if !walk || a.wi != r.i {
        return;
    }
    r.t += dt;
    let i = r.i;
    if r.shell {
        let per = AMMO[i].map(|s| s.t).unwrap_or(0.5);
        while r.loaded < r.need && r.t >= 0.25 + r.loaded as f32 * per {
            a.mag[i] += 1;
            a.res[i] -= 1;
            r.loaded += 1;
        }
    }
    if r.t >= r.total {
        if !r.shell {
            a.mag[i] += r.need;
            a.res[i] -= r.need;
        }
    } else {
        a.reload = Some(r);
    }
}

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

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

/// wi, owned and cdT in weapons.js. Start: fist, bat and pistol owned, pistol selected (selW(2)).
#[derive(Resource)]
pub struct Arsenal {
    pub wi: usize,
    pub owned: [bool; 9],
    pub cd_t: f32,
    /// AMM in sound-ammo.js: rounds in the magazine and in reserve per weapon.
    pub mag: [u32; 9],
    pub res: [u32; 9],
    /// DUAL in weapons.js: the weapon was bought twice (set by the gun shop).
    pub dual: [bool; 9],
    reload: Option<Reload>,
    auto_t: f32,
    dry_t: f32,
    dry_msg: bool,
    rng: Rng,
}

impl Default for Arsenal {
    fn default() -> Self {
        let mut mag = [0u32; 9];
        let mut res = [0u32; 9];
        for (i, s) in AMMO.iter().enumerate() {
            if let Some(s) = s {
                mag[i] = s.mag;
                res[i] = s.res0;
            }
        }
        Self {
            wi: 2,
            owned: [true, true, true, false, false, false, false, false, false],
            cd_t: 0.0,
            mag,
            res,
            dual: [false; 9],
            reload: None,
            auto_t: 0.0,
            dry_t: 0.0,
            dry_msg: false,
            rng: Rng(0x3c6e_f372),
        }
    }
}

/// Car list used by gun_step and car_shot.
pub type CarsQ<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Transform,
        &'static Vehicle,
        &'static CarType,
        Option<&'static mut Traffic>,
        Option<&'static Driver>,
        &'static mut CarHp,
    ),
    (Without<Player>, Without<Npc>),
>;

/// Car health from car-shooting.js: c.ch (body, start 100) and c.dhp (driver, start 3),
/// plus c.pn (panicked traffic) and c.wrk (wrecked).
#[derive(Component, Default, Debug)]
pub struct CarHp {
    pub ch: Option<f32>,
    pub dhp: Option<f32>,
    pub pn: bool,
    pub wrk: bool,
}

/// WRK entry in car-shooting.js: a wreck smokes for 16 s (sparks are a visual TODO).
#[derive(Component, Debug)]
pub struct Wreck {
    pub t: f32,
    pub e: f32,
}

/// Snapshot of one car for rayCars.
struct CarBody {
    e: Entity,
    x: f32,
    z: f32,
    h: f32,
    w: f32,
    l: f32,
    /// Roof height H: 1.8 for bikes, .35 + h + cab[1] + .1 otherwise.
    top: f32,
    bike: bool,
    /// Helis, boats and the car being driven are not hit.
    skip: bool,
    /// The player's own car takes no damage.
    my: bool,
}

/// canDual in dual-wield.js: two copies of the same pistol/revolver can be wielded.
/// Узи and Mac-10 come from the gun shop (not in WP yet).
pub fn can_dual(i: usize) -> bool {
    i == 2 || i == 3
}

/// aimTgt in auto-aim.js: the best living NPC by d * (1 + da * 2) inside the cone,
/// with a building line-of-sight check every 1.5 m.
fn aim_tgt(
    world: &WorldMap,
    npcs: &Query<(Entity, &Transform, &Walker), (With<Npc>, Without<Player>)>,
    px: f32,
    pz: f32,
    fa: f32,
    max_a: f32,
    range: f32,
) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    let mut bs = 1e9f32;
    for (_, t, n) in npcs.iter() {
        if n.dead > 0.0 {
            continue;
        }
        let (dx, dz) = (t.translation.x - px, t.translation.z - pz);
        let d = dx.hypot(dz);
        if d > range || d < 0.4 {
            continue;
        }
        let da = (dx.atan2(dz) - fa).sin().atan2((dx.atan2(dz) - fa).cos()).abs();
        if da > max_a {
            continue;
        }
        let mut ok = true;
        let mut tt = 1.5;
        while tt < d - 1.0 {
            if world.blocked(px + dx * tt / d, pz + dz * tt / d) {
                ok = false;
                break;
            }
            tt += 1.5;
        }
        if !ok {
            continue;
        }
        let sc = d * (1.0 + da * 2.0);
        if sc < bs {
            bs = sc;
            best = Some((t.translation.x, t.translation.z));
        }
    }
    best
}

pub struct WeaponsPlugin;

impl Plugin for WeaponsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Arsenal>()
            .add_systems(Update, select_weapon.in_set(LoopSet::Input))
            .add_systems(Update, auto_aim.in_set(LoopSet::Simulation).before(gun_step))
            .add_systems(Update, gun_step.in_set(LoopSet::Simulation))
            .add_systems(Update, wreck_step.in_set(LoopSet::Simulation).after(gun_step));
    }
}

/// Digit1..Digit9 call selW(d - 49) in input.js.
fn select_weapon(keys: Res<ButtonInput<KeyCode>>, mut arsenal: ResMut<Arsenal>) {
    for (i, k) in DIGITS.iter().enumerate() {
        if keys.just_pressed(*k) {
            if arsenal.owned[i] {
                arsenal.wi = i;
                info!("{}", WP[i].name);
            } else {
                info!("🔒 {} — купи в оружейном магазине", WP[i].name);
            }
        }
    }
}

/// One slab of the ray/box test in rayCars.
fn slab(p: f32, d: f32, h: f32, t0: &mut f32, t1: &mut f32) -> bool {
    if d.abs() < 1e-8 {
        p >= -h && p <= h
    } else {
        let u = (-h - p) / d;
        let v = (h - p) / d;
        *t0 = t0.max(u.min(v));
        *t1 = t1.min(u.max(v));
        *t0 <= *t1
    }
}

/// rayCars in car-shooting.js:3-73: full 3D slab test; returns (t, car, y).
fn ray_cars_full(bodies: &[CarBody], ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32, range: f32, tmax: f32) -> Option<(f32, Entity, f32)> {
    let mut bt = tmax;
    let mut bc: Option<Entity> = None;
    let mut by = 0.0f32;
    let max_d2 = (range + 8.0) * (range + 8.0);
    for b in bodies {
        if b.skip {
            continue;
        }
        let (rx, rz) = (ox - b.x, oz - b.z);
        if rx * rx + rz * rz > max_d2 {
            continue;
        }
        let hgt = if b.bike { 1.8 } else { b.top };
        let (mut t0, mut t1) = (0.0f32, bt);
        if dy.abs() < 1e-8 {
            if !(oy >= 0.0 && oy <= hgt) {
                continue;
            }
        } else {
            let u = (0.0 - oy) / dy;
            let v = (hgt - oy) / dy;
            let (mn, mx) = (u.min(v), u.max(v));
            if mn > t0 {
                t0 = mn;
            }
            if mx < t1 {
                t1 = mx;
            }
            if t0 > t1 {
                continue;
            }
        }
        let (s, k) = b.h.sin_cos();
        let a = rx * s + rz * k;
        let bb = rx * k - rz * s;
        let da = dx * s + dz * k;
        let db = dx * k - dz * s;
        if !slab(a, da, b.l * 0.5, &mut t0, &mut t1) || !slab(bb, db, b.w * 0.5, &mut t0, &mut t1) {
            continue;
        }
        if t0 > 0.05 && t0 < bt {
            bt = t0;
            bc = Some(b.e);
            by = oy + dy * t0;
        }
    }
    bc.map(|e| (bt, e, by))
}

/// carShot in car-shooting.js:118-148: damage a car, its driver or panic the traffic AI.
#[allow(clippy::too_many_arguments)]
fn car_shot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    elapsed: f32,
    hit: Entity,
    d: f32,
    y: f32,
    cash: &mut Cash,
    cars: &mut CarsQ,
) {
    let Ok((_, ct, cv, ty, traf, drv, mut hp)) = cars.get_mut(hit) else {
        return;
    };
    let zone = matches!(ty.kind, Kind::Bike(_)) || y > 0.35 + ty.h - 0.12;
    hp.ch = Some(hp.ch.unwrap_or(100.0) - d * if zone { 0.8 } else { 3.5 });
    let dd = traf.as_ref().map_or(false, |t| t.dd);
    let alive_driver = matches!(drv, Some(Driver(Some(_))));
    if alive_driver && !dd {
        if zone {
            hp.dhp = Some(hp.dhp.unwrap_or(3.0) - d);
            if hp.dhp.unwrap_or(0.0) <= 0.0 {
                if let Some(Driver(Some(de))) = drv {
                    kill_driver(commands, meshes, materials, elapsed, ct.translation.x, ct.translation.z, cv.heading, *de, cash);
                }
            }
        } else if let Some(mut tr) = traf {
            if !hp.pn {
                hp.pn = true;
                tr.base *= 1.5;
            }
        }
    }
    if hp.ch.unwrap_or(100.0) <= 0.0 && !hp.wrk {
        hp.wrk = true;
        if alive_driver && !dd {
            if let Some(Driver(Some(de))) = drv {
                kill_driver(commands, meshes, materials, elapsed, ct.translation.x, ct.translation.z, cv.heading, *de, cash);
            }
        }
        commands.entity(hit).insert(Wreck { t: 16.0, e: 0.0 });
    }
}

/// Auto-aim from the gunStep wrapper in auto-aim.js (third-person branch): while
/// firing on foot with a non-melee weapon, the character turns toward the best
/// aimTgt target (k = dt * 12, cone 1.6 rad). JS gates by (ads || aimT > 0);
/// the Rust port has no ADS input yet, so it aims while F is held.
fn auto_aim(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<PlayMode>,
    world: Res<WorldMap>,
    arsenal: Res<Arsenal>,
    mut players: Query<&mut Transform, (With<Player>, Without<Npc>, Without<Vehicle>)>,
    npcs: Query<(Entity, &Transform, &Walker), (With<Npc>, Without<Player>)>,
) {
    if *mode != PlayMode::Walk || !keys.pressed(KeyCode::KeyF) {
        return;
    }
    let w = &WP[arsenal.wi];
    if w.melee {
        return;
    }
    let Ok(mut pt) = players.single_mut() else {
        return;
    };
    let (fa, _, _) = pt.rotation.to_euler(EulerRot::YXZ);
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let Some((tx, tz)) = aim_tgt(&world, &npcs, px, pz, fa, 1.6, w.r) else {
        return;
    };
    let ang = (tx - px).atan2(tz - pz);
    let d = (ang - fa + PI).rem_euclid(TAU) - PI;
    pt.rotation = Quat::from_rotation_y(fa + d * (time.delta_secs() * 12.0).min(1.0));
}

/// Firing part of gunStep in weapons.js:365-487 (third person, on foot), with
/// carShot damage and boom wrecking cars (car-shooting.js).
/// TODO: first-person fire, rocket flight, beams/muzzle flash, sounds, dual-wield visuals.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gun_step(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<PlayMode>,
    world: Res<WorldMap>,
    cur: Res<CurrentCar>,
    my: Res<MyCar>,
    mut arsenal: ResMut<Arsenal>,
    mut rig: ResMut<CameraRig>,
    mut cash: ResMut<Cash>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shot_noise: ResMut<ShotNoise>,
    players: Query<&Transform, (With<Player>, Without<Npc>, Without<Vehicle>)>,
    mut npcs: Query<(Entity, &Transform, &mut Walker, Option<&Gang>, Option<&mut GangAi>), (With<Npc>, Without<Player>)>,
    mut cars: CarsQ,
) {
    let dt = time.delta_secs();
    let walk = *mode == PlayMode::Walk;
    tick_ammo(&mut arsenal, dt, walk);
    arsenal.cd_t -= dt;
    rig.shake *= 0.02f32.powf(dt);
    let firing = keys.pressed(KeyCode::KeyF);
    if !firing {
        arsenal.dry_msg = false;
    }
    // Ammo gate from the gunStep wrapper in sound-ammo.js:2161-2188.
    if firing && walk && AMMO[arsenal.wi].is_some() {
        let wi = arsenal.wi;
        if arsenal.reload.as_ref().map_or(false, |r| r.shell) && arsenal.mag[wi] > 0 {
            arsenal.reload = None;
        }
        if arsenal.reload.is_some() || arsenal.mag[wi] == 0 {
            if arsenal.reload.is_none() {
                if arsenal.res[wi] > 0 {
                    start_reload(&mut arsenal);
                } else if arsenal.dry_t <= 0.0 {
                    arsenal.dry_t = 0.45;
                    if !arsenal.dry_msg {
                        arsenal.dry_msg = true;
                        info!("🔋 Патроны кончились");
                    }
                }
            }
            return;
        }
    }
    if !firing || !walk || arsenal.cd_t > 0.0 {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let w = &WP[arsenal.wi];
    arsenal.cd_t = w.cd;
    // One round per shot; schedule the auto reload when the magazine empties (sound-ammo.js:2220-2228).
    let shot_wi = arsenal.wi;
    if AMMO[shot_wi].is_some() {
        arsenal.mag[shot_wi] = arsenal.mag[shot_wi].saturating_sub(1);
        if arsenal.mag[shot_wi] == 0 {
            arsenal.auto_t = 0.4;
        }
    }
    let (px, pz) = (pt.translation.x, pt.translation.z);
    // The shot goes along the facing (auto_aim has already turned the character).
    let (fa, _, _) = pt.rotation.to_euler(EulerRot::YXZ);

    let targets: Vec<(Entity, f32, f32)> = npcs
        .iter()
        .filter(|(_, _, n, _, _)| n.dead <= 0.0)
        .map(|(e, t, _, _, _)| (e, t.translation.x, t.translation.z))
        .collect();

    let bodies: Vec<CarBody> = cars
        .iter()
        .map(|(e, t, v, ty, _, _, _)| CarBody {
            e,
            x: t.translation.x,
            z: t.translation.z,
            h: v.heading,
            w: ty.w,
            l: ty.l,
            top: 0.35 + ty.h + ty.cab.map_or(0.0, |c| c[1]) + 0.1,
            bike: matches!(ty.kind, Kind::Bike(_)),
            // heli/boat and the driven car are not hit (car-shooting.js:14-17).
            skip: Some(e) == cur.0 || matches!(ty.kind, Kind::Heli | Kind::Boat),
            // Shots at the player's own car do no damage (c === MY).
            my: Some(e) == my.entity,
        })
        .collect();

    for _ in 0..w.pel.max(1) {
        let ang = fa + if w.pel > 1 { arsenal.rng.range(-w.sp, w.sp) } else { 0.0 };
        let (sx, sz) = (ang.sin(), ang.cos());
        // Stop the shot at the first building cell, checked every 1.5 m.
        let mut rng_len = w.r;
        let mut d = 1.0;
        while d < w.r {
            if world.blocked(px + sx * d, pz + sz * d) {
                rng_len = d;
                break;
            }
            d += 1.5;
        }
        let mut hb: Option<Entity> = None;
        let mut ht = rng_len;
        for &(e, x, z) in &targets {
            let (dx, dz) = (x - px, z - pz);
            let t = dx * sx + dz * sz;
            if t < 0.0 || t > ht {
                continue;
            }
            if (dx * sz - dz * sx).abs() < 0.9 {
                ht = t;
                hb = Some(e);
            }
        }
        if !w.melee {
            // oy 1.5: eye/muzzle height; horizontal ray (dy = 0).
            if let Some((t, ce, cy)) = ray_cars_full(&bodies, px, 1.5, pz, sx, 0.0, sz, w.r, ht) {
                ht = t;
                let hit_my = bodies.iter().find(|b| b.e == ce).map_or(false, |b| b.my);
                if !hit_my {
                    car_shot(&mut commands, &mut meshes, &mut materials, time.elapsed_secs(), ce, w.d, cy, &mut cash, &mut cars);
                }
                hb = None;
            }
        }
        if w.aoe > 0.0 {
            // boom(): instant here, the rocket flight is not ported yet.
            let (ex, ez) = (px + sx * ht, pz + sz * ht);
            for &(e, x, z) in &targets {
                if (x - ex).hypot(z - ez) < w.aoe {
                    if let Ok((_, _, mut n, _, _)) = npcs.get_mut(e) {
                        hurt(&mut n, w.d);
                    }
                    // hurt wrapper in combat/stealth.js:188-192 (alerting is handled
                    // by the spread pass in gang_step).
                    if let Ok((_, _, _, _, Some(mut ai))) = npcs.get_mut(e) {
                        if !ai.sil && ai.st < 2 {
                            ai.st = 2;
                            ai.aw = 1.0;
                            ai.al_t = 18.0;
                        }
                    }
                }
            }
            // boom wrapper in car-shooting.js:193-214: cars within 6.5 m are wrecked.
            let hit_cars: Vec<Entity> = cars
                .iter()
                .filter(|(e, t, _, ty, _, _, _)| {
                    !matches!(ty.kind, Kind::Heli | Kind::Boat)
                        && Some(*e) != my.entity
                        && {
                            let (dx, dz) = (t.translation.x - ex, t.translation.z - ez);
                            dx * dx + dz * dz < 42.25
                        }
                })
                .map(|(e, _, _, _, _, _, _)| e)
                .collect();
            for ce in hit_cars {
                car_shot(&mut commands, &mut meshes, &mut materials, time.elapsed_secs(), ce, 100.0, 0.0, &mut cash, &mut cars);
            }
            rig.shake += 0.9;
            // TODO: gangNoise(90) — gangs.js is not ported yet.
        } else if let Some(e) = hb {
            if w.melee {
                // meleeHit in combat/stealth.js:170-185: a backstab takes a gang
                // member down silently, otherwise the whole zone is alerted.
                let gang_st = npcs.get(e).ok().and_then(|(_, _, _, _, ai)| ai.as_ref().map(|a| (a.st, a.sil)));
                let mut silent = false;
                if let Some((st, sil)) = gang_st {
                    if st != 2 && !sil {
                        let (nx2, nz2) = {
                            let (_, t, _, _, _) = npcs.get(e).unwrap();
                            (t.translation.x, t.translation.z)
                        };
                        let a = ((px - nx2).atan2(pz - nz2) - fa + PI).rem_euclid(TAU) - PI;
                        if a.abs() > 1.9 {
                            silent = true;
                        } else if let Ok((_, _, _, _, Some(mut ai))) = npcs.get_mut(e) {
                            ai.st = 2;
                            ai.aw = 1.0;
                            ai.al_t = 18.0;
                            ai.sil = false;
                        }
                    }
                }
                if let Ok((_, _, mut n, _, _)) = npcs.get_mut(e) {
                    hurt(&mut n, if silent { 99.0 } else { w.d });
                }
                if silent {
                    if let Ok((_, _, _, _, Some(mut ai))) = npcs.get_mut(e) {
                        ai.sil = true;
                    }
                    info!("🤫 Тихое устранение");
                }
            } else {
                if let Ok((_, _, mut n, _, _)) = npcs.get_mut(e) {
                    hurt(&mut n, w.d);
                }
                // hurt wrapper in combat/stealth.js:188-192.
                if let Ok((_, _, _, _, Some(mut ai))) = npcs.get_mut(e) {
                    if !ai.sil && ai.st < 2 {
                        ai.st = 2;
                        ai.aw = 1.0;
                        ai.al_t = 18.0;
                    }
                }
            }
        }
    }
    if !w.melee {
        rig.shake += w.sk;
        // gangNoise((GC[wi].su) ? 10 : 60) in weapons.js:386 (no suppressors yet).
        shot_noise.0.push((px, pz, 60.0));
    }
}

/// WRK tick in the car-shooting.js gunStep wrapper: the wreck smokes for 16 s
/// (smoke sparks are a visual TODO).
fn wreck_step(mut commands: Commands, time: Res<Time>, mut wrecks: Query<(Entity, &mut Wreck)>) {
    let dt = time.delta_secs();
    for (e, mut w) in wrecks.iter_mut() {
        w.t -= dt;
        w.e -= dt;
        if w.t <= 0.0 {
            commands.entity(e).remove::<Wreck>();
        }
    }
}
