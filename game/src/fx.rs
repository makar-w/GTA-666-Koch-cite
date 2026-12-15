//! Временные визуальные эффекты из weapons.js:204-258: beam-лучи выстрелов.
//! Искры, вспышки, взрывы, кольца и полёт ракет — TODO.

use bevy::prelude::*;

use crate::core::LoopSet;

/// beam-лучи, запрошенные системами этого кадра (weapons.js:209):
/// из a в b, цвет col, радиус r, время жизни life.
#[derive(Resource, Default)]
pub struct BeamQueue(pub Vec<(Vec3, Vec3, Color, f32, f32)>);

#[derive(Component)]
struct BeamFx {
    t: f32,
    life: f32,
    r: f32,
}

#[derive(Default)]
struct BeamCache {
    mesh: Option<Handle<Mesh>>,
    mats: std::collections::HashMap<[u8; 4], Handle<StandardMaterial>>,
}

thread_local! {
    static BEAM_CACHE: std::cell::RefCell<BeamCache> = std::cell::RefCell::new(BeamCache::default());
}

/// beam в weapons.js:209-221: единичный цилиндр, середина между a и b,
/// высота = расстоянию, радиус затухает по t/T.
fn spawn_beam(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    a: Vec3,
    b: Vec3,
    col: Color,
    r: f32,
    life: f32,
) {
    let d = a.distance(b);
    // Без direction оставляем вертикальный цилиндр нулевой высоты — исчезнет за life.
    let Ok(dir) = Dir3::new((b - a) / d.max(1e-5)) else {
        return;
    };
    let (mesh, mat) = BEAM_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let mesh = c.mesh.get_or_insert_with(|| meshes.add(Mesh::from(Cylinder::new(1.0, 1.0)))).clone();
        let srgba = col.to_srgba();
        let key = [
            (srgba.red.clamp(0.0, 1.0) * 255.0).round() as u8,
            (srgba.green.clamp(0.0, 1.0) * 255.0).round() as u8,
            (srgba.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
            (srgba.alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        let mat = c.mats.entry(key).or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: col,
                unlit: true,
                ..default()
            })
        }).clone();
        (mesh, mat)
    });
    commands.spawn((
        BeamFx { t: life, life, r },
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(a.lerp(b, 0.5))
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, *dir))
            .with_scale(Vec3::new(r, d, r)),
    ));
}

/// stepFx (weapons.js:239-258), ветка 'b': уменьшение радиуса и удаление по таймеру.
fn step_beams(
    time: Res<Time>,
    mut queue: ResMut<BeamQueue>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut beams: Query<(Entity, &mut Transform, &mut BeamFx)>,
) {
    for (a, b, col, r, life) in queue.0.drain(..) {
        spawn_beam(&mut commands, &mut meshes, &mut materials, a, b, col, r, life);
    }
    let dt = time.delta_secs();
    for (e, mut t, mut fx) in beams.iter_mut() {
        fx.t -= dt;
        let u = (fx.t / fx.life).max(0.0);
        t.scale.x = fx.r * u;
        t.scale.z = fx.r * u;
        if fx.t <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BeamQueue>()
            .add_systems(Update, step_beams.in_set(LoopSet::Simulation));
    }
}
