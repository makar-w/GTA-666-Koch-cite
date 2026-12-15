use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::core::{CameraRig, Cash, GameTime, LoopSet, PlayMode, Player, Vehicle, PLAYER_START};
use crate::health::DamageQueue;
use crate::player::MoveInput;
use crate::world::{WorldMap, CELL, N, WS};

// Cars ported from js/vehicles/cars.js (CT, spawnCar), js/core/input.js (toggle),
// the drive branch of js/combat/stealth.js:586-634 and js/vehicles/collisions.js
// (hitCar, crashChk, carContact, knockCar, knockStep).
// TODO: traffic AI, nitro, carHurt damage, hitting NPCs, helicopters and boats.

/// Entry of CT in cars.js / vehicles-extra.js / islands.js:
/// key, name, first colour, maxV, acc, w, l, h, cab, kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Car,
    /// Bike with wheel radius T.r (vehicles-extra.js).
    Bike(f32),
    /// Boat (islands.js): may only be on water (bOK), bobs in syncVehicle.
    Boat,
    /// Helicopter (islands.js): heliStep flight model.
    Heli,
}

pub const CAR_TYPES: [(&str, &str, u32, f32, f32, f32, f32, f32, Option<[f32; 4]>, Kind); 33] = [
    ("beater", "Развалюха", 0x8a7a5a, 17.0, 11.0, 1.8, 3.7, 0.7, Some([1.55, 0.6, 1.8, -0.2]), Kind::Car),
    ("van", "Фургон", 0xdddddd, 16.0, 10.0, 2.0, 4.6, 1.5, None, Kind::Car),
    ("sedan", "Седан", 0x2e4a7a, 23.0, 16.0, 1.9, 4.2, 0.65, Some([1.65, 0.62, 2.1, -0.2]), Kind::Car),
    ("pickup", "Пикап", 0x7a5a2a, 20.0, 14.0, 2.0, 4.8, 0.8, Some([1.7, 0.7, 1.5, 0.9]), Kind::Car),
    ("sport", "Спорткар", 0xff2a2a, 32.0, 26.0, 2.0, 4.4, 0.5, Some([1.5, 0.45, 1.6, -0.15]), Kind::Car),
    ("super", "Суперкар", 0x111111, 38.0, 32.0, 2.1, 4.6, 0.42, Some([1.55, 0.4, 1.5, -0.2]), Kind::Car),
    ("wreck", "Ржавая колымага", 0x6a4a2a, 10.0, 6.0, 1.75, 3.7, 0.72, Some([1.45, 0.62, 1.7, -0.1]), Kind::Car),
    ("junk", "Старая развалюха", 0x8a7a5a, 13.0, 8.0, 1.8, 3.9, 0.7, Some([1.5, 0.6, 1.8, -0.2]), Kind::Car),
    ("rustvan", "Ржавый фургончик", 0x9a8a6a, 11.0, 6.0, 2.0, 4.4, 1.4, None, Kind::Car),
    ("lux", "Бизнес-седан", 0x0a0a0c, 31.0, 22.0, 2.0, 5.0, 0.62, Some([1.7, 0.6, 2.4, -0.2]), Kind::Car),
    ("suvlux", "Премиум-внедорожник", 0x0a0a0c, 29.0, 21.0, 2.15, 4.9, 0.95, Some([1.85, 0.8, 2.7, -0.3]), Kind::Car),
    ("gt", "Гран Туризмо", 0xd8d2c0, 36.0, 30.0, 2.0, 4.7, 0.5, Some([1.55, 0.45, 1.7, -0.2]), Kind::Car),
    ("hyper", "Гиперкар", 0xff1744, 50.0, 44.0, 2.2, 4.7, 0.38, Some([1.45, 0.36, 1.4, -0.1]), Kind::Car),
    ("hothatch", "Хот-хэтч", 0xe03030, 26.0, 22.0, 1.85, 3.9, 0.62, Some([1.55, 0.6, 1.9, -0.2]), Kind::Car),
    ("coupe", "Купе", 0xc0c0c8, 29.0, 24.0, 1.95, 4.3, 0.5, Some([1.5, 0.45, 1.7, -0.2]), Kind::Car),
    ("roadster", "Родстер", 0xffffff, 30.0, 25.0, 1.9, 4.1, 0.46, Some([1.4, 0.38, 1.2, -0.3]), Kind::Car),
    ("taxi", "Такси", 0xffd400, 22.0, 16.0, 1.9, 4.2, 0.65, Some([1.65, 0.62, 2.1, -0.2]), Kind::Car),
    ("jeep", "Джип", 0x3a5a3a, 22.0, 15.0, 2.0, 4.2, 1.0, Some([1.75, 0.8, 2.5, -0.3]), Kind::Car),
    ("muscle", "Масл-кар", 0x111111, 30.0, 24.0, 2.0, 4.8, 0.55, Some([1.55, 0.5, 1.8, -0.4]), Kind::Car),
    ("hatch", "Хэтчбек", 0xe05a5a, 19.0, 14.0, 1.7, 3.4, 0.65, Some([1.5, 0.65, 2.0, -0.4]), Kind::Car),
    ("limo", "Лимузин", 0x111111, 21.0, 13.0, 2.0, 6.6, 0.65, Some([1.65, 0.62, 3.2, -0.4]), Kind::Car),
    ("bus", "Автобус", 0xe0a020, 14.0, 7.0, 2.4, 8.0, 2.0, None, Kind::Car),
    ("truck", "Грузовик", 0x3a5a8a, 15.0, 8.0, 2.3, 6.5, 2.2, None, Kind::Car),
    ("bike", "Велосипед", 0xd02020, 9.0, 9.0, 0.7, 1.8, 0.9, None, Kind::Bike(0.35)),
    ("scooter", "Скутер", 0xff7aa8, 17.0, 12.0, 0.7, 1.5, 0.9, None, Kind::Bike(0.25)),
    ("moto", "Мотоцикл", 0x111111, 36.0, 30.0, 0.8, 2.2, 1.0, None, Kind::Bike(0.38)),
    ("chopper", "Байк", 0x222222, 30.0, 22.0, 0.8, 2.6, 1.0, None, Kind::Bike(0.4)),
    ("boat", "Катер", 0xffffff, 34.0, 15.0, 2.2, 6.0, 0.5, None, Kind::Boat),
    ("heli", "Вертолёт", 0xcc2222, 42.0, 16.0, 2.4, 8.0, 2.0, None, Kind::Heli),
    ("police", "Полиция", 0x1a2a5a, 26.0, 20.0, 1.9, 4.4, 0.65, Some([1.65, 0.62, 2.1, -0.2]), Kind::Car),
    // Cab data for police.js special types is not ported (drivers never spawn on them).
    ("swat", "Спецназ", 0x1b1b1b, 24.0, 18.0, 2.2, 5.0, 0.9, None, Kind::Car),
    ("army", "Военный джип", 0x4b5a2a, 26.0, 20.0, 2.2, 5.0, 0.95, None, Kind::Car),
    ("tank", "Танк", 0x3f4a2a, 14.0, 10.0, 3.2, 7.0, 1.4, None, Kind::Car),
];

// Parked car sets from cars.js:510-519.
const T0: [&str; 8] = ["beater", "beater", "junk", "wreck", "rustvan", "van", "pickup", "junk"];
const Z0: &[u8] = b"ihp";
const T1: [&str; 9] = ["sport", "sport", "super", "hyper", "gt", "coupe", "hothatch", "roadster", "lux"];
const Z1: &[u8] = b"tb";
const T2: [&str; 8] = ["sedan", "pickup", "sedan", "hothatch", "coupe", "suvlux", "lux", "junk"];
const Z2: &[u8] = b"m";
// Traffic types from cars.js:516.
const T3: [&str; 13] = [
    "sedan", "beater", "sport", "van", "sedan", "junk", "wreck", "lux", "suvlux", "hothatch", "coupe", "gt", "hyper",
];
// Extra 40 parked cars, vehicles-extra.js:69-78.
const EXTRA40: [&str; 28] = [
    "taxi", "jeep", "muscle", "hatch", "police", "limo", "sedan", "sport", "moto", "moto", "bike", "scooter", "chopper",
    "bike", "hatch", "sedan", "bike", "scooter", "junk", "wreck", "lux", "suvlux", "gt", "hyper", "hothatch", "coupe",
    "roadster", "rustvan",
];
const EXTRA40_ZONES: &[u8] = b"tmhib";
// Extra 30 traffic cars, vehicles-extra.js:80-93.
const TRAF30: [&str; 33] = [
    "sedan", "taxi", "hatch", "jeep", "police", "muscle", "bus", "truck", "van", "moto", "moto", "scooter", "bike",
    "bike", "sport", "limo", "chopper", "sedan", "hatch", "bike", "scooter", "moto", "sedan", "junk", "wreck", "lux",
    "suvlux", "gt", "hyper", "hothatch", "coupe", "roadster", "rustvan",
];
// Boat launch spots, islands.js:80.
const BOAT_SPOTS: [[f32; 2]; 8] = [
    [220.0, 150.0],
    [640.0, 150.0],
    [150.0, 250.0],
    [570.0, 250.0],
    [570.0, 570.0],
    [210.0, 570.0],
    [330.0, 630.0],
    [545.0, 595.0],
];
// Heli pads on the islands, islands.js:74-79 (x = i*CELL + 52, z = j*CELL + 31).
// TODO: the keyCell pad (buildings.js:191).
const HELI_PADS: [[f32; 2]; 2] = [
    [11.0 * 60.0 + 52.0, 4.0 * 60.0 + 31.0],
    [0.0 * 60.0 + 52.0, 6.0 * 60.0 + 31.0],
];

/// Car type data (c.T in JS).
#[derive(Component, Debug)]
pub struct CarType {
    pub name: &'static str,
    pub max_v: f32,
    pub acc: f32,
    pub w: f32,
    pub l: f32,
    pub h: f32,
    /// Cab offset [x, y, z, dz] from CT.cab; None for buses, trucks and bikes.
    pub cab: Option<[f32; 4]>,
    pub kind: Kind,
}

/// Upgrades bought in the tuning shop (MY.up in misc-props.js:226-260).
/// Effects on maxV/acc are applied in drive(); the shop UI itself is stage 6.
#[derive(Resource, Default, Debug)]
pub struct MyCar {
    pub entity: Option<Entity>,
    pub up: Upgrades,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Upgrades {
    pub eng: bool,
    pub turbo: bool,
    pub nos: bool,
    pub spo: bool,
    pub str: bool,
    pub neon: bool,
}

/// Nitro tank (NT in stealth.js:592-594): fills at .12/s, drains at .25/s.
#[derive(Resource, Default, Debug)]
pub struct Nitro(pub f32);

/// Crash damage cooldown (crT in collisions.js:37, decremented in gunStep).
#[derive(Resource, Default, Debug)]
pub struct CrashCd(pub f32);

/// Camera distance of the JS loop: 7 on foot (stealth.js:662), 11 in a car (stealth.js:637),
/// 21 in a helicopter (stealth.js:578).
#[derive(Resource, Default, Debug)]
pub struct CameraDist(pub f32);

/// Seated driver model on a traffic car (c.drv in vehicles-extra.js:60-76).
#[derive(Component, Default, Debug)]
pub struct Driver(pub Option<Entity>);

/// Helicopter flight state (c.y, c.vy, c.tp, c.rl, c.on in islands.js:63-91).
#[derive(Component, Default, Debug)]
pub struct Heli {
    pub y: f32,
    pub vy: f32,
    pub tp: f32,
    pub rl: f32,
    pub on: bool,
}

/// Knock-back after a hit (kx, kz, kr, kt in collisions.js).
#[derive(Component, Default, Debug)]
pub struct Knock {
    pub kx: f32,
    pub kz: f32,
    pub kr: f32,
    pub kt: f32,
}

/// The car the player drives (cur in state.js).
#[derive(Resource, Default, Debug)]
pub struct CurrentCar(pub Option<Entity>);

/// AI lane state from spawnCar(..., ai) in cars.js:483-497 and trafStep in traffic-lights.js.
/// p: position along the road, f: lateral lane coordinate, d: direction, cs: current speed.
#[derive(Component, Debug)]
pub struct Traffic {
    pub d: f32,
    pub hz: bool,
    pub p: f32,
    pub f: f32,
    pub base: f32,
    pub cs: f32,
    pub dd: bool,
}

/// Deterministic stand-in for Math.random (shared with police.rs).
pub(crate) struct Rng(pub(crate) u32);

impl Rng {
    pub(crate) fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
    pub(crate) fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.next() * (b - a)
    }
}

fn wrap_angle(a: f32) -> f32 {
    let mut a = (a + PI) % TAU;
    if a < 0.0 {
        a += TAU;
    }
    a - PI
}

fn hex(c: u32) -> Color {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// rp() in map-zones.js: a random point on a road with its heading.
pub(crate) fn rp(world: &WorldMap, rng: &mut Rng) -> (f32, f32, f32) {
    let mut r = (0.0, 0.0, 0.0);
    for _ in 0..300 {
        let q = rng.range(0.0, N as f32).floor() * CELL + 10.0;
        r = if rng.next() < 0.5 {
            (rng.range(5.0, WS - 5.0), q, FRAC_PI_2)
        } else {
            (q, rng.range(5.0, WS - 5.0), 0.0)
        };
        if world.road_at(r.0, r.1) {
            break;
        }
    }
    r
}

/// Position part of spawnCar (non-AI): try up to 300 road points in the wanted zones,
/// then shift 4 m to the side of the road.
fn spawn_point(world: &WorldMap, rng: &mut Rng, zones: &[u8]) -> (f32, f32, f32) {
    let mut q = rp(world, rng);
    let mut t = 1;
    while !zones.contains(&world.zone_at(q.0, q.1)) && t < 300 {
        q = rp(world, rng);
        t += 1;
    }
    let hz = q.2 > 1.0;
    if hz { (q.0, q.1 + 4.0, q.2) } else { (q.0 + 4.0, q.1, q.2) }
}

/// park() in vehicles-extra.js:60: a random cell of zone zn, lane offset ±(bike ? 8.3 : 7.5).
fn park(world: &WorldMap, rng: &mut Rng, zn: u8, bike: bool) -> (f32, f32, f32) {
    let n = N as f32;
    let (mut i, mut j) = (0i32, 0i32);
    for t in 0..300 {
        i = (rng.next() * n) as i32;
        j = (rng.next() * n) as i32;
        if t == 299 || world.zone_at(i as f32 * CELL + 30.0, j as f32 * CELL + 30.0) == zn {
            break;
        }
    }
    let a = i as f32 * CELL + rng.range(24.0, 56.0);
    let r = j as f32 * CELL + 10.0 + (if rng.next() < 0.5 { 1.0 } else { -1.0 }) * if bike { 8.3 } else { 7.5 };
    let dir = if rng.next() < 0.5 { 0.0 } else { PI };
    if rng.next() < 0.5 {
        (a, r, FRAC_PI_2 + dir)
    } else {
        (r, a, dir)
    }
}

fn car_entry(key: &str) -> Option<&'static (&'static str, &'static str, u32, f32, f32, f32, f32, f32, Option<[f32; 4]>, Kind)> {
    CAR_TYPES.iter().find(|c| c.0 == key)
}

/// Spawns one car entity with a cuboid body child (mkCar body box at y0 = .35 + h*.5).
/// Detailed bike/boat/heli models (mkBike, mkBoat, mkHeliV) are a visual TODO.
#[allow(clippy::too_many_arguments)]
#[derive(Default)]
struct CarAssetCache {
    bodies: std::collections::HashMap<&'static str, Handle<Mesh>>,
    mats: std::collections::HashMap<u32, Handle<StandardMaterial>>,
    driver_mesh: Option<Handle<Mesh>>,
    driver_mats: [Option<Handle<StandardMaterial>>; 12],
}

impl CarAssetCache {
    fn body(&mut self, meshes: &mut Assets<Mesh>, key: &'static str, w: f32, hgt: f32, l: f32) -> Handle<Mesh> {
        self.bodies.entry(key).or_insert_with(|| meshes.add(Cuboid::new(w, hgt, l))).clone()
    }
    fn mat(&mut self, materials: &mut Assets<StandardMaterial>, color: u32) -> Handle<StandardMaterial> {
        self.mats.entry(color).or_insert_with(|| materials.add(hex(color))).clone()
    }
    fn driver_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.driver_mesh.get_or_insert_with(|| meshes.add(Capsule3d::new(0.24, 0.8))).clone()
    }
    fn driver_mat(&mut self, materials: &mut Assets<StandardMaterial>, idx: usize) -> Handle<StandardMaterial> {
        let i = idx % 12;
        self.driver_mats[i]
            .get_or_insert_with(|| materials.add(Color::hsl(i as f32 * 30.0, 0.6, 0.48)))
            .clone()
    }
}

thread_local! {
    static CAR_CACHE: std::cell::RefCell<CarAssetCache> = std::cell::RefCell::new(CarAssetCache::default());
}

fn spawn_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    entry: &(&'static str, &'static str, u32, f32, f32, f32, f32, f32, Option<[f32; 4]>, Kind),
    x: f32,
    z: f32,
    h: f32,
) -> Entity {
    let (key, name, color, max_v, acc, w, l, hgt, cab, kind) = *entry;
    let (mesh, material) = CAR_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        (c.body(meshes, key, w, hgt, l), c.mat(materials, color))
    });
    commands
        .spawn((
            Vehicle { v: 0.0, heading: h },
            CarType { name, max_v, acc, w, l, h: hgt, cab, kind },
            Knock::default(),
            crate::weapons::CarHp::default(),
            Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(h)),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::from_xyz(0.0, 0.35 + hgt * 0.5, 0.0)));
        })
        .id()
}

/// addDriver in vehicles-extra.js:60-76: the seated driver model (scale .8).
fn driver_offset(cab: Option<[f32; 4]>, kind: Kind, h: f32, l: f32) -> (f32, f32, f32) {
    match kind {
        Kind::Bike(_) => (0.0, 0.05, -0.1),
        _ => match cab {
            Some(c) => {
                let top = 0.35 + h;
                (-0.45, top + c[1] * 0.5 - 1.92 * 0.8, c[3] - 0.2)
            }
            None => (-0.45, 0.35 + h - 0.9, l * 0.22),
        },
    }
}

fn spawn_cars(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    world: Res<WorldMap>,
) {
    let mut rng = Rng(0x2545_f491);

    // Parked cars of the three base sets, then re-parked by vehicles-extra.js:66
    // (cars.forEach(c => park(c, zoneOf(c.x, c.z)))).
    let sets: [(&[&str], &[u8], usize); 3] = [(&T0, Z0, 36), (&T1, Z1, 36), (&T2, Z2, 24)];
    for (types, zones, count) in sets {
        for _ in 0..count {
            let (sx, sz, _) = spawn_point(&world, &mut rng, zones);
            let zn = world.zone_at(sx, sz);
            let key = types[(rng.next() * types.len() as f32) as usize % types.len()];
            let Some(entry) = car_entry(key) else { continue };
            let bike = matches!(entry.9, Kind::Bike(_));
            let (x, z, h) = park(&world, &mut rng, zn, bike);
            spawn_car(&mut commands, &mut meshes, &mut materials, entry, x, z, h);
        }
    }

    // MY in misc-props.js:202-214: the player's own sedan with empty upgrades.
    // The garage room (rooms-shops.js) is not ported yet, so MY parks next to the start.
    if let Some(entry) = car_entry("sedan") {
        let my = spawn_car(
            &mut commands,
            &mut meshes,
            &mut materials,
            &("my", entry.1, entry.2, entry.3, entry.4, entry.5, entry.6, entry.7, entry.8, entry.9),
            PLAYER_START.x + 5.0,
            PLAYER_START.z + 3.0,
            0.0,
        );
        commands.insert_resource(MyCar { entity: Some(my), up: Upgrades::default() });
    }

    // Extra 40 parked cars, vehicles-extra.js:69-78.
    for _ in 0..40 {
        let zn = EXTRA40_ZONES[(rng.next() * 5.0) as usize % EXTRA40_ZONES.len()];
        let key = EXTRA40[(rng.next() * EXTRA40.len() as f32) as usize % EXTRA40.len()];
        let Some(entry) = car_entry(key) else { continue };
        let bike = matches!(entry.9, Kind::Bike(_));
        let (x, z, h) = park(&world, &mut rng, zn, bike);
        spawn_car(&mut commands, &mut meshes, &mut materials, entry, x, z, h);
    }

    // 40 base traffic cars (cars.js:520) plus 30 more with drivers (vehicles-extra.js:80-93).
    for i in 0..70 {
        let key = if i < 40 {
            T3[(rng.next() * T3.len() as f32) as usize % T3.len()]
        } else {
            TRAF30[(rng.next() * TRAF30.len() as f32) as usize % TRAF30.len()]
        };
        let Some(entry) = car_entry(key) else { continue };
        let (_, name, color, max_v, acc, w, l, hgt, cab, kind) = *entry;
        let d = if rng.next() < 0.5 { 1.0 } else { -1.0 };
        let (qx, qz, qh) = rp(&world, &mut rng);
        let hz = qh > 1.0;
        let h = if hz {
            if d > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }
        } else if d > 0.0 {
            0.0
        } else {
            PI
        };
        let lane_p = if hz { qx } else { qz };
        let lane_f = (if hz { qz } else { qx }) + if hz { d * 4.0 } else { -d * 4.0 };
        let sp = rng.range(6.0, 11.0) * if max_v > 30.0 { 1.4 } else { 1.0 };
        let (x, z) = if hz { (lane_p, lane_f) } else { (lane_f, lane_p) };
        let (dx, dy, dz) = driver_offset(cab, kind, hgt, l);
        let d_idx = (rng.next() * 12.0) as usize;
        let _ = (rng.next(), rng.next());
        let (body, body_mat, drv, dmat) = CAR_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            (
                c.body(&mut meshes, key, w, hgt, l),
                c.mat(&mut materials, color),
                c.driver_mesh(&mut meshes),
                c.driver_mat(&mut materials, d_idx),
            )
        });
        let parent = commands
            .spawn((
                Vehicle { v: 0.0, heading: h },
                CarType { name, max_v, acc, w, l, h: hgt, cab, kind },
                Knock::default(),
                crate::weapons::CarHp::default(),
                Traffic { d, hz, p: lane_p, f: lane_f, base: sp, cs: sp, dd: false },
                Driver::default(),
                Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(h)),
                Visibility::default(),
            ))
            .id();
        commands.spawn((Mesh3d(body), MeshMaterial3d(body_mat), Transform::from_xyz(0.0, 0.35 + hgt * 0.5, 0.0), ChildOf(parent)));
        let de = commands.spawn((Mesh3d(drv), MeshMaterial3d(dmat), Transform::from_xyz(dx, dy, dz), ChildOf(parent))).id();
        commands.entity(parent).insert(Driver(Some(de)));
    }

    // Boats and helis from islands.js:74-80.
    for p in BOAT_SPOTS {
        if let Some(entry) = car_entry("boat") {
            spawn_car(&mut commands, &mut meshes, &mut materials, entry, p[0], p[1], rng.range(0.0, TAU));
        }
    }
    for p in HELI_PADS {
        if let Some(entry) = car_entry("heli") {
            let e = spawn_car(&mut commands, &mut meshes, &mut materials, entry, p[0], p[1], rng.range(0.0, TAU));
            // addVeh in islands.js:63-73: y starts at 1.7 on the pad.
            commands.entity(e).insert(Heli { y: 1.7, vy: 0.0, tp: 0.0, rl: 0.0, on: false });
        }
    }
}

/// Snapshot of a car for collision checks.
struct Body {
    e: Entity,
    x: f32,
    z: f32,
    h: f32,
    w: f32,
    l: f32,
}

/// hitCar in collisions.js: rotated rectangle test against every other car.
fn hit_car(bodies: &[Body], x: f32, z: f32, r: f32, skip: Option<Entity>) -> Option<usize> {
    for (i, c) in bodies.iter().enumerate() {
        if Some(c.e) == skip {
            continue;
        }
        let (dx, dz) = (x - c.x, z - c.z);
        if dx * dx + dz * dz > 81.0 {
            continue;
        }
        let (s, k) = c.h.sin_cos();
        let a = dx * s + dz * k;
        let b = dx * k - dz * s;
        if a.abs() < c.l / 2.0 + r && b.abs() < c.w / 2.0 + r {
            return Some(i);
        }
    }
    None
}

/// cOK in collisions.js, for the walk step: allow the step when above cars,
/// already inside one, or when the new point is free.
pub fn car_ok(bodies_xz: &[(f32, f32, f32, f32, f32)], py: f32, px: f32, pz: f32, x: f32, z: f32) -> bool {
    let hit = |x: f32, z: f32| {
        bodies_xz.iter().any(|&(cx, cz, h, w, l)| {
            let (dx, dz) = (x - cx, z - cz);
            if dx * dx + dz * dz > 81.0 {
                return false;
            }
            let (s, k) = h.sin_cos();
            (dx * s + dz * k).abs() < l / 2.0 + 0.4 && (dx * k - dz * s).abs() < w / 2.0 + 0.4
        })
    };
    py > 1.4 || hit(px, pz) || !hit(x, z)
}

/// crashChk in collisions.js: 9 points of the car body.
fn crash_chk(bodies: &[Body], me: &Body, nx: f32, nz: f32) -> Option<usize> {
    let (s, k) = me.h.sin_cos();
    let (hl, hw) = (me.l / 2.0, me.w / 2.0);
    for a in [-hl, 0.0, hl] {
        for b in [-hw, 0.0, hw] {
            if let Some(o) = hit_car(bodies, nx + s * a + k * b, nz + k * a - s * b, 0.15, Some(me.e)) {
                return Some(o);
            }
        }
    }
    None
}

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentCar>()
            .init_resource::<Nitro>()
            .init_resource::<CrashCd>()
            .init_resource::<CameraDist>()
            .add_systems(Startup, spawn_cars)
            .add_systems(Update, toggle_vehicle.in_set(LoopSet::Input))
            .add_systems(Update, drive.in_set(LoopSet::Movement))
            .add_systems(Update, heli_step.in_set(LoopSet::Movement).after(drive))
            .add_systems(Update, knock_step.in_set(LoopSet::Simulation))
            .add_systems(Update, traffic_step.in_set(LoopSet::Simulation).after(knock_step))
            .add_systems(Update, sync_vehicle.in_set(LoopSet::Simulation).after(traffic_step))
            .add_systems(Update, crash_cd_step.in_set(LoopSet::Simulation))
            .add_systems(Update, dd_park_step.in_set(LoopSet::Simulation).after(traffic_step));
    }
}

/// toggle() in input.js:166-217 with the island-shops.js wrapper: nearest() includes
/// traffic cars, and E on one ejects the driver before entering (vehicles-extra.js:141-159).
#[allow(clippy::too_many_arguments)]
fn toggle_vehicle(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldMap>,
    mut mode: ResMut<PlayMode>,
    mut cur: ResMut<CurrentCar>,
    mut rig: ResMut<CameraRig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut players: Query<(&mut Transform, &mut Player, &mut Visibility), Without<Vehicle>>,
    mut cars: Query<(Entity, &Transform, &mut Vehicle, &CarType, Option<&Traffic>, Option<&Driver>, Option<&mut Heli>), Without<Player>>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let Ok((mut pt, mut player, mut vis)) = players.single_mut() else {
        return;
    };
    match *mode {
        PlayMode::Walk => {
            let (px, pz) = (pt.translation.x, pt.translation.z);
            // nearest() in vehicles-extra.js:141-152: closest car among parked and traffic.
            let mut best: Option<(Entity, f32, Kind)> = None;
            let mut bd2 = 25.0f32;
            for (e, t, v, ty, traf, _drv, _heli) in cars.iter() {
                let (dx, dz) = (t.translation.x - px, t.translation.z - pz);
                let d2 = dx * dx + dz * dz;
                if d2 < bd2 {
                    bd2 = d2;
                    best = Some((e, v.heading, ty.kind));
                    let _ = traf;
                }
            }
            let Some((e, h, kind)) = best else {
                info!("Рядом нет машины");
                return;
            };
            // A boat can be entered while swimming (input.js:169-172).
            if world.water(px, pz) && kind != Kind::Boat {
                info!("Из воды не сесть");
                return;
            }
            // island-shops.js:83-89: eject the driver out of a traffic car.
            if let Ok((_, ct, cv, _, traf, drv, _)) = cars.get(e) {
                if traf.is_some() {
                    commands.entity(e).remove::<Traffic>();
                    if let Some(Driver(Some(de))) = drv {
                        let (cx, cz, ch) = (ct.translation.x, ct.translation.z, cv.heading);
                        let ex = cx + ch.cos() * 2.5;
                        let ez = cz - ch.sin() * 2.5;
                        let mut n = crate::npc::walker_at(ex, ez);
                        n.hp = 3.0;
                        n.flee = 6.0;
                        n.sp = 2.0;
                        crate::npc::spawn_walker(&mut commands, &mut meshes, &mut materials, ex, ez, n, shirt_color(time.elapsed_secs()));
                        commands.entity(*de).despawn();
                        commands.entity(e).insert(Driver(None));
                        info!("Ты выкинул водителя!");
                    }
                }
            }
            *mode = PlayMode::Drive;
            cur.0 = Some(e);
            *vis = Visibility::Hidden;
            rig.yaw = h;
        }
        PlayMode::Drive => {
            let Some(e) = cur.0 else {
                *mode = PlayMode::Walk;
                return;
            };
            let Ok((_, t, mut v, ty, _traf, _drv, heli)) = cars.get_mut(e) else {
                return;
            };
            // A helicopter must land first (input.js:180-183).
            if let Some(mut h) = heli {
                if h.y > 2.4 {
                    info!("Сначала посади вертолёт на землю");
                    return;
                }
                h.on = false;
            }
            let (cx, cz, h) = (t.translation.x, t.translation.z, v.heading);
            let ox = h.cos() * 3.0;
            let oz = h.sin() * 3.0;
            let (mut x, mut z) = (cx + ox, cz - oz);
            let ok_spot = |sx: f32, sz: f32| !world.hit(sx, sz, 0.6) && !world.blocked(sx, sz) && (ty.kind == Kind::Boat || !world.water(sx, sz));
            let mut found = false;
            'outer: for r in [3.0f32, 4.5, 6.0] {
                for k in 0..8 {
                    let a = h - FRAC_PI_2 + k as f32 * FRAC_PI_4;
                    let (sx, sz) = (cx + a.sin() * r, cz + a.cos() * r);
                    if ok_spot(sx, sz) {
                        x = sx;
                        z = sz;
                        found = true;
                        break 'outer;
                    }
                }
            }
            if !found && world.blocked(x, z) {
                x = cx - ox;
                z = cz + oz;
                if world.blocked(x, z) {
                    x = cx;
                    z = cz;
                }
            }
            pt.translation.x = x;
            pt.translation.z = z;
            pt.translation.y = pt.translation.y.max(0.0);
            player.vy = 0.0;
            v.v = 0.0;
            *mode = PlayMode::Walk;
            cur.0 = None;
            *vis = Visibility::Inherited;
        }
    }
}

/// Pseudo-random shirt colour from the clock (same trick as knockCar's rnd).
pub(crate) fn shirt_color(t: f32) -> u32 {
    let q = (t * 7919.0).sin() * 43758.547;
    let h = q - q.floor();
    crate::human::color_to_u32(Color::hsl(h * 360.0, 0.6, 0.5))
}

/// Resources of the drive branch, bundled to stay under Bevy's 16-param system limit.
#[derive(SystemParam)]
pub struct DriveRes<'w> {
    my: Res<'w, MyCar>,
    cash: ResMut<'w, Cash>,
    shot_noise: ResMut<'w, crate::gangs::ShotNoise>,
    nitro: ResMut<'w, Nitro>,
    crash_cd: ResMut<'w, CrashCd>,
    damage: ResMut<'w, DamageQueue>,
    cam_dist: ResMut<'w, CameraDist>,
}

/// killDriver in car-shooting.js:74-108: the driver falls out dead (+$50).
/// TODO: wCop / wCrime wanted level (police integration).
pub fn kill_driver(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    elapsed: f32,
    x: f32,
    z: f32,
    h: f32,
    de: Entity,
    cash: &mut Cash,
) {
    let ex = x + h.cos() * 1.8;
    let ez = z - h.sin() * 1.8;
    let mut n = crate::npc::walker_at(ex, ez);
    n.dead = 3.0;
    n.hp = 0.0;
    n.flee = 0.0;
    crate::npc::spawn_walker(commands, meshes, materials, ex, ez, n, shirt_color(elapsed + 1.0));
    commands.entity(de).despawn();
    cash.0 += 50;
}

/// Drive branch of the main loop, stealth.js:586-634, with nitro (stealth.js:592-604),
/// MY upgrade multipliers (MYUP in misc-props.js:226-242), boat blocked test bBl
/// (map-zones.js:74), carHurt (collisions.js:37-50) and knockCar traffic side effects.
#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldMap>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    mut res: DriveRes,
    mut input: ResMut<MoveInput>,
    mut rig: ResMut<CameraRig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut players: Query<&mut Transform, (With<Player>, Without<Vehicle>)>,
    mut cars: Query<
        (
            Entity,
            &mut Transform,
            &mut Vehicle,
            &CarType,
            &mut Knock,
            Option<&mut Traffic>,
            Option<&Driver>,
            Option<&Heli>,
        ),
        Without<Player>,
    >,
) {
    if *mode != PlayMode::Drive {
        return;
    }
    res.cam_dist.0 = 11.0; // dist = 11 in the drive branch (stealth.js:637)
    let Some(e) = cur.0 else { return };
    {
        let Ok((_, _, _, ty, _, _, _, heli)) = cars.get(e) else { return };
        if ty.kind == Kind::Heli || heli.is_some() {
            return; // heliStep below
        }
    }
    let dt = time.delta_secs();
    input.jump = false;
    let (jx, jy) = (input.x.clamp(-1.0, 1.0), input.y.clamp(-1.0, 1.0));
    let bodies: Vec<Body> = cars
        .iter()
        .map(|(e, t, v, c, _, _, _, _)| Body { e, x: t.translation.x, z: t.translation.z, h: v.heading, w: c.w, l: c.l })
        .collect();

    let mut knock: Option<(Entity, f32, f32, f32, f32)> = None;
    let (car_x, car_z);
    {
        let Ok((_, mut t, mut c, ty, _kn0, _traf, _driver, _heli)) = cars.get_mut(e) else { return };
        let br = keys.pressed(KeyCode::Space);
        // own = c === MY in stealth.js:591; eng/turbo multipliers from MYUP f().
        let own = res.my.entity == Some(e);
        let acc = if own {
            ty.acc * if res.my.up.eng { 1.1 } else { 1.0 } * if res.my.up.turbo { 1.35 } else { 1.0 }
        } else {
            ty.acc
        };
        let max_v = if own { ty.max_v * if res.my.up.eng { 1.18 } else { 1.0 } } else { ty.max_v };
        // nit = own && up.nos && KeyN && NT > .02 && !br && v > 1 (stealth.js:592).
        let nit = own && res.my.up.nos && keys.pressed(KeyCode::KeyN) && res.nitro.0 > 0.02 && !br && c.v > 1.0;
        if own && res.my.up.nos {
            // NT = clamp(NT + (nit ? -.25 : .12) * dt, 0, 1).
            res.nitro.0 = (res.nitro.0 + if nit { -0.25 } else { 0.12 } * dt).clamp(0.0, 1.0);
        }
        c.v += (if br { 0.0 } else { jy * acc * dt }) + if nit { acc * 1.3 * dt } else { 0.0 };
        if br {
            c.v -= c.v.signum() * c.v.abs().min(42.0 * dt);
        }
        c.v -= c.v * 0.5 * dt;
        if c.v < -8.0 {
            c.v = -8.0;
        }
        // cap = T.maxV * (nit ? 1.4 : 1).
        let cap = max_v * if nit { 1.4 } else { 1.0 };
        if c.v > cap {
            c.v = cap.max(c.v - 14.0 * dt);
        }
        if nit && rig.shake < 0.12 {
            rig.shake = 0.12;
        }
        // TODO: nitro sparks (spark() in stealth.js:600).

        c.heading -= jx * 1.7 * dt * (c.v / 6.0).clamp(-1.0, 1.0);
        let (s, k) = c.heading.sin_cos();
        let (x0, z0) = (t.translation.x, t.translation.z);
        let nx = x0 + s * c.v * dt;
        let nz = z0 + k * c.v * dt;
        let v0 = c.v.abs();
        // bl in stealth.js:613: boats are blocked off water (bBl in map-zones.js:74).
        let bl = |x: f32, z: f32| match ty.kind {
            Kind::Boat => !(x > -520.0 && z > -520.0 && x < WS + 520.0 && z < WS + 520.0 && world.water(x, z)),
            _ => world.blocked(x, z),
        };
        let me = Body { e, x: x0, z: z0, h: c.heading, w: ty.w, l: ty.l };

        // carContact in collisions.js:72-103.
        if let Some(oc) = crash_chk(&bodies, &me, nx, nz) {
            if let Some(o0) = crash_chk(&bodies, &me, x0, z0) {
                let o = &bodies[o0];
                let (ax, az) = (x0 - o.x, z0 - o.z);
                let al = ax.hypot(az).max(1e-6);
                if (nx - x0) * ax + (nz - z0) * az < 0.0 {
                    c.v *= 0.5;
                } else if !bl(nx, nz) {
                    t.translation.x = nx;
                    t.translation.z = nz;
                }
                let px = t.translation.x + ax / al * 4.0 * dt;
                let pz = t.translation.z + az / al * 4.0 * dt;
                if !bl(px, pz) {
                    t.translation.x = px;
                    t.translation.z = pz;
                }
            } else {
                if v0 > 4.0 {
                    // knockCar in collisions.js:49-71.
                    let o = &bodies[oc];
                    let (ax, az) = (o.x - x0, o.z - z0);
                    let al = ax.hypot(az).max(1e-6);
                    let f = (v0 * 0.85).min(28.0) * if c.v < 0.0 { -1.0 } else { 1.0 };
                    let a = f.abs();
                    let rnd = {
                        let q = (time.elapsed_secs() * 12.9898).sin() * 43758.547;
                        q - q.floor()
                    };
                    knock = Some((
                        o.e,
                        s * f * 0.75 + ax / al * a * 0.45,
                        k * f * 0.75 + az / al * a * 0.45,
                        (rnd - 0.5) * (v0 * 0.2).min(6.0),
                        v0,
                    ));
                }
                c.v = if v0 > 2.5 { c.v * -0.25 } else { 0.0 };
                rig.shake += (v0 * 0.05).min(1.0);
                // carHurt in collisions.js:37-50.
                if res.crash_cd.0 <= 0.0 && v0 > 3.0 {
                    res.crash_cd.0 = 0.5;
                    let kmh = (v0 * 3.6).round() as i32;
                    let d = ((v0 - 3.0) * 1.7).clamp(2.0, 75.0).round();
                    res.damage.0.push((d, Some(format!("💀 Разбился на {} км/ч. -30% денег", kmh))));
                    info!("💥 Авария на {} км/ч: −{} ❤", kmh, d as i32);
                    // gangNoise(30) in collisions.js:41.
                    res.shot_noise.0.push((t.translation.x, t.translation.z, 30.0));
                }
            }
        } else if bl(nx + s * 2.2, nz + k * 2.2)
            || bl(nx - s * 2.2, nz - k * 2.2)
            || bl(nx, nz)
        {
            if v0 > 8.0 {
                rig.shake += 0.5;
            }
            c.v *= -0.3;
        } else {
            t.translation.x = nx;
            t.translation.z = nz;
        }
        t.rotation = Quat::from_rotation_y(c.heading);

        if c.v.abs() > 2.0 {
            let d = wrap_angle(c.heading - rig.yaw);
            rig.yaw += d * (dt * 2.0).min(1.0);
        }
        car_x = t.translation.x;
        car_z = t.translation.z;
    }

    if let Some((o, kx, kz, kr, v0)) = knock {
        if let Ok((_, ot, mut ov, oty, mut okn, otraf, odrv, _)) = cars.get_mut(o) {
            okn.kx = kx;
            okn.kz = kz;
            okn.kr = kr;
            okn.kt = 1.4;
            ov.v = 0.0;
            // knockCar traffic side effects: cs = 0, dd at v0 > 12, killDriver
            // on strong crashes (collisions.js:62-68, car-shooting.js:74-96).
            if let Some(mut tr) = otraf {
                tr.cs = 0.0;
                // killDriver in car-shooting.js:76 requires !o.dd (pre-crash state).
                let was_dd = tr.dd;
                if v0 > 12.0 {
                    tr.dd = true;
                }
                let bike = matches!(oty.kind, Kind::Bike(_));
                let kill = v0 > if bike { 6.0 } else { 16.0 };
                if kill && !was_dd {
                    if let Some(Driver(Some(de))) = odrv {
                        let (cx, cz, chd) = (ot.translation.x, ot.translation.z, ov.heading);
                        kill_driver(&mut commands, &mut meshes, &mut materials, time.elapsed_secs(), cx, cz, chd, *de, &mut res.cash);
                        commands.entity(o).insert(Driver(None));
                        tr.dd = true;
                    }
                }
            }
        }
    }

    // P.x = c.x; P.z = c.z
    if let Ok(mut pt) = players.single_mut() {
        pt.translation.x = car_x;
        pt.translation.z = car_z;
    }
}

/// knockStep in collisions.js:128-159.
fn knock_step(
    time: Res<Time>,
    world: Res<WorldMap>,
    cur: Res<CurrentCar>,
    mut cars: Query<(Entity, &mut Transform, &mut Vehicle, &mut Knock, Option<&mut Traffic>)>,
) {
    let dt = time.delta_secs();
    for (e, mut t, mut v, mut kn, mut tr) in cars.iter_mut() {
        if !(kn.kt > 0.0) || Some(e) == cur.0 {
            continue;
        }
        kn.kt -= dt;
        let (dx, dz) = (kn.kx * dt, kn.kz * dt);
        if world.blocked(t.translation.x + dx, t.translation.z + dz) {
            kn.kx *= -0.3;
            kn.kz *= -0.3;
        } else {
            t.translation.x += dx;
            t.translation.z += dz;
            // Keep the traffic lane in sync, collisions.js:142-150.
            if let Some(q) = tr.as_mut() {
                if q.hz {
                    q.p += dx;
                    q.f += dz;
                } else {
                    q.f += dx;
                    q.p += dz;
                }
            }
        }
        v.heading += kn.kr * dt;
        t.rotation = Quat::from_rotation_y(v.heading);
        let dmp = (1.0 - 2.5 * dt).max(0.0);
        kn.kx *= dmp;
        kn.kz *= dmp;
        kn.kr *= dmp;
        if kn.kt <= 0.0 {
            kn.kx = 0.0;
            kn.kz = 0.0;
            kn.kr = 0.0;
        }
    }
}

/// lightSt in traffic-lights.js:12-15: 0 green, 1 yellow, 2 red.
fn light_state(tm: f32, i: i32, j: i32, hz: bool) -> u8 {
    let t = (tm + ((i * 7 + j * 13) % 10) as f32 * 2.0) % 20.0;
    if hz {
        if t < 8.0 { 0 } else if t < 10.0 { 1 } else { 2 }
    } else if t < 10.0 {
        2
    } else if t < 18.0 {
        0
    } else {
        1
    }
}

fn wrap_lane(p: f32) -> f32 {
    if p < 0.0 {
        p + WS
    } else if p > WS {
        p - WS
    } else {
        p
    }
}

/// trafStep in traffic-lights.js:25-71 with trafAhead from collisions.js:104-119.
/// TODO: knockCar side effects on traffic (cs = 0, dd), drivers.
fn traffic_step(
    time: Res<Time>,
    game_time: Res<GameTime>,
    world: Res<WorldMap>,
    cur: Res<CurrentCar>,
    others: Query<(Entity, &Transform, &Vehicle, &CarType), Without<Traffic>>,
    mut traf: Query<(&mut Transform, &mut Vehicle, &mut Traffic)>,
) {
    let dt = time.delta_secs();
    let tm = game_time.elapsed;
    let n = N as i32;
    // trafAhead only looks at moving cars (or the player's car).
    let movers: Vec<(f32, f32, f32, f32)> = others
        .iter()
        .filter(|(e, _, v, _)| Some(*e) == cur.0 || v.v.abs() >= 1.0)
        .map(|(_, t, _, ty)| (t.translation.x, t.translation.z, ty.w, ty.l))
        .collect();
    let lanes: Vec<(bool, f32, f32, f32)> = traf.iter().map(|(_, _, q)| (q.hz, q.d, q.f, q.p)).collect();

    for (idx, (mut t, mut v, mut q)) in traf.iter_mut().enumerate() {
        let (ax, az) = if q.hz { (q.p + q.d * 14.0, q.f) } else { (q.f, q.p + q.d * 14.0) };
        if !world.road_or_bridge_at(ax, az) {
            let o = q.d;
            q.d = -o;
            q.f += if q.hz { -8.0 * o } else { 8.0 * o };
            v.heading = if q.hz {
                if q.d > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 }
            } else if q.d > 0.0 {
                0.0
            } else {
                PI
            };
            q.cs = 2.0;
        }
        q.p = wrap_lane(q.p);

        let mut target = q.base;
        let rc = if q.hz { q.f - q.d * 4.0 } else { q.f + q.d * 4.0 };
        let ri = ((rc - 10.0) / CELL).round() as i32;
        let k = (if q.d > 0.0 { ((q.p - 10.0) / CELL).ceil() } else { ((q.p - 10.0) / CELL).floor() }) as i32;
        let dist = (k as f32 * CELL + 10.0 - q.p) * q.d;
        if dist >= 11.0
            && dist < 28.0
            && k >= 0
            && k < n
            && ri >= 0
            && ri < n
            && light_state(tm, if q.hz { k } else { ri }, if q.hz { ri } else { k }, q.hz) != 0
        {
            target = target.min(((dist - 11.0) * 0.9).clamp(0.0, target));
        }

        for (j, &(hz, d, f, p)) in lanes.iter().enumerate() {
            if j != idx && hz == q.hz && d == q.d && (f - q.f).abs() < 1.0 {
                let g = (p - q.p) * q.d;
                if g > 0.0 && g < 16.0 {
                    target = target.min(((g - 7.0) * 0.8).clamp(0.0, target));
                }
            }
        }

        let (qx, qz) = (t.translation.x, t.translation.z);
        let (fx, fz) = if q.hz { (q.d, 0.0) } else { (0.0, q.d) };
        let mut ga = 99.0f32;
        for &(ox, oz, ow, ol) in &movers {
            let (dx, dz) = (ox - qx, oz - qz);
            let g = dx * fx + dz * fz;
            let l = (dx * fz - dz * fx).abs();
            if g > 0.0 && g < 18.0 && l < ow / 2.0 + 1.2 {
                ga = ga.min(g - ol / 2.0);
            }
        }
        if ga < 18.0 {
            target = target.min(((ga - 5.0) * 0.8).clamp(0.0, target));
        }
        if q.dd {
            target = 0.0;
        }

        let down = if q.dd { 5.0 } else { 14.0 };
        q.cs += (target - q.cs).clamp(-down * dt, 5.0 * dt);
        q.p = wrap_lane(q.p + q.d * q.cs * dt);
        let (x, z) = if q.hz { (q.p, q.f) } else { (q.f, q.p) };
        t.translation.x = x;
        t.translation.z = z;
        t.rotation = Quat::from_rotation_y(v.heading);
    }
}

/// heliStep in islands.js:92-130 and the heli camera branch of stealth.js:577-585.
#[allow(clippy::too_many_arguments)]
fn heli_step(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldMap>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    mut input: ResMut<MoveInput>,
    mut rig: ResMut<CameraRig>,
    mut cam_dist: ResMut<CameraDist>,
    mut players: Query<&mut Transform, (With<Player>, Without<Vehicle>)>,
    mut helis: Query<(Entity, &mut Transform, &mut Vehicle, &CarType, &mut Heli), Without<Player>>,
) {
    if *mode != PlayMode::Drive {
        return;
    }
    cam_dist.0 = 21.0; // dist = 21 in the heli branch (stealth.js:578)
    let Some(e) = cur.0 else { return };
    let Ok((_, mut t, mut v, ty, mut h)) = helis.get_mut(e) else {
        return;
    };
    let dt = time.delta_secs();
    input.jump = false;
    let (jx, jy) = (input.x.clamp(-1.0, 1.0), input.y.clamp(-1.0, 1.0));
    // Space rises, Shift/C descend (islands.js:93-95).
    let up = keys.pressed(KeyCode::Space);
    let dn = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) || keys.pressed(KeyCode::KeyC);
    let lift = if up { 14.0 } else { 0.0 } - if dn { 14.0 } else { 0.0 };
    h.vy += (lift - h.vy) * (dt * 3.0).min(1.0);
    v.heading -= jx * 1.4 * dt;
    v.v += jy * ty.acc * dt;
    v.v -= v.v * 0.7 * dt;
    v.v = v.v.clamp(-8.0, ty.max_v);
    let (s, k) = v.heading.sin_cos();
    let nx = t.translation.x + s * v.v * dt;
    let nz = t.translation.z + k * v.v * dt;
    // bh in islands.js:4-11 caps the collision height by zone type.
    let bh = |x: f32, z: f32| -> f32 {
        if x < -520.0 || z < -520.0 || x > WS + 520.0 || z > WS + 520.0 {
            999.0
        } else {
            match world.zone_at(x, z) {
                b't' => 150.0,
                b'm' => 32.0,
                b'i' => 24.0,
                b'h' => 10.0,
                _ => 12.0,
            }
        }
    };
    if h.y < bh(nx + s * 3.0, nz + k * 3.0) && world.blocked(nx + s * 3.0, nz + k * 3.0) {
        if v.v.abs() > 6.0 {
            rig.shake += 0.5;
        }
        v.v *= -0.3;
    } else {
        t.translation.x = nx;
        t.translation.z = nz;
    }
    h.y = (h.y + h.vy * dt).clamp(0.0, 175.0);
    // fl = wat ? 6 : gnd + 1.7 (islands.js:118); gnd() is the 0 stub in player.rs.
    let fl = if world.water(t.translation.x, t.translation.z) { 6.0 } else { 1.7 };
    if h.y < fl {
        h.y = fl;
        if h.vy < 0.0 {
            h.vy = 0.0;
        }
    }
    h.tp += (jy * 0.2 - h.tp) * (dt * 3.0).min(1.0);
    h.rl += (jx * 0.3 - h.rl) * (dt * 3.0).min(1.0);
    h.on = true;
    // P.x = c.x; P.z = c.z (islands.js:126-127).
    if let Ok(mut pt) = players.single_mut() {
        pt.translation.x = t.translation.x;
        pt.translation.z = t.translation.z;
    }
    // TODO: rotor animation and the spd HUD line.
}

/// syncVehicle in stealth.js:413-432: height, tilt, rotation and visibility of every car.
#[allow(clippy::too_many_arguments)]
fn sync_vehicle(
    game_time: Res<GameTime>,
    players: Query<&Transform, (With<Player>, Without<Vehicle>)>,
    mut cars: Query<(&mut Transform, &Vehicle, &CarType, &mut Visibility, Option<&Heli>), Without<Player>>,
) {
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let tm = game_time.elapsed;
    for (mut t, v, ty, mut vis, heli) in cars.iter_mut() {
        let (x, z) = (t.translation.x, t.translation.z);
        t.translation.y = match ty.kind {
            Kind::Heli => heli.map_or(0.0, |h| h.y),
            // Boat bob: -.12 + sin(tm*2 + x*.1)*.1 (stealth.js:415).
            Kind::Boat => -0.12 + (tm * 2.0 + x * 0.1).sin() * 0.1,
            // gnd() stub = 0; the skid pitch (c.sk) is not ported yet.
            _ => 0.0,
        };
        t.rotation = match ty.kind {
            // rotation.order YXZ, x = tp, z = rl for helis (stealth.js:418-420).
            Kind::Heli => {
                let (tp, rl) = heli.map_or((0.0, 0.0), |h| (h.tp, h.rl));
                Quat::from_euler(EulerRot::YXZ, v.heading, tp, rl)
            }
            // Boat sway: rotation.z = sin(tm*1.7 + z*.1)*.03 (stealth.js:428).
            Kind::Boat => Quat::from_euler(EulerRot::YXZ, v.heading, 0.0, (tm * 1.7 + z * 0.1).sin() * 0.03),
            _ => Quat::from_rotation_y(v.heading),
        };
        // g.visible = |x-px| + |z-pz| < 260 (stealth.js:431).
        *vis = if (x - px).abs() + (z - pz).abs() < 260.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// car-shooting.js gunStep wrapper: panicked traffic (dd) that has stopped parks
/// into the regular car list (v = 0, no AI).
fn dd_park_step(
    mut commands: Commands,
    q: Query<(Entity, &Vehicle, &Traffic), Without<Player>>,
) {
    for (e, v, t) in q.iter() {
        if t.dd && v.v.abs() < 0.25 && t.cs < 0.25 {
            commands.entity(e).remove::<Traffic>();
        }
    }
}

/// crT cooldown decrement (collisions.js:37, ticked each frame in gunStep).
fn crash_cd_step(time: Res<Time>, mut cd: ResMut<CrashCd>) {
    if cd.0 > 0.0 {
        cd.0 -= time.delta_secs();
    }
}
