use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;

use crate::core::{CameraRig, LoopSet, PlayMode};

/// First-person mode (fp in first-person.js): KeyV toggles it on foot.
#[derive(Resource, Default, Debug)]
pub struct FirstPerson {
    pub on: bool,
    /// fpP: look pitch, clamped to ±1.4.
    pub pitch: f32,
}

/// toggleFP in first-person.js:55-63.
fn toggle_fp(keys: Res<ButtonInput<KeyCode>>, mode: Res<PlayMode>, mut fp: ResMut<FirstPerson>) {
    if !keys.just_pressed(KeyCode::KeyV) {
        return;
    }
    if *mode != PlayMode::Walk {
        info!("Вид от первого лица — только пешком");
        return;
    }
    fp.on = !fp.on;
    fp.pitch = 0.0;
    info!("{}", if fp.on { "👁 Вид от первого лица" } else { "Вид от третьего лица" });
}

/// fp-mouse.js:18-20 (pointer-look, sensitivity 1): yaw to the shared rig, pitch to fpP.
fn mouse_look(
    motion: Res<AccumulatedMouseMotion>,
    mode: Res<PlayMode>,
    mut fp: ResMut<FirstPerson>,
    mut rig: ResMut<CameraRig>,
) {
    if !fp.on || *mode != PlayMode::Walk {
        return;
    }
    rig.yaw -= motion.delta.x * 0.0026;
    fp.pitch = (fp.pitch - motion.delta.y * 0.0022).clamp(-1.4, 1.4);
}

pub struct FpPlugin;

impl Plugin for FpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FirstPerson>()
            .add_systems(Update, toggle_fp.in_set(LoopSet::Input))
            .add_systems(Update, mouse_look.in_set(LoopSet::Input).after(toggle_fp));
    }
}
