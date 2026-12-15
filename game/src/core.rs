use std::time::Duration;

use bevy::prelude::*;

// Ядро ECS по образцу js/core/state.js и главного цикла js/combat/stealth.js:435.

/// Режим игрока: пешком или за рулём (mode в state.js).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    #[default]
    Walk,
    Drive,
}

/// Игровое время (tm в state.js) и время суток (tod = 0.4).
#[derive(Resource, Debug)]
pub struct GameTime {
    pub elapsed: f32,
    pub time_of_day: f32,
}

impl Default for GameTime {
    fn default() -> Self {
        Self { elapsed: 0.0, time_of_day: 0.4 }
    }
}

/// Деньги игрока (cash = 200 в state.js).
#[derive(Resource, Debug)]
pub struct Cash(pub u32);

impl Default for Cash {
    fn default() -> Self {
        Cash(200)
    }
}

/// Камера от третьего лица (camYaw, camPitch, camShake в state.js).
#[derive(Resource, Debug)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    pub shake: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self { yaw: 0.0, pitch: 0.4, shake: 0.0 }
    }
}

/// Игрок (объект P в state.js): вертикальная скорость vy.
#[derive(Component, Default, Debug)]
pub struct Player {
    pub vy: f32,
}

/// Транспорт: скорость v и курс h, как у машин в cars.js.
#[derive(Component, Default, Debug)]
pub struct Vehicle {
    pub v: f32,
    pub heading: f32,
}

#[derive(Component, Default, Debug)]
pub struct Npc;

#[derive(Component, Default, Debug)]
pub struct Coin;

/// GPAUSE в главном цикле становится состоянием Paused.
#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameState {
    /// Заставка GTA 666 KOCH (intro.rs). Теперь она в отдельном intro wasm, поэтому игра стартует сразу в Playing.
    Intro,
    #[default]
    Playing,
    Paused,
}

/// Порядок шагов главного цикла stealth.js:
/// ввод, движение игрока и транспорта, симуляция (npcStep, gunStep,
/// missionStep, trafStep, монеты), камера, окружение (envStep).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoopSet {
    Input,
    Movement,
    Simulation,
    Camera,
    Environment,
}

/// Стартовая позиция игрока из state.js: x = 370, z = 370.
pub const PLAYER_START: Vec3 = Vec3::new(370.0, 0.0, 370.0);

pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayMode>()
            .init_resource::<GameTime>()
            .init_resource::<Cash>()
            .init_resource::<CameraRig>()
            .init_state::<GameState>()
            .configure_sets(
                Update,
                (
                    LoopSet::Input,
                    LoopSet::Movement,
                    LoopSet::Simulation,
                    LoopSet::Camera,
                    LoopSet::Environment,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Startup, setup_time)
            .add_systems(Update, tick_game_time.in_set(LoopSet::Simulation));
    }
}

/// dt ограничен 0.05 с, как Math.min(.05, ...) в loop.
/// Множитель TSC задаётся через Time<Virtual>::set_relative_speed.
fn setup_time(mut time: ResMut<Time<Virtual>>) {
    time.set_max_delta(Duration::from_millis(50));
}

/// tm += dt в главном цикле.
fn tick_game_time(time: Res<Time>, mut game_time: ResMut<GameTime>) {
    game_time.elapsed += time.delta_secs();
}
