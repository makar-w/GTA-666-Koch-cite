use bevy::prelude::*;

use crate::core::{CameraRig, Cash, LoopSet, PlayMode, Player, PLAYER_START};
use crate::vehicles::CurrentCar;

// Player health ported from js/player/health.js:1-83 (MAXHP, hp, dmgP).
// TODO: HUD bar (hpUp), respawn at the home door (HD) or deathSpot, leave() for interiors.

pub const MAXHP: f32 = 300.0;

/// hp and hpT in health.js.
#[derive(Resource, Debug)]
pub struct Health {
    pub hp: f32,
    pub hp_t: f32,
}

impl Default for Health {
    fn default() -> Self {
        Self { hp: MAXHP, hp_t: 0.0 }
    }
}

/// Pending dmgP(a, msg) calls; other systems push here, apply_damage handles them.
#[derive(Resource, Default, Debug)]
pub struct DamageQueue(pub Vec<(f32, Option<String>)>);

/// Number of player deaths; the police clears the wanted level when it grows (police.js:441-447).
#[derive(Resource, Default, Debug)]
pub struct Deaths(pub u32);

pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Health>()
            .init_resource::<DamageQueue>()
            .init_resource::<Deaths>()
            .add_systems(Update, apply_damage.in_set(LoopSet::Simulation));
    }
}

/// dmgP in health.js:37-83.
fn apply_damage(
    time: Res<Time>,
    mut queue: ResMut<DamageQueue>,
    mut health: ResMut<Health>,
    mut cash: ResMut<Cash>,
    mut rig: ResMut<CameraRig>,
    mut mode: ResMut<PlayMode>,
    mut cur: ResMut<CurrentCar>,
    mut deaths: ResMut<Deaths>,
    mut players: Query<(&mut Transform, &mut Player, &mut Visibility)>,
) {
    if health.hp_t > 0.0 {
        health.hp_t -= time.delta_secs();
    }
    let items: Vec<(f32, Option<String>)> = queue.0.drain(..).collect();
    for (a, msg) in items {
        health.hp -= a;
        health.hp_t = 5.0;
        rig.shake += 0.15;
        if health.hp <= 0.0 {
            health.hp = MAXHP;
            cash.0 = (cash.0 as f32 * 0.7).floor() as u32;
            *mode = PlayMode::Walk;
            cur.0 = None;
            if let Ok((mut t, mut p, mut vis)) = players.single_mut() {
                // TODO: HD.x, HD.z + 2.5 or deathSpot instead of the start point.
                t.translation = PLAYER_START;
                p.vy = 0.0;
                *vis = Visibility::Inherited;
            }
            deaths.0 += 1;
            info!("{}", msg.unwrap_or_else(|| "Тебя подстрелили. -30% денег".to_string()));
        }
    }
}
