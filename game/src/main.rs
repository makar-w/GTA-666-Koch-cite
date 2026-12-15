mod batch;
mod buildings;
mod core;
mod fp;
mod fx;
mod gangs;
mod health;
mod hud;
mod human;
mod minimap;
mod human_mesh;
mod loot;
mod nav;
mod night;
mod npc;
mod player;
mod police;
mod quality;
mod roads;
mod terrain;
mod textures;
mod vehicles;
mod weapons;
mod world;

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "CochCochCity".into(),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: true,
                ..default()
            }),
            ..default()
        }).set(bevy::asset::AssetPlugin {
            // Веб-сервер отдаёт index.html вместо отсутствующих .meta, поэтому проверка мета отключена.
            meta_check: bevy::asset::AssetMetaCheck::Never,
            ..default()
        }))
        // Цвет неба как skyC в js/engine/scene.js (0x79c7ff)
        .insert_resource(ClearColor(Color::srgb_u8(0x79, 0xc7, 0xff)))
        .add_plugins(quality::QualityPlugin)
        .add_plugins(fp::FpPlugin)
        .add_plugins(fx::FxPlugin)
        .add_plugins(gangs::GangsPlugin)
        .add_plugins(core::CorePlugin)
        .add_plugins(world::WorldPlugin)
        .add_plugins(terrain::TerrainPlugin)
        .add_plugins(roads::RoadsPlugin)
        .add_plugins(buildings::BuildingsPlugin)
        .add_plugins(night::NightPlugin)
        .add_plugins(player::PlayerPlugin)
        .add_plugins(vehicles::VehiclesPlugin)
        .add_plugins(npc::NpcPlugin)
        .add_plugins(weapons::WeaponsPlugin)
        .add_plugins(health::HealthPlugin)
        .add_plugins(hud::HudPlugin)
        .add_plugins(minimap::MiniMapPlugin)
        .add_plugins(police::PolicePlugin)
        .add_plugins(loot::LootPlugin)
        .add_plugins(nav::NavPlugin)
        .add_systems(Startup, setup)
        .add_systems(Update, cull_visibility.in_set(core::LoopSet::Environment))
        .add_systems(PostUpdate, disable_shadows)
        .run();
}

/// Тени отключены для всех объектов: каждый новый меш не отбрасывает и не принимает тень.
fn disable_shadows(
    mut commands: Commands,
    added: Query<Entity, (Added<Mesh3d>, Without<NotShadowCaster>)>,
) {
    for e in &added {
        commands.entity(e).insert((NotShadowCaster, NotShadowReceiver));
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // FOV 62 градуса, near 0.1, far 600, как PerspectiveCamera в scene.js
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 62f32.to_radians(),
            near: 0.1,
            far: 600.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 4.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
        // sc.fog = new THREE.Fog(0x79c7ff, 80, 320) из scene.js; цвет обновляет night::update_sky.
        DistanceFog {
            color: Color::srgb_u8(0x79, 0xc7, 0xff),
            falloff: FogFalloff::Linear { start: 80.0, end: 320.0 },
            ..default()
        },
    ));

    commands.spawn((
        DirectionalLight {
            // Тени отключены: см. disable_shadows.
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(30.0, 60.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.9, 0.4, 0.2))),
        Transform::from_xyz(0.0, 0.5, 0.0),
    ));
}

/// Отсечение невидимых NPC и наземного транспорта: дистанция, конус камеры и перекрытие зданиями.
fn cull_visibility(
    world: Res<world::WorldMap>,
    cameras: Query<&Transform, (With<Camera3d>, Without<core::Npc>, Without<core::Vehicle>)>,
    mut npcs: Query<(&Transform, &mut Visibility), (With<core::Npc>, Without<core::Vehicle>)>,
    mut vehicles: Query<(&Transform, &mut Visibility), (With<core::Vehicle>, Without<core::Npc>)>,
) {
    let Ok(cam) = cameras.single() else {
        return;
    };
    const NPC_VIS_DIST_SQ: f32 = 16900.0;
    const VEH_VIS_DIST_SQ: f32 = 40000.0;
    for (t, mut vis) in &mut npcs {
        let visible = world.is_visible_from_camera(cam, t.translation, NPC_VIS_DIST_SQ);
        *vis = if visible { Visibility::Inherited } else { Visibility::Hidden };
    }
    for (t, mut vis) in &mut vehicles {
        if t.translation.y > 6.0 {
            *vis = Visibility::Inherited;
            continue;
        }
        let visible = world.is_visible_from_camera(cam, t.translation, VEH_VIS_DIST_SQ);
        *vis = if visible { Visibility::Inherited } else { Visibility::Hidden };
    }
}
