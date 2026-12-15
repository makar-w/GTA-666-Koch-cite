use bevy::prelude::*;

use crate::core::Player;
use crate::human_mesh::{human_material, Bld, Shapes};

// Player model ported from mkHero (js/world/house-details.js:66-82), which calls mkHumanX
// (js/characters/human-detailed.js:306-725) with role 'civ', st 1, lg 0, hs 0, uni 1, bag 1, rig 1
// and the CUR colours (house-details.js:35-38). The player is PR = mkHero(0) in js/combat/stealth.js:41.
// As in HBld, every rig part (U body, shoulder, elbow, hip, knee, foot) is one merged mesh with
// vertex colours and all parts share one material: 11 draw calls for the whole hero.
// TODO: NPC/cop variants (role, st, lg, hs, beard, glasses) through the same builder.

/// SK[0] in human.js.
const SKIN: u32 = 0xf1c9a5;
const HAIR: u32 = 0x141416;
const EYE: u32 = 0x2a1a12;
/// CUR.s and CUR.p in house-details.js.
const SHIRT: u32 = 0x15161d;
const PANTS: u32 = 0x1a1b20;
const SHOE: u32 = 0x111113;
const HAT: u32 = 0x15151a;
const WH: u32 = 0xf2f2f2;
const DK: u32 = 0x25272c;
const GLD: u32 = 0xd2b24a;

/// HQK for rigged humans in mkHumanX.
const HQK_RIG: f32 = 2.6;

/// Pivots of the rig (g.Rt, g.U, g.a, g.e, g.l, g.k, g.f in mkHumanX), for limb animation.
#[allow(dead_code)]
#[derive(Component)]
pub struct HumanRig {
    pub rt: Entity,
    pub u: Entity,
    pub arms: [Entity; 2],
    pub elbows: [Entity; 2],
    pub hips: [Entity; 2],
    pub knees: [Entity; 2],
    pub feet: [Entity; 2],
}

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

fn hex(v: [f32; 3]) -> u32 {
    let q = |x: f32| x.round().clamp(0.0, 255.0) as u32;
    (q(v[0]) << 16) | (q(v[1]) << 8) | q(v[2])
}

/// Color.multiplyScalar.
fn mul(c: u32, k: f32) -> u32 {
    let v = rgb(c);
    hex([v[0] * k, v[1] * k, v[2] * k])
}

/// Color.lerp.
fn lerp(c: u32, d: u32, t: f32) -> u32 {
    let (a, b) = (rgb(c), rgb(d));
    hex([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

const Z: Vec3 = Vec3::ZERO;
const O: Vec3 = Vec3::ONE;

fn pivot(commands: &mut Commands, parent: Entity, x: f32, y: f32, z: f32) -> Entity {
    commands.spawn((Transform::from_xyz(x, y, z), Visibility::default(), ChildOf(parent))).id()
}

/// HBld.mesh + parent.add: one merged mesh under the given pivot.
fn attach(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    parent: Entity,
    b: Bld,
) {
    if b.is_empty() {
        return;
    }
    commands.spawn((
        Mesh3d(meshes.add(b.into_mesh(true))),
        MeshMaterial3d(mat.clone()),
        Transform::default(),
        ChildOf(parent),
    ));
}

/// mkHero(0): builds the player model under root (feet at the root origin, facing +z).
pub fn spawn_hero(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    root: Entity,
) {
    let mut g = Shapes::new(HQK_RIG);
    let mat = human_material(materials);
    let (sk, sh, pn, hr, hat, eye) = (SKIN, SHIRT, PANTS, HAIR, HAT, EYE);
    let shd = mul(sh, 0.7);
    let pnd = mul(pn, 0.7);
    let pn14 = mul(pn, 1.4);
    let lipc = lerp(sk, 0xb03a3a, 0.4);
    let (wc, ws, ti) = (0xf4f4f6, 0xdcdce2, 0x0b0b0f);
    // st 1 -> sl 2 (long sleeves); not cop/mil -> no boots, hand colour = skin.
    let hc = sk;

    let rt = pivot(commands, root, 0.0, 0.0, 0.0);
    let u = pivot(commands, rt, 0.0, 0.0, 0.0);

    // B: human-detailed.js:352-589 for the hero options.
    let mut b = Bld::default();
    b.add(g.q(0.31, 0.3, 0.3, 16), pn, v(0.0, 0.9, 0.0), Z, v(1.0, 1.0, 0.64));
    b.add(g.q(0.322, 0.322, 0.06, 16), 0x4a3220, v(0.0, 1.01, 0.0), Z, v(1.0, 1.0, 0.64));
    b.add(g.rb(0.07, 0.05, 0.02), GLD, v(0.0, 1.01, 0.215), Z, O);
    b.add(g.tor(), sh, v(0.0, 1.35, 0.0), Z, v(1.0, 1.0, 0.62));
    // Uniform shirt, collar and tie (o.uni).
    b.add(g.q(0.105, 0.12, 0.075, 14), wc, v(0.0, 1.715, 0.0), Z, v(1.0, 1.0, 0.98));
    b.add(g.rb(0.17, 0.2, 0.012), wc, v(0.0, 1.6, 0.236), Z, O);
    b.add(g.rb(0.1, 0.12, 0.012), ws, v(0.0, 1.5, 0.237), Z, O);
    b.add(g.rb(0.12, 0.07, 0.03), wc, v(-0.075, 1.7, 0.205), v(0.0, 0.0, 0.55), O);
    b.add(g.rb(0.12, 0.07, 0.03), wc, v(0.075, 1.7, 0.205), v(0.0, 0.0, -0.55), O);
    b.add(g.rb(0.07, 0.3, 0.02), ti, v(0.0, 1.5, 0.242), Z, O);
    b.add(g.rb(0.085, 0.07, 0.03), ti, v(0.0, 1.67, 0.236), Z, O);
    // Neck and crew-neck ring (civ, st != 2/3/4).
    b.add(g.q(0.075, 0.09, 0.15, 10), sk, v(0.0, 1.69, 0.0), Z, O);
    b.add(g.t(0.1, 0.024, 6, 14), shd, v(0.0, 1.7, 0.0), v(std::f32::consts::FRAC_PI_2, 0.0, 0.0), O);
    // Backpack (o.bag == 1).
    b.add(g.rb(0.4, 0.5, 0.2), hat, v(0.0, 1.4, -0.27), Z, O);
    b.add(g.rb(0.3, 0.2, 0.06), shd, v(0.0, 1.3, -0.4), Z, O);
    // Head, jaw, nose.
    b.add(g.s(0.25, 16, 12), sk, v(0.0, 1.92, 0.0), Z, v(0.93, 1.1, 1.0));
    b.add(g.s(0.16, 12, 9), sk, v(0.0, 1.8, 0.06), Z, v(1.0, 0.8, 0.95));
    b.add(g.s(0.045, 8, 6), sk, v(0.0, 1.89, 0.252), Z, v(0.8, 1.0, 1.1));
    // Lips and mouth line.
    b.add(g.rb(0.085, 0.016, 0.03), lipc, v(0.0, 1.84, 0.238), Z, O);
    b.add(g.s(0.04, 8, 6), lipc, v(0.0, 1.82, 0.236), Z, v(1.5, 0.4, 0.6));
    b.add(g.rb(0.07, 0.012, 0.02), 0x8a4a4a, v(0.0, 1.83, 0.236), Z, O);
    // Hair (hs 0 with rig): fringe, back tuft, cap.
    b.add(g.rb(0.3, 0.07, 0.14), hr, v(0.0, 2.17, 0.12), v(-0.25, 0.0, 0.0), O);
    b.add(g.s(0.12, 8, 6), hr, v(0.0, 2.1, -0.18), Z, v(1.3, 0.9, 0.9));
    b.add(g.cap(), hr, v(0.0, 1.97, -0.02), v(-0.5, 0.0, 0.0), O);
    for s in [-1.0f32, 1.0] {
        // Glutes and back pockets.
        b.add(g.s(0.16, 10, 8), pn, v(s * 0.15, 0.86, -0.06), Z, v(1.0, 1.1, 1.0));
        b.add(g.rb(0.13, 0.13, 0.02), pnd, v(s * 0.15, 0.84, -0.206), Z, O);
        b.add(g.rb(0.1, 0.012, 0.022), pn14, v(s * 0.15, 0.895, -0.207), Z, O);
        // Belt loops.
        b.add(g.rb(0.025, 0.05, 0.02), pnd, v(s * 0.26, 1.01, 0.205), Z, O);
        b.add(g.rb(0.025, 0.05, 0.02), pnd, v(s * 0.13, 1.01, 0.205), Z, O);
        // Shoulder caps.
        b.add(g.s(0.13, 12, 8), sh, v(s * 0.21, 1.66, 0.0), Z, v(1.4, 0.55, 0.8));
        // Backpack straps.
        b.add(g.rb(0.06, 0.46, 0.025), DK, v(s * 0.17, 1.48, 0.2), Z, O);
        // Eyes: white, iris, pupil, eyelid, highlight.
        b.add(g.s(0.048, 8, 6), WH, v(s * 0.095, 1.96, 0.213), Z, v(1.0, 0.75, 0.4));
        b.add(g.s(0.03, 6, 5), eye, v(s * 0.095, 1.96, 0.226), Z, v(1.0, 1.0, 0.35));
        b.add(g.s(0.015, 5, 4), 0x050505, v(s * 0.095, 1.96, 0.233), Z, v(1.0, 1.0, 0.3));
        b.add(g.s(0.052, 10, 8), sk, v(s * 0.095, 1.985, 0.215), Z, v(1.0, 0.32, 0.45));
        b.add(g.s(0.009, 6, 5), WH, v(s * 0.086, 1.968, 0.236), Z, O);
        // Ears, brows, nostrils, sideburns.
        b.add(g.s(0.045, 8, 6), sk, v(s * 0.235, 1.92, 0.0), Z, v(0.5, 1.0, 0.8));
        b.add(g.rb(0.1, 0.022, 0.03), hr, v(s * 0.095, 2.025, 0.217), v(0.0, 0.0, -s * 0.12), O);
        b.add(g.s(0.011, 6, 5), 0x2a1a12, v(s * 0.03, 1.86, 0.268), Z, v(1.0, 0.7, 0.5));
        b.add(g.rb(0.035, 0.12, 0.07), hr, v(s * 0.235, 1.9, 0.07), Z, O);
    }
    attach(commands, meshes, &mat, u, b);

    // Arms (AL, FL) and legs (TL, SL, FT) on their pivots, human-detailed.js:590-675 and 692-721.
    let mut arms = [Entity::PLACEHOLDER; 2];
    let mut elbows = [Entity::PLACEHOLDER; 2];
    let mut hips = [Entity::PLACEHOLDER; 2];
    let mut knees = [Entity::PLACEHOLDER; 2];
    let mut feet = [Entity::PLACEHOLDER; 2];
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let shp = pivot(commands, u, s * 0.46, 1.6, 0.0);
        let mut a = Bld::default();
        a.add(g.s(0.125, 10, 8), sh, Z, Z, O);
        a.add(g.q(0.098, 0.084, 0.42, 12), sh, v(0.0, -0.2, 0.0), Z, O);
        attach(commands, meshes, &mat, shp, a);

        let el = pivot(commands, shp, 0.0, -0.4, 0.0);
        let mut f = Bld::default();
        f.add(g.s(0.077, 8, 6), sh, Z, Z, O);
        f.add(g.q(0.083, 0.067, 0.36, 12), sh, v(0.0, -0.18, 0.0), Z, O);
        f.add(g.q(0.071, 0.071, 0.035, 12), shd, v(0.0, -0.36, 0.0), Z, O);
        f.add(g.rb(0.095, 0.1, 0.05), hc, v(0.0, -0.43, 0.0), Z, O);
        f.add(g.rb(0.09, 0.085, 0.042), hc, v(0.0, -0.5, 0.006), v(0.2, 0.0, 0.0), O);
        f.add(g.q(0.02, 0.017, 0.075, 6), hc, v(-s * 0.055, -0.44, 0.03), v(0.3, 0.0, -s * 0.5), O);
        attach(commands, meshes, &mat, el, f);

        let hp = pivot(commands, rt, s * 0.17, 0.88, 0.0);
        let mut t = Bld::default();
        t.add(g.q(0.145, 0.108, 0.44, 12), pn, v(0.0, -0.22, 0.0), Z, O);
        t.add(g.rb(0.012, 0.14, 0.05), pnd, v(s * 0.1, -0.1, 0.115), Z, O);
        attach(commands, meshes, &mat, hp, t);

        let kn = pivot(commands, hp, 0.0, -0.44, 0.0);
        let mut sl = Bld::default();
        sl.add(g.s(0.1, 8, 6), pn, Z, Z, O);
        sl.add(g.q(0.105, 0.078, 0.4, 12), pn, v(0.0, -0.2, 0.0), Z, O);
        sl.add(g.q(0.085, 0.088, 0.05, 12), pnd, v(0.0, -0.37, 0.0), Z, O);
        attach(commands, meshes, &mat, kn, sl);

        // Foot pivot: fy = 0.4 shifts the shoe parts into the FT frame.
        let ft = pivot(commands, kn, 0.0, -0.4, 0.0);
        let mut fo = Bld::default();
        fo.add(g.rb(0.17, 0.1, 0.3), SHOE, v(0.0, -0.01, 0.06), Z, O);
        fo.add(g.s(0.087, 8, 6), SHOE, v(0.0, 0.0, 0.2), Z, v(1.0, 0.7, 1.0));
        fo.add(g.rb(0.18, 0.035, 0.32), 0xe6e6e6, v(0.0, -0.065, 0.06), Z, O);
        fo.add(g.rb(0.08, 0.012, 0.12), WH, v(0.0, 0.042, 0.08), Z, O);
        for z in [0.0, 0.07, 0.14] {
            fo.add(g.rb(0.1, 0.012, 0.02), 0xdddddd, v(0.0, 0.044, z), Z, O);
        }
        attach(commands, meshes, &mat, ft, fo);

        arms[i] = shp;
        elbows[i] = el;
        hips[i] = hp;
        knees[i] = kn;
        feet[i] = ft;
    }
    commands.entity(root).insert((HumanRig { rt, u, arms, elbows, hips, knees, feet }, WalkAnim::default()));
}

/// Walk-cycle state of the hero: phase ph and the last position used to estimate spd (stealth.js).
#[derive(Component, Default)]
pub struct WalkAnim {
    pub ph: f32,
    last: Option<Vec3>,
}

fn set_rx(q: &mut Query<&mut Transform, Without<Player>>, e: Entity, a: f32) {
    if let Ok(mut t) = q.get_mut(e) {
        t.rotation = Quat::from_rotation_x(a);
    }
}

fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Limb swing of the walk branch in stealth.js:525-576 with the sneak crouch
/// blend (k = sneakK). TODO: swimming poses, animWeapon arm poses.
pub fn animate_hero(
    time: Res<Time>,
    sneak_k: Res<crate::player::SneakK>,
    mut players: Query<(&Transform, &HumanRig, &mut WalkAnim), With<Player>>,
    mut pivots: Query<&mut Transform, Without<Player>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (t, rig, mut an) in players.iter_mut() {
        let p = t.translation;
        // spd: horizontal speed this frame, clamped so teleports do not spin the limbs.
        let spd = an.last.map_or(0.0, |l| Vec2::new(p.x - l.x, p.z - l.z).length() / dt).min(10.0);
        an.last = Some(p);
        an.ph += dt * spd * 1.7;
        let sw = an.ph.sin();
        let ca = (spd * 0.25).min(1.0) * 0.9;
        // Ground is flat (gnd() == 0 outside interiors).
        let air = p.y > 0.05;
        let swca = sw * ca;
        let legs = if air { [-0.5, 0.3] } else { [swca, -swca] };
        let knees = if air {
            [1.0, 0.5]
        } else {
            [if sw > 0.0 { swca * 1.1 } else { 0.0 }, if sw < 0.0 { -swca * 1.1 } else { 0.0 }]
        };
        let arms = if air { [-2.5, -2.5] } else { [-swca, swca] };
        let el = -0.3 - 0.3 * ca;
        // Sneak crouch (stealth.js:543-576): legs fold under the body (leg → -1.4,
        // knee → 2.2, feet compensate), the torso drops onto the lowest foot contact.
        let k = if air { 0.0 } else { sneak_k.0 };
        let lp = swca * 0.25;
        let mut mn = f32::INFINITY;
        for i in 0..2 {
            let leg = if k > 0.01 { lerpf(legs[i], -1.4 + if i == 1 { -lp } else { lp }, k) } else { legs[i] };
            let knee = lerpf(knees[i], 2.2, k);
            let a = leg;
            let c = a + knee;
            let fr = -c * k;
            set_rx(&mut pivots, rig.hips[i], leg);
            set_rx(&mut pivots, rig.knees[i], knee);
            set_rx(&mut pivots, rig.arms[i], arms[i]);
            set_rx(&mut pivots, rig.elbows[i], el);
            set_rx(&mut pivots, rig.feet[i], fr);
            // Lowest foot contact from the leg chain: .88 = thigh + shin rest,
            // foot pivot .0825 above the sole, toe .1 / heel .22 along the foot.
            let ay = 0.88 - 0.44 * a.cos() - 0.4 * c.cos();
            let np = c + fr;
            let base = ay - 0.0825 * np.cos();
            mn = mn.min(base + 0.1 * np.sin()).min(base - 0.22 * np.sin());
        }
        // Rt drops so the crouched body stays on the ground; torso tilts 0.42·k.
        if let Ok(mut rt) = pivots.get_mut(rig.rt) {
            rt.translation.y = lerpf(0.0425, -mn, (k * 3.0).min(1.0));
        }
        let th = 0.42 * k;
        if let Ok(mut u) = pivots.get_mut(rig.u) {
            u.rotation = Quat::from_rotation_x(th);
            u.translation = Vec3::new(0.0, 0.9 * (1.0 - th.cos()), -0.9 * th.sin());
        }
    }
}


/// SK palette in human.js:1 — five skin tones.
pub const SK: [u32; 5] = [0xf1c9a5, 0xe0b080, 0xc68a5c, 0x8d5a3a, 0x5a3a26];

/// Look options of mkHumanX(o) (human-detailed.js:306) used by NPC models.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct HumanLook {
    pub shirt: u32,
    pub pants: u32,
    pub skin: u32,
    pub hair: u32,
    pub hat: Option<u32>,
    pub shoes: u32,
    pub watch: bool,
}

const HQK_NPC: f32 = 1.0;

struct HumanCache {
    shapes: Shapes,
    mat: Option<Handle<StandardMaterial>>,
    meshes: std::collections::HashMap<HumanLook, Handle<Mesh>>,
}

thread_local! {
    static HUMAN_CACHE: std::cell::RefCell<HumanCache> = std::cell::RefCell::new(HumanCache {
        shapes: Shapes::new(HQK_NPC),
        mat: None,
        meshes: std::collections::HashMap::new(),
    });
}

/// Simplified mkHumanX: one merged humanoid mesh with baked colours (torso, limbs,
/// head, hair, hat) under the NPC root. Per-limb rig poses stay hero-only for now
/// (spawn_hero keeps its own pivots); NPCs are static silhouettes like g.visible ones.
pub fn spawn_human(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    root: Entity,
    look: &HumanLook,
) {
    let (mesh, mat) = HUMAN_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let mat = cache.mat.get_or_insert_with(|| human_material(materials)).clone();
        if let Some(m) = cache.meshes.get(look) {
            return (m.clone(), mat);
        }
        let g = &mut cache.shapes;
        let mut b = Bld::default();
        // Legs and shoes (human-detailed.js legs section).
        b.add(g.q(0.11, 0.3, 0.11, 10), look.pants, v(-0.085, 0.78, 0.0), Z, O);
        b.add(g.q(0.11, 0.3, 0.11, 10), look.pants, v(0.085, 0.78, 0.0), Z, O);
        b.add(g.q(0.13, 0.14, 0.13, 10), look.pants, v(-0.085, 0.5, 0.0), Z, O);
        b.add(g.q(0.13, 0.14, 0.13, 10), look.pants, v(0.085, 0.5, 0.0), Z, O);
        b.add(g.rb(0.11, 0.07, 0.19), look.shoes, v(-0.085, 0.045, 0.02), Z, O);
        b.add(g.rb(0.11, 0.07, 0.19), look.shoes, v(0.085, 0.045, 0.02), Z, O);
        // Torso.
        b.add(g.tor(), look.shirt, v(0.0, 1.35, 0.0), Z, v(1.0, 1.0, 0.62));
        // Arms: shirt sleeve plus a skin hand.
        b.add(g.q(0.09, 0.34, 0.09, 8), look.shirt, v(-0.215, 1.15, 0.0), Z, O);
        b.add(g.q(0.09, 0.34, 0.09, 8), look.shirt, v(0.215, 1.15, 0.0), Z, O);
        b.add(g.q(0.075, 0.09, 0.075, 8), look.skin, v(-0.215, 0.93, 0.0), Z, O);
        b.add(g.q(0.075, 0.09, 0.075, 8), look.skin, v(0.215, 0.93, 0.0), Z, O);
        if look.watch {
            b.add(g.t(0.05, 0.012, 6, 10), 0x111114, v(0.215, 0.97, 0.0), v(std::f32::consts::FRAC_PI_2, 0.0, 0.0), O);
        }
        // Neck, head and face.
        b.add(g.q(0.075, 0.09, 0.15, 10), look.skin, v(0.0, 1.69, 0.0), Z, O);
        b.add(g.q(0.16, 0.18, 0.16, 12), look.skin, v(0.0, 1.93, 0.0), Z, O);
        b.add(g.rb(0.022, 0.03, 0.012), EYE, v(-0.035, 1.95, 0.078), Z, O);
        b.add(g.rb(0.022, 0.03, 0.012), EYE, v(0.035, 1.95, 0.078), Z, O);
        // Hair cap and an optional hat.
        b.add(g.t(0.095, 0.02, 6, 14), look.hair, v(0.0, 2.0, 0.0), v(std::f32::consts::FRAC_PI_2, 0.0, 0.0), O);
        if let Some(hat) = look.hat {
            b.add(g.t(0.105, 0.02, 6, 14), hat, v(0.0, 2.02, 0.0), v(std::f32::consts::FRAC_PI_2, 0.0, 0.0), O);
        }
        let handle = meshes.add(b.into_mesh(true));
        cache.meshes.insert(*look, handle.clone());
        (handle, mat)
    });
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::default(),
        ChildOf(root),
    ));
}

/// Deterministic skin pick from SK by position hash (JS: (Math.random()*5)|0).
pub fn skin_at(x: f32, z: f32) -> u32 {
    let q = (x * 12.9898 + z * 78.233).sin() * 43758.5473;
    SK[((q - q.floor()).abs() * 5.0) as usize % 5]
}

/// Color::hsl(...) -> 0xRRGGBB for the mesh builder.
pub fn color_to_u32(c: Color) -> u32 {
    let s = c.to_srgba();
    (((s.red * 255.0) as u32) << 16) | (((s.green * 255.0) as u32) << 8) | (s.blue * 255.0) as u32
}
