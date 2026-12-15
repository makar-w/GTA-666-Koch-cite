use std::f32::consts::FRAC_PI_4;

use bevy::prelude::*;

use crate::core::{Cash, LoopSet, Npc, PlayMode, Player};
use crate::npc::{Loot, Walker};
use crate::police::FootCop;
use crate::vehicles::Rng;
use crate::weapons::{Arsenal, AMMO};

// Corpse loot ported from js/audio/sound-ammo.js:1907-2041: the hurt wrapper (loot on death),
// lootNear, lootTake, the floating marker and the E toggle wrapper.
// Foot cops get their 'hard' loot in police.rs (foot_cop_deaths).
// TODO: LOOTT items and the bag, gang kind, mission marks (n.mark), nearDoor/INT.on checks, rattle sound, HUD hint.

/// lootNear radius.
const LOOT_R: f32 = 2.8;

#[derive(Resource)]
struct LootRng(Rng);

/// Floating gold marker over a corpse with loot (n.lm).
#[derive(Component)]
struct LootMark(Entity);

pub struct LootPlugin;

impl Plugin for LootPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LootRng(Rng(0x2545_f491)))
            // Before the vehicle toggle so E next to a corpse searches it instead of looking for a car.
            .add_systems(Update, loot_take.before(LoopSet::Input))
            .add_systems(Update, (assign_loot, loot_marks).chain().in_set(LoopSet::Simulation));
    }
}

/// hurt wrapper, sound-ammo.js:1914-1922, for ordinary NPCs: $10-40, ammo with 30% chance, 30 s.
/// A fresh corpse is one with no loot and lt == 0 (place_on_ring resets both on respawn).
fn assign_loot(mut rng: ResMut<LootRng>, mut npcs: Query<&mut Walker, (With<Npc>, Without<FootCop>)>) {
    for mut w in npcs.iter_mut() {
        if w.dead > 0.0 && w.loot.is_none() && w.lt == 0.0 {
            let c = (10.0 + rng.0.next() * 30.0).round() as u32;
            let a = rng.0.next() < 0.3;
            w.loot = Some(Loot { c, a });
            w.lt = 30.0;
        }
    }
}

fn has_loot(w: &Walker) -> bool {
    w.dead > 0.0 && w.loot.is_some() && w.lt > 0.0
}

/// Marker handling of the npcStep wrapper, sound-ammo.js:1996-2015 (a gold cube instead of an octahedron).
fn loot_marks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut marked: Local<Vec<Entity>>,
    npcs: Query<(Entity, &Transform, &Walker), With<Npc>>,
    mut marks: Query<(Entity, &LootMark, &mut Transform), Without<Npc>>,
) {
    let t = time.elapsed_secs();
    let (mesh, mat) = assets
        .get_or_insert_with(|| {
            (
                meshes.add(Cuboid::new(0.4, 0.4, 0.4)),
                materials.add(StandardMaterial {
                    base_color: Color::srgb_u8(0xff, 0xd8, 0x4a),
                    unlit: true,
                    ..default()
                }),
            )
        })
        .clone();
    for (me, m, mut mt) in marks.iter_mut() {
        match npcs.get(m.0) {
            Ok((_, nt, w)) if has_loot(w) => {
                let (x, z) = (nt.translation.x, nt.translation.z);
                mt.translation = Vec3::new(x, 1.0 + (t * 3.0 + x).sin() * 0.12, z);
                mt.rotation = Quat::from_rotation_y(t * 2.0) * Quat::from_euler(EulerRot::XYZ, FRAC_PI_4, 0.0, FRAC_PI_4);
            }
            _ => {
                commands.entity(me).despawn();
                marked.retain(|e| *e != m.0);
            }
        }
    }
    for (e, nt, w) in npcs.iter() {
        if has_loot(w) && !marked.contains(&e) {
            marked.push(e);
            commands.spawn((
                LootMark(e),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(nt.translation.x, 1.1, nt.translation.z),
            ));
        }
    }
}

/// toggle wrapper and lootTake, sound-ammo.js:1956-1995 and 2017-2031.
#[allow(clippy::too_many_arguments)]
fn loot_take(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mode: Res<PlayMode>,
    mut rng: ResMut<LootRng>,
    mut cash: ResMut<Cash>,
    mut arsenal: ResMut<Arsenal>,
    players: Query<&Transform, (With<Player>, Without<Npc>)>,
    mut npcs: Query<(Entity, &Transform, &mut Walker), With<Npc>>,
) {
    if *mode != PlayMode::Walk || !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let Ok(pt) = players.single() else {
        return;
    };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    // lootNear.
    let mut best: Option<Entity> = None;
    let mut bd = LOOT_R;
    for (e, t, w) in npcs.iter() {
        if !has_loot(w) {
            continue;
        }
        let d = (t.translation.x - px).hypot(t.translation.z - pz);
        if d < bd {
            bd = d;
            best = Some(e);
        }
    }
    let Some(b) = best else {
        return;
    };
    let Ok((_, _, mut w)) = npcs.get_mut(b) else {
        return;
    };
    let Some(l) = w.loot else {
        return;
    };
    let mut msg: Vec<String> = Vec::new();
    if l.c > 0 {
        cash.0 += l.c;
        msg.push(format!("$ {}", l.c));
    }
    if l.a {
        // An owned weapon whose reserve is below cap; the current one first.
        let pick = {
            let a: &Arsenal = &arsenal;
            let ok = |i: usize| a.owned[i] && AMMO[i].is_some_and(|s| a.res[i] < s.cap);
            let ids: Vec<usize> = (0..AMMO.len()).filter(|&i| ok(i)).collect();
            if ids.is_empty() {
                None
            } else if ok(a.wi) {
                Some(a.wi)
            } else {
                let k = ((rng.0.next() * ids.len() as f32) as usize).min(ids.len() - 1);
                Some(ids[k])
            }
        };
        if let Some(i) = pick {
            if let Some(s) = AMMO[i] {
                let want = ((s.mag as f32 * (0.5 + rng.0.next() * 0.5)).ceil() as u32).max(1);
                let k = (s.cap - arsenal.res[i]).min(want);
                arsenal.res[i] += k;
                msg.push(format!("+{} патронов", k));
            }
        }
    }
    w.loot = None;
    w.lt = w.lt.min(1.5);
    info!("Обыскал труп: {}", if msg.is_empty() { "карманы пусты".to_string() } else { msg.join(" · ") });
    // The E press is used up: toggle_vehicle must not also run on it.
    keys.clear_just_pressed(KeyCode::KeyE);
}
