#[derive(Default)]
struct PoliceCache {
    heli_mesh: Option<Handle<Mesh>>,
    heli_mat: Option<Handle<StandardMaterial>>,
    car_meshes: std::collections::HashMap<&'static str, Handle<Mesh>>,
    car_mats: std::collections::HashMap<u32, Handle<StandardMaterial>>,
}

thread_local! {
    static POLICE_CACHE: std::cell::RefCell<PoliceCache> = std::cell::RefCell::new(PoliceCache::default());
}

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::core::{CameraRig, LoopSet, Npc, PlayMode, Player, Vehicle};
use crate::health::{DamageQueue, Deaths};
use crate::npc::{hurt, Loot, Walker};
use crate::vehicles::{rp, CarType, CurrentCar, Rng, Traffic, CAR_TYPES};
use crate::nav::{clear_l, NavGrid};
use crate::world::WorldMap;

// Wanted level and squads ported from js/gameplay/police.js: WD, wlv, wCrime, wCop, wSeen, clearW,
// UT, COMP, spawnCop, fillW, the dmgP wrapper (police.js:441-447), the hurt wrapper
// (police.js:1233-1243) and the timers of copStep (police.js:1050-1140).
// TODO: spawnFoot, carCop, footCop, heliCop, cshoot, navPath, light bars, tank turret,
// INT.on, M1NOCOPS, gang and silent kills, traffic drivers (c.drv), HUD stars.

/// Witness radius used by wSeen by default.
const SEEN_R: f32 = 32.0;

/// WD in police.js.
#[derive(Resource, Default, Debug)]
pub struct Wanted {
    pub on: bool,
    pub pts: f32,
    pub cop: f32,
    pub esc: bool,
    pub chase: f32,
    pub hide: f32,
    pub s: u8,
    pub cd: f32,
    pub un: f32,
}

impl Wanted {
    /// wlv in police.js:373-378.
    pub fn level(&self) -> u8 {
        if !self.on {
            return 0;
        }
        let c = self.cop;
        if c >= 10.0 {
            5
        } else if c >= 4.0 {
            4
        } else if self.pts >= 10.0 {
            3
        } else if self.pts >= 4.0 || self.esc {
            2
        } else {
            1
        }
    }

    /// wCrime in police.js:379-397.
    pub fn crime(&mut self, p: f32) {
        if !self.on {
            self.on = true;
            self.pts = 0.0;
            self.cop = 0.0;
            self.esc = false;
            self.chase = 0.0;
            self.cd = 0.0;
            self.un = 0.0;
            info!("⭐ Тебя ищет полиция!");
        } else {
            self.pts += p;
        }
        self.hide = 0.0;
        self.un = 0.0;
    }

    /// wCop in police.js:398-402.
    pub fn cop_kill(&mut self, v: f32) {
        self.crime(0.0);
        self.cop += v;
        self.hide = 0.0;
    }

    /// State part of clearW in police.js:419-440; fill_squads despawns the cop entities.
    pub fn clear(&mut self, msg: Option<&str>) {
        self.on = false;
        self.pts = 0.0;
        self.cop = 0.0;
        self.esc = false;
        self.chase = 0.0;
        self.hide = 0.0;
        self.s = 0;
        if let Some(m) = msg {
            info!("{}", m);
        }
    }
}

/// Police unit kinds: the keys of UT plus the helicopter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Police,
    Swat,
    Army,
    Tank,
    Heli,
}

impl Unit {
    /// Key into CAR_TYPES.
    fn key(self) -> &'static str {
        match self {
            Unit::Police => "police",
            Unit::Swat => "swat",
            Unit::Army => "army",
            Unit::Tank => "tank",
            Unit::Heli => "heli",
        }
    }

    /// UT in police.js:327-344: car hp and number of officers inside.
    fn hp_oc(self) -> (f32, u32) {
        match self {
            Unit::Police => (6.0, 2),
            Unit::Swat | Unit::Army => (10.0, 2),
            Unit::Tank => (40.0, 1),
            Unit::Heli => (0.0, 0),
        }
    }
}

/// COMP in police.js:345-361, in the key order of the JS objects.
const COMP: [&[(Unit, usize)]; 6] = [
    &[],
    &[(Unit::Police, 2)],
    &[(Unit::Police, 4)],
    &[(Unit::Police, 4), (Unit::Heli, 1)],
    &[(Unit::Police, 2), (Unit::Swat, 3), (Unit::Heli, 1)],
    &[(Unit::Swat, 2), (Unit::Army, 3), (Unit::Tank, 1), (Unit::Heli, 1)],
];

/// Entry of COPS in police.js:505-520. No Vehicle component, so the player cannot enter it.
#[derive(Component, Debug)]
pub struct Cop {
    pub unit: Unit,
    pub hp: f32,
    pub oc: u32,
    pub stop: bool,
    pub cd: f32,
    pub dead: f32,
    pub v: f32,
    pub h: f32,
    /// Line-of-sight recheck timer and result (c.lt, c.los).
    pub lt: f32,
    pub los: bool,
    /// Road path from navPath, next waypoint index and repath timer (c.pth, c.pi, c.rp).
    pub pth: Vec<(f32, f32)>,
    pub pi: usize,
    pub rp: f32,
    /// Reverse timer and stuck timer (c.rev, c.stk).
    pub rev: f32,
    pub stk: f32,
}

/// Entry of HELIS in police.js:460-468.
#[derive(Component, Debug)]
pub struct Heli {
    pub ang: f32,
    pub cd: f32,
}

/// Foot officer from spawnFoot in police.js:522-559 (the copf NPC fields). The entity also carries
/// Npc and Walker so weapons can hurt it; npc_step skips it.
#[derive(Component, Debug)]
pub struct FootCop {
    /// The cop car this officer left (n.car).
    pub car: Entity,
    /// Unit kind of the car (n.sw).
    pub sw: Unit,
    pub cd: f32,
    /// Line-of-sight recheck timer and result (n.lt, n.los).
    pub lt: f32,
    pub los: bool,
    /// Road path from navPath, next waypoint index and repath timer (n.pth, n.pi, n.rp).
    pub pth: Vec<(f32, f32)>,
    pub pi: usize,
    pub rp: f32,
    /// Whether the officer moved this frame (n.mv).
    pub mv: bool,
}

#[derive(Resource)]
struct PoliceRng(Rng);

/// canSee in police.js:363-372: within r and no building on 6 sample points.
pub fn can_see(world: &WorldMap, x: f32, z: f32, px: f32, pz: f32, r: f32) -> bool {
    if (x - px).hypot(z - pz) > r {
        return false;
    }
    let (dx, dz) = (px - x, pz - z);
    for k in 1..7 {
        let f = k as f32 / 7.0;
        if world.blocked(x + dx * f, z + dz * f) {
            return false;
        }
    }
    true
}

pub struct PolicePlugin;

impl Plugin for PolicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wanted>()
            .insert_resource(PoliceRng(Rng(0x5bd1_e995)))
            .add_systems(Startup, spawn_stars_hud)
            .add_systems(Update, stars_hud.in_set(LoopSet::Simulation).after(foot_cop_deaths))
            .add_systems(
                Update,
                (clear_on_death, witness_crimes, wanted_step, fill_squads, cop_car_step, heli_step, foot_cop_step, car_fire, foot_cop_deaths)
                    .chain()
                    .in_set(LoopSet::Simulation),
            );
    }
}

/// dmgP wrapper: the wanted level is cleared when the player dies.
fn clear_on_death(deaths: Res<Deaths>, mut last: Local<u32>, mut wanted: ResMut<Wanted>) {
    if deaths.0 != *last {
        *last = deaths.0;
        if wanted.on {
            wanted.clear(Some("Розыск снят"));
        }
    }
}

/// hurt wrapper: a fresh NPC death seen by a witness (wSeen) is a crime (wCrime(1)).
fn witness_crimes(
    world: Res<WorldMap>,
    mut wanted: ResMut<Wanted>,
    mut dead_seen: Local<Vec<Entity>>,
    players: Query<&Transform, With<Player>>,
    // Foot cops are neither witnesses nor ordinary victims (wSeen skips copf; their death is wCop).
    npcs: Query<(Entity, &Transform, &Walker), (With<Npc>, Without<FootCop>)>,
    traffic: Query<(&Transform, &Traffic)>,
) {
    dead_seen.retain(|e| npcs.get(*e).map_or(false, |(_, _, n)| n.dead > 0.0));
    let mut fresh = 0u32;
    for (e, _, n) in npcs.iter() {
        if n.dead > 0.0 && !dead_seen.contains(&e) {
            dead_seen.push(e);
            fresh += 1;
        }
    }
    if fresh == 0 {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    // wSeen in police.js:403-418.
    let seen = npcs
        .iter()
        .any(|(_, t, n)| n.dead <= 0.0 && can_see(&world, t.translation.x, t.translation.z, px, pz, SEEN_R))
        || traffic
            .iter()
            .any(|(t, q)| !q.dd && can_see(&world, t.translation.x, t.translation.z, px, pz, SEEN_R));
    if seen {
        for _ in 0..fresh {
            wanted.crime(1.0);
        }
    }
}

/// Level update, chase/esc, unseen and hide timers of copStep in police.js:1050-1135.
fn wanted_step(
    time: Res<Time>,
    world: Res<WorldMap>,
    mut wanted: ResMut<Wanted>,
    players: Query<&Transform, With<Player>>,
    cops: Query<(&Transform, &Cop)>,
    helis: Query<&Transform, With<Heli>>,
    foot: Query<(&Transform, &Walker), With<FootCop>>,
) {
    if !wanted.on {
        return;
    }
    let s = wanted.level();
    if s != wanted.s {
        if s > wanted.s {
            info!("{} Розыск {}/5", "★".repeat(s as usize), s);
        }
        wanted.s = s;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let dt = time.delta_secs();

    let mut md = 1e9f32;
    for (t, c) in cops.iter() {
        if c.oc > 0 {
            md = md.min((t.translation.x - px).hypot(t.translation.z - pz));
        }
    }
    for t in helis.iter() {
        md = md.min((t.translation.x - px).hypot(t.translation.z - pz));
    }
    // Living foot cops, police.js:1073-1080.
    for (t, w) in foot.iter() {
        if w.dead <= 0.0 {
            md = md.min((t.translation.x - px).hypot(t.translation.z - pz));
        }
    }
    if md < 150.0 && wanted.s == 1 && !wanted.esc {
        wanted.chase += dt;
        if wanted.chase > 25.0 {
            wanted.esc = true;
        }
    }

    let seen = cops
        .iter()
        .any(|(t, c)| c.oc > 0 && can_see(&world, t.translation.x, t.translation.z, px, pz, 65.0))
        || foot
            .iter()
            .any(|(t, w)| w.dead <= 0.0 && can_see(&world, t.translation.x, t.translation.z, px, pz, 65.0))
        || helis.iter().any(|t| (t.translation.x - px).hypot(t.translation.z - pz) < 70.0);
    if seen {
        wanted.un = 0.0;
    } else {
        wanted.un += dt;
        if wanted.un > 30.0 {
            wanted.un = 0.0;
            wanted.clear(Some("Розыск снят — тебя потеряли из виду"));
            return;
        }
    }

    if md < 1e8 {
        if md > 130.0 {
            wanted.hide += dt;
        } else {
            wanted.hide = 0.0;
        }
        if wanted.hide > 20.0 {
            wanted.clear(Some("Розыск снят — ты оторвался"));
        }
    }
}

/// fillW every 1.5 s (police.js:1011-1032, 1136-1140); despawns all units once the wanted level is cleared.
fn fill_squads(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
    world: Res<WorldMap>,
    mut wanted: ResMut<Wanted>,
    mut rng: ResMut<PoliceRng>,
    players: Query<&Transform, With<Player>>,
    cops: Query<(Entity, &Cop)>,
    helis: Query<Entity, With<Heli>>,
    foot: Query<Entity, With<FootCop>>,
) {
    if !wanted.on {
        for (e, _) in cops.iter() {
            commands.entity(e).despawn();
        }
        // clearW also removes the copf NPCs (police.js:433-437).
        for e in foot.iter() {
            commands.entity(e).despawn();
        }
        for e in helis.iter() {
            commands.entity(e).despawn();
        }
        return;
    }
    wanted.cd -= time.delta_secs();
    if wanted.cd > 0.0 {
        return;
    }
    wanted.cd = 1.5;
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let comp = COMP[(wanted.s as usize).min(COMP.len() - 1)];
    for &(unit, want) in comp {
        let have = if unit == Unit::Heli {
            helis.iter().count()
        } else {
            cops.iter().filter(|(_, c)| c.unit == unit && c.oc > 0).count()
        };
        if have < want {
            spawn_unit(&mut commands, &mut meshes, &mut materials, &world, &mut rng.0, unit, px, pz);
            wanted.cd = 0.5;
            return;
        }
    }
}

/// spawnCop in police.js:455-521 (no light bars or tank turret yet).
fn spawn_unit(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world: &WorldMap,
    rng: &mut Rng,
    unit: Unit,
    px: f32,
    pz: f32,
) {
    if unit == Unit::Heli {
        let a = rng.range(0.0, TAU);
        let (x, z) = (px + a.cos() * 120.0, pz + a.sin() * 120.0);
        let ang = rng.range(0.0, TAU);
        let (mesh, material) = POLICE_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            let mesh = c.heli_mesh.get_or_insert_with(|| meshes.add(Cuboid::new(2.4, 1.8, 6.0))).clone();
            let mat = c.heli_mat.get_or_insert_with(|| materials.add(Color::srgb_u8(0x22, 0x22, 0x2a))).clone();
            (mesh, mat)
        });
        commands
            .spawn((Heli { ang, cd: 2.0 }, Transform::from_xyz(x, 24.0, z), Visibility::default()))
            .with_children(|c| {
                c.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
            });
        return;
    }
    let mut q = (0.0f32, 0.0f32, 0.0f32);
    let mut d = 0.0f32;
    for _ in 0..80 {
        q = rp(world, rng);
        d = (q.0 - px).hypot(q.1 - pz);
        if (85.0..=170.0).contains(&d) {
            break;
        }
    }
    if d < 60.0 {
        return;
    }
    let Some(&(_, name, color, max_v, acc, w, l, hgt, cab, kind)) = CAR_TYPES.iter().find(|c| c.0 == unit.key()) else {
        return;
    };
    let (hp, oc) = unit.hp_oc();
    let cd = rng.range(0.5, 1.5);
    let (mesh, material) = POLICE_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let mesh = c.car_meshes.entry(unit.key()).or_insert_with(|| meshes.add(Cuboid::new(w, hgt, l))).clone();
        let mat = c.car_mats.entry(color).or_insert_with(|| {
            materials.add(Color::srgb_u8((color >> 16) as u8, (color >> 8) as u8, color as u8))
        }).clone();
        (mesh, mat)
    });
    commands
        .spawn((
            Cop {
                unit,
                hp,
                oc,
                stop: false,
                cd,
                dead: 0.0,
                v: 0.0,
                h: q.2,
                lt: 0.0,
                los: false,
                pth: Vec::new(),
                pi: 0,
                rp: 0.0,
                rev: 0.0,
                stk: 0.0,
            },
            CarType { name, max_v, acc, w, l, h: hgt, cab, kind },
            Transform::from_xyz(q.0, 0.0, q.1).with_rotation(Quat::from_rotation_y(q.2)),
            Visibility::default(),
        ))
        .with_children(|c| {
            c.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::from_xyz(0.0, 0.35 + hgt * 0.5, 0.0)));
        });
}

/// STEER_OFFS in police.js:362.
const STEER_OFFS: [f32; 8] = [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 3.0];

/// cshoot in police.js:448-454 (no beam; the BV damage scale is not ported yet, taken as 1).
fn cshoot(rng: &mut Rng, queue: &mut DamageQueue, dm: f32, pr: f32) {
    if rng.next() < pr {
        queue.0.push((dm.round(), None));
    }
}

/// spawnFoot in police.js:522-559 (a capsule instead of mkHumanX; no limb animation yet).
#[allow(clippy::too_many_arguments)]
fn spawn_foot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    rng: &mut Rng,
    car: Entity,
    unit: Unit,
    cx: f32,
    cz: f32,
    h: f32,
    i: u32,
) {
    let col: u32 = match unit {
        Unit::Police => 0x2a3f8a,
        Unit::Swat => 0x15151a,
        _ => 0x56662e,
    };
    let sg = if i > 0 { -1.0 } else { 1.0 };
    let (x, z) = (cx + h.cos() * 2.5 * sg, cz - h.sin() * 2.5 * sg);
    let walker = Walker { sp: 4.5, hp: if unit == Unit::Police { 3.0 } else { 6.0 }, ..default() };
    let cd = rng.range(0.3, 1.0);
    // mkCop in characters: mkHumanX with the uniform colour and a cap.
    let look = crate::human::HumanLook {
        shirt: col,
        pants: 0x22283a,
        skin: crate::human::skin_at(x, z),
        hair: 0x111111,
        hat: Some(0x22283a),
        shoes: 0x111114,
        watch: false,
    };
    let root = commands
        .spawn((
            Npc,
            walker,
            FootCop { car, sw: unit, cd, lt: 0.0, los: false, pth: Vec::new(), pi: 0, rp: 0.0, mv: false },
            Transform::from_xyz(x, 0.0, z),
            Visibility::default(),
        ))
        .id();
    crate::human::spawn_human(commands, meshes, materials, root, &look);
}

/// carCop in police.js:772-892 plus the dead and far-away despawn of copStep (police.js:1142-1161).
/// TODO: light bars, tank turret.
#[allow(clippy::too_many_arguments)]
fn cop_car_step(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
    world: Res<WorldMap>,
    nav: Option<Res<NavGrid>>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    wanted: Res<Wanted>,
    mut rng: ResMut<PoliceRng>,
    mut queue: ResMut<DamageQueue>,
    mut rig: ResMut<CameraRig>,
    players: Query<&Transform, (With<Player>, Without<Cop>)>,
    mut cars: Query<&mut Vehicle>,
    mut cops: Query<(Entity, &mut Transform, &mut Cop, &CarType)>,
) {
    if !wanted.on {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let dt = time.delta_secs();
    let dr = *mode == PlayMode::Drive && cur.0.is_some();
    let pv = cur.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |v| v.v.abs());

    for (e, mut t, mut c, ty) in cops.iter_mut() {
        if c.oc > 0 {
            let (cx, cz) = (t.translation.x, t.translation.z);
            let d = (px - cx).hypot(pz - cz);
            // Without foot cops the car resumes the chase once the player drives again.
            if c.stop && dr {
                c.stop = false;
            }
            if c.stop {
                c.v = 0.0;
            } else if !dr && d < 26.0 && c.unit != Unit::Tank {
                c.stop = true;
                c.v = 0.0;
                // c.out.push(spawnFoot(c, i)) for each officer, police.js:780-786.
                for i in 0..c.oc {
                    spawn_foot(&mut commands, &mut meshes, &mut materials, &mut rng.0, e, c.unit, cx, cz, c.h, i);
                }
            } else if c.rev > 0.0 {
                // Back up when stuck, police.js:787-797.
                c.rev -= dt;
                c.v = -6.0;
                let (s, k) = c.h.sin_cos();
                let (bx, bz) = (cx + s * c.v * dt, cz + k * c.v * dt);
                if !world.blocked(bx, bz) {
                    t.translation.x = bx;
                    t.translation.z = bz;
                }
            } else {
                // Target: the player in sight and close, otherwise the next navPath waypoint (police.js:798-826).
                let (mut tx, mut tz) = (px, pz);
                let mut hold = false;
                c.lt -= dt;
                if c.lt <= 0.0 {
                    c.lt = 0.2;
                    c.los = d < 400.0 && clear_l(&world, cx, cz, px, pz, 1.6);
                }
                if c.los && d < 34.0 {
                    c.pth.clear();
                    c.pi = 0;
                    c.rp = 0.0;
                } else {
                    c.rp -= dt;
                    if c.rp <= 0.0 {
                        let h = c.h;
                        c.pth = nav.as_ref().map_or_else(Vec::new, |g| g.nav_path(cx, cz, h, px, pz));
                        c.pi = 0;
                        c.rp = 0.9 + rng.0.next() * 0.5;
                    }
                    let mut pi = c.pi;
                    while pi < c.pth.len() && (c.pth[pi].0 - cx).hypot(c.pth[pi].1 - cz) < 9.0 {
                        pi += 1;
                    }
                    c.pi = pi;
                    if pi < c.pth.len() {
                        tx = c.pth[pi].0;
                        tz = c.pth[pi].1;
                    } else if !c.los {
                        hold = true;
                    }
                }
                let (dx, dz) = (tx - cx, tz - cz);
                let want = dx.atan2(dz);
                let mut best = c.h + 1.2;
                for off in STEER_OFFS {
                    let a = want + off;
                    let (sx, sz) = a.sin_cos();
                    if !world.blocked(cx + sx * 7.0, cz + sz * 7.0) && !world.blocked(cx + sx * 3.5, cz + sz * 3.5) {
                        best = a;
                        break;
                    }
                }
                let da = (best - c.h).sin().atan2((best - c.h).cos());
                let an = da.abs();
                c.h += da.clamp(-2.4 * dt, 2.4 * dt);
                let mut tv = if hold {
                    0.0
                } else if d > 25.0 {
                    ty.max_v * 0.8
                } else if dr {
                    (pv * 0.9).max(5.0)
                } else {
                    4.0
                };
                // Slow down for sharp turns on the route, police.js:847-848.
                if !hold && c.pi < c.pth.len() && an > 0.5 && dx.hypot(dz) < 30.0 {
                    tv = tv.min(if an > 1.1 { 5.0 } else { 9.0 });
                }
                c.v += (tv - c.v).clamp(-22.0 * dt, ty.acc * 0.7 * dt);
                let (s, k) = c.h.sin_cos();
                let (nx, nz) = (cx + s * c.v * dt, cz + k * c.v * dt);
                if !world.blocked(nx, nz) {
                    t.translation.x = nx;
                    t.translation.z = nz;
                } else {
                    c.v *= 0.3;
                }
                // Stuck for 2 s: back up for 1.2 s and repath, police.js:857-865.
                if !hold && d > 10.0 && c.v.abs() < 1.2 {
                    c.stk += dt;
                    if c.stk > 2.0 {
                        c.stk = 0.0;
                        c.rev = 1.2;
                        c.rp = 0.0;
                    }
                } else {
                    c.stk = 0.0;
                }
                if dr && d < 4.4 {
                    let kk = (4.4 - d) / 4.4;
                    let inv = 1.0 / if d > 0.0 { d } else { 1.0 };
                    let qx = t.translation.x + (cx - px) * inv * kk * 30.0 * dt;
                    let qz = t.translation.z + (cz - pz) * inv * kk * 30.0 * dt;
                    if !world.blocked(qx, qz) {
                        t.translation.x = qx;
                        t.translation.z = qz;
                    }
                    if let Some(mut pc) = cur.0.and_then(|ce| cars.get_mut(ce).ok()) {
                        pc.v *= 1.0 - 0.02 * kk;
                    }
                    rig.shake += 0.05;
                }
                let range = if c.unit == Unit::Tank { 70.0 } else { 32.0 };
                if dr && wanted.s >= 2 && d < range {
                    c.cd -= dt;
                    if c.cd <= 0.0 {
                        if c.unit == Unit::Tank {
                            c.cd = 2.6;
                            cshoot(&mut rng.0, &mut queue, 12.0, 0.65);
                        } else {
                            c.cd = rng.0.range(1.0, 1.7);
                            cshoot(&mut rng.0, &mut queue, 3.0, 0.4);
                        }
                    }
                }
            }
        }
        if c.dead > 0.0 {
            c.dead -= dt;
            if c.dead <= 0.0 {
                commands.entity(e).despawn();
                continue;
            }
        }
        if c.oc > 0 && (t.translation.x - px).hypot(t.translation.z - pz) > 300.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.rotation = Quat::from_rotation_y(c.h);
    }
}

/// footCop in police.js:893-981 (no limb animation; INT.on is not ported).
/// TODO: clearW should also despawn foot cops; count them for md/seen in wanted_step.
#[allow(clippy::too_many_arguments)]
fn foot_cop_step(
    mut commands: Commands,
    time: Res<Time>,
    world: Res<WorldMap>,
    nav: Option<Res<NavGrid>>,
    mode: Res<PlayMode>,
    wanted: Res<Wanted>,
    mut rng: ResMut<PoliceRng>,
    mut queue: ResMut<DamageQueue>,
    players: Query<&Transform, (With<Player>, Without<FootCop>)>,
    cops: Query<&Transform, (With<Cop>, Without<FootCop>)>,
    mut foot: Query<(Entity, &mut Transform, &mut FootCop, &mut Walker)>,
) {
    if !wanted.on {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let dt = time.delta_secs();
    let drive = *mode == PlayMode::Drive;
    for (e, mut t, mut n, mut w) in foot.iter_mut() {
        if w.dead > 0.0 {
            continue;
        }
        let (nx0, nz0) = (t.translation.x, t.translation.z);
        let (mut tx, mut tz) = (px, pz);
        let mut go = true;
        let mut los = true;
        let dp = (px - nx0).hypot(pz - nz0);
        if drive {
            // Walk back to the car and get in (police.js:904-918).
            let Ok(ct) = cops.get(n.car) else {
                commands.entity(e).despawn();
                continue;
            };
            tx = ct.translation.x;
            tz = ct.translation.z;
            if (tx - nx0).hypot(tz - nz0) < 3.0 {
                commands.entity(e).despawn();
                continue;
            }
        } else {
            n.lt -= dt;
            if n.lt <= 0.0 {
                n.lt = 0.25;
                n.los = clear_l(&world, nx0, nz0, px, pz, 0.0);
            }
            los = n.los;
            if dp < 14.0 && los {
                go = false;
            }
            let aim = dp < 45.0 && los;
            n.cd -= dt;
            if aim && n.cd <= 0.0 {
                let police = n.sw == Unit::Police;
                n.cd = if police { rng.0.range(0.8, 1.4) } else { rng.0.range(0.45, 0.9) };
                cshoot(&mut rng.0, &mut queue, if police { 5.0 } else { 8.0 }, 0.4);
            }
            if !los && dp > 3.0 {
                n.rp -= dt;
                if n.rp <= 0.0 {
                    let hd = w.hd;
                    n.pth = nav.as_ref().map_or_else(Vec::new, |g| g.nav_path(nx0, nz0, hd, px, pz));
                    n.pi = 0;
                    n.rp = 1.1;
                }
                let mut pi = n.pi;
                while pi < n.pth.len() && (n.pth[pi].0 - nx0).hypot(n.pth[pi].1 - nz0) < 3.0 {
                    pi += 1;
                }
                n.pi = pi;
                if pi < n.pth.len() {
                    tx = n.pth[pi].0;
                    tz = n.pth[pi].1;
                }
            }
        }
        let (dx, dz) = (tx - nx0, tz - nz0);
        let dl = {
            let l = dx.hypot(dz);
            if l > 0.0 { l } else { 1.0 }
        };
        w.hd = if drive || !los { dx.atan2(dz) } else { (px - nx0).atan2(pz - nz0) };
        n.mv = go && dl > 1.0;
        if n.mv {
            let base = if drive { 7.0 } else if n.sw == Unit::Police { 4.6 } else { 5.2 };
            let sp = base * dt / dl;
            let (nx, nz) = (nx0 + dx * sp, nz0 + dz * sp);
            if !world.blocked(nx, t.translation.z) {
                t.translation.x = nx;
            }
            if !world.blocked(t.translation.x, nz) {
                t.translation.z = nz;
            }
        }
        t.translation.y = 0.0;
        t.rotation = Quat::from_rotation_y(w.hd);
        w.ph += dt * if n.mv { 9.0 } else { 0.0 };
    }
}

/// Foot cop death: wCop from the hurt wrapper (police.js:1233-1243) and removal in copStep
/// (police.js:1033-1049). npc_step skips foot cops, so their death timer runs here.
/// TODO: loot (n.loot, n.lt), silent kills (n.sil), mission marks (n.mark).
fn foot_cop_deaths(
    mut commands: Commands,
    time: Res<Time>,
    mut wanted: ResMut<Wanted>,
    mut counted: Local<Vec<Entity>>,
    mut rng: ResMut<PoliceRng>,
    mut cops: Query<&mut Cop>,
    mut foot: Query<(Entity, &mut Transform, &FootCop, &mut Walker)>,
) {
    let dt = time.delta_secs();
    counted.retain(|e| foot.contains(*e));
    // Cars that still have a living officer outside (c.out not empty).
    let alive: Vec<Entity> = foot.iter().filter(|(_, _, _, w)| w.dead <= 0.0).map(|(_, _, n, _)| n.car).collect();
    for (e, mut t, n, mut w) in foot.iter_mut() {
        if w.dead <= 0.0 {
            continue;
        }
        if !counted.contains(&e) {
            counted.push(e);
            wanted.cop_kill(if n.sw == Unit::Police { 1.0 } else { 2.0 });
            // Loot of a 'hard' corpse (copf), sound-ammo.js:1914-1922.
            if w.loot.is_none() {
                let c = (30.0 + rng.0.next() * 60.0).round() as u32;
                let a = rng.0.next() < 0.85;
                w.loot = Some(Loot { c, a });
                w.lt = 30.0;
            }
        }
        // health.js:112-116: the corpse stays down while its loot lasts.
        let looted = w.loot.is_some() && w.lt > 0.0;
        if looted {
            w.lt -= dt;
            w.dead = (w.dead - dt).max(0.02);
        } else {
            w.dead -= dt;
        }
        let f = ((3.0 - w.dead) * 4.0).min(1.0);
        t.rotation = Quat::from_euler(EulerRot::YXZ, w.hd, -FRAC_PI_2 * f, 0.0);
        t.translation.y = 0.15 * f;
        // police.js:1036: removed only once no loot is left on it.
        if w.dead < 0.45 && !(w.loot.is_some() && w.lt > 0.0) {
            commands.entity(e).despawn();
            if let Ok(mut c) = cops.get_mut(n.car) {
                c.oc = c.oc.saturating_sub(1);
                if c.oc == 0 {
                    c.dead = 12.0;
                } else if !alive.contains(&n.car) {
                    c.stop = false;
                }
            }
        }
    }
}

/// carFire in police.js:1176-1227: shooting from the driver's seat at the nearest NPC or cop car
/// within 50 m (no beam or sparks yet; INT.on is not ported).
#[allow(clippy::too_many_arguments)]
fn car_fire(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    mut wanted: ResMut<Wanted>,
    mut fcd: Local<f32>,
    cars: Query<&Transform, (With<Vehicle>, Without<Cop>, Without<Npc>)>,
    mut cops: Query<(Entity, &Transform, &mut Cop), Without<Npc>>,
    mut npcs: Query<(Entity, &Transform, &mut Walker, Option<&FootCop>), With<Npc>>,
) {
    *fcd -= time.delta_secs();
    if !keys.pressed(KeyCode::KeyF) || *mode != PlayMode::Drive || *fcd > 0.0 {
        return;
    }
    let Some(ce) = cur.0 else {
        return;
    };
    let Ok(ct) = cars.get(ce) else {
        return;
    };
    let (cx, cz) = (ct.translation.x, ct.translation.z);
    // (entity, is cop car)
    let mut best: Option<(Entity, bool)> = None;
    let mut bd = 50.0f32;
    for (e, t, w, _) in npcs.iter() {
        if w.dead > 0.0 {
            continue;
        }
        let d = (t.translation.x - cx).hypot(t.translation.z - cz);
        if d < bd {
            bd = d;
            best = Some((e, false));
        }
    }
    for (e, t, c) in cops.iter() {
        if c.oc == 0 {
            continue;
        }
        let d = (t.translation.x - cx).hypot(t.translation.z - cz);
        if d < bd {
            bd = d;
            best = Some((e, true));
        }
    }
    let Some((b, car)) = best else {
        return;
    };
    *fcd = 0.3;
    if !car {
        if let Ok((_, _, mut w, _)) = npcs.get_mut(b) {
            hurt(&mut w, 3.0);
        }
        return;
    }
    let Ok((_, _, mut c)) = cops.get_mut(b) else {
        return;
    };
    c.hp -= 2.0;
    if c.hp <= 0.0 && c.oc > 0 {
        c.oc = 0;
        c.dead = 12.0;
        c.stop = true;
        c.v = 0.0;
        // hurt(b.out[i], 99) for the officers that left this car.
        for (_, _, mut w, f) in npcs.iter_mut() {
            if f.is_some_and(|f| f.car == b) {
                hurt(&mut w, 99.0);
            }
        }
        wanted.cop_kill(1.0);
    }
}

/// Wanted-stars HUD text (wl in police.js:25).
#[derive(Component)]
struct StarsHud;

/// emoji-icon-font.ttf (MIT, see game/fonts): Bevy's default FiraMono subset has no ★/☆ glyphs.
const STAR_FONT: &[u8] = include_bytes!("../fonts/emoji-icon-font.ttf");

/// Builds wl: ★/☆ text centred at the top, 6 px down, 22 px, colour #ffd84a (no text shadow or letter spacing yet).
fn spawn_stars_hud(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = fonts.add(Font::from_bytes(STAR_FONT.to_vec()));
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(6.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                StarsHud,
                Text::new("☆☆☆☆☆"),
                TextFont {
                    font: bevy::text::FontSource::Handle(font),
                    font_size: bevy::text::FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgba_u8(0xff, 0xd8, 0x4a, 71)),
            ));
        });
}

/// police.js:1249-1253: '★'.repeat(s) + '☆'.repeat(5 - s), opacity 1 when wanted and 0.28 otherwise.
fn stars_hud(
    wanted: Res<Wanted>,
    mut last: Local<Option<u8>>,
    mut hud: Query<(&mut Text, &mut TextColor), With<StarsHud>>,
) {
    let s = if wanted.on { wanted.level() } else { 0 };
    if *last == Some(s) {
        return;
    }
    *last = Some(s);
    let op: f32 = if s > 0 { 1.0 } else { 0.28 };
    for (mut text, mut color) in hud.iter_mut() {
        text.0 = "★".repeat(s as usize) + &"☆".repeat(5 - s as usize);
        color.0 = Color::srgba_u8(0xff, 0xd8, 0x4a, (op * 255.0) as u8);
    }
}

/// heliCop in police.js:982-1010 (no rotor animation or beam).
fn heli_step(
    time: Res<Time>,
    wanted: Res<Wanted>,
    mut rng: ResMut<PoliceRng>,
    mut queue: ResMut<DamageQueue>,
    players: Query<&Transform, (With<Player>, Without<Heli>)>,
    mut helis: Query<(&mut Transform, &mut Heli)>,
) {
    if !wanted.on {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    let dt = time.delta_secs();
    for (mut t, mut h) in helis.iter_mut() {
        h.ang += dt * 0.45;
        let tx = px + h.ang.cos() * 14.0;
        let tz = pz + h.ang.sin() * 14.0;
        let (dx, dz) = (tx - t.translation.x, tz - t.translation.z);
        let d = dx.hypot(dz);
        let sp = (d * 1.2).min(34.0);
        if d > 0.5 {
            let k = sp * dt / d;
            t.translation.x += dx * k;
            t.translation.z += dz * k;
        }
        let dp = (px - t.translation.x).hypot(pz - t.translation.z);
        t.translation.y = 24.0;
        t.rotation = Quat::from_rotation_y((px - t.translation.x).atan2(pz - t.translation.z));
        h.cd -= dt;
        if dp < 60.0 && h.cd <= 0.0 {
            h.cd = rng.0.range(1.0, 1.8);
            cshoot(&mut rng.0, &mut queue, 4.0, 0.4);
        }
    }
}
