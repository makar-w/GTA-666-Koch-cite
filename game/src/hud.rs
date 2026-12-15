use bevy::prelude::*;

use crate::core::{Cash, GameTime, LoopSet, PlayMode, Player, Vehicle};
use crate::gangs::{Gang, GangAi};
use crate::health::Health;
use crate::night::DayLight;
use crate::npc::Walker;
use crate::player::Sneak;
use crate::vehicles::{CarType, CurrentCar, Kind};

/// FiraSans-Bold.ttf (OFL, см. game/fonts/FiraSans-License.txt): латиница, цифры и кириллица.
/// emoji-icon-font.ttf их не содержит, поэтому текст HUD с ним был невидим.
const HUD_FONT: &[u8] = include_bytes!("../fonts/FiraSans-Bold.ttf");

/// say(t) в state.js:13: текст в #toast, opacity 1, скрытие через 2.2 с.
#[derive(Resource, Default)]
pub struct Toast {
    pub text: String,
    pub t: f32,
}

/// Очередь say() из игровых систем: (текст). Разбирается в hud_step.
#[derive(Resource, Default)]
pub struct ToastQueue(pub Vec<String>);

/// say() в state.js — игровые системы кладут текст, HUD показывает 2.2 с.
pub fn say(q: &mut ToastQueue, t: impl Into<String>) {
    q.0.push(t.into());
}

#[derive(Component)]
struct CashHud;

#[derive(Component)]
struct ClkHud;

#[derive(Component)]
struct SpdHud;

#[derive(Component)]
struct ToastHud;

/// Строка стелса по центру сверху (sthEl, stealth.js:372-404) с текущей прозрачностью.
#[derive(Component)]
struct SthHud {
    op: f32,
}

/// Верхняя строка HUD: #cash слева, #clk рядом (index.html:109-112).
fn spawn_hud(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = fonts.add(Font::from_bytes(HUD_FONT.to_vec()));
    let mk = |font: Handle<Font>| TextFont {
        font: bevy::text::FontSource::Handle(font.clone()),
        font_size: bevy::text::FontSize::Px(20.0),
        ..default()
    };
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(12.0),
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                CashHud,
                Text::new("$200"),
                mk(font.clone()),
                TextColor(Color::WHITE),
            ));
            p.spawn((
                ClkHud,
                Text::new("00:00"),
                mk(font.clone()),
                TextColor(Color::srgba_u8(255, 255, 255, 200)),
            ));
        });
    // #spd — спидометр внизу по центру (islands.js:126, stealth.js:633).
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(14.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((
            SpdHud,
            Text::new(""),
            mk(font.clone()),
            TextColor(Color::WHITE),
        ));
    // #toast — всплывающие сообщения по центру.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(30.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((
            ToastHud,
            Text::new(""),
            mk(font.clone()),
            TextColor(Color::WHITE),
        ));
    // sthEl — строка стелса под верхним рядом (top 40px, stealth.js:372-377).
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(40.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_child((
            SthHud { op: 0.0 },
            Text::new(""),
            mk(font.clone()),
            TextColor(Color::WHITE),
        ));
}

/// Строка стелса из ган-обёртки gunStep (stealth.js:385-405): максимальный st
/// среди бандитов в 70 м (d2 < 4900) плюс режим скрытности; плавная прозрачность.
fn stealth_hud(
    time: Res<Time>,
    mode: Res<PlayMode>,
    sneak: Res<Sneak>,
    gangs: Query<(&Transform, &Walker, &Gang, &GangAi)>,
    players: Query<&Transform, With<Player>>,
    mut sth_q: Query<(&mut Text, &mut TextColor, &mut SthHud)>,
) {
    let Ok((mut text, mut color, mut state)) = sth_q.single_mut() else {
        return;
    };
    let mut st = 0u8;
    if let Ok(pt) = players.single() {
        let (px, pz) = (pt.translation.x, pt.translation.z);
        for (t, n, _, ai) in gangs.iter() {
            if n.dead > 0.0 || ai.st <= st {
                continue;
            }
            let (dx, dz) = (t.translation.x - px, t.translation.z - pz);
            if dx * dx + dz * dz < 4900.0 {
                st = ai.st;
            }
        }
    }
    let sneak_on = sneak.0 && *mode == PlayMode::Walk;
    let (t, col) = match st {
        2 => ("ТЕБЯ ЗАМЕТИЛИ", Color::srgba_u8(255, 90, 90, 255)),
        1 => ("Подозревают...", Color::srgba_u8(255, 216, 74, 255)),
        _ if sneak_on => ("Крадёшься", Color::srgba_u8(159, 216, 255, 255)),
        _ => ("", Color::WHITE),
    };
    **text = t.to_string();
    // CSS transition .2s ≈ экспоненциальное сглаживание с коэффициентом 5/с.
    state.op += ((if t.is_empty() { 0.0 } else { 1.0 }) - state.op) * (time.delta_secs() * 5.0).min(1.0);
    let s = col.to_srgba();
    color.0 = Color::srgba(s.red, s.green, s.blue, state.op);
}

/// setCash в state.js:9.
fn hud_step(
    time: Res<Time>,
    game_time: Res<GameTime>,
    light: Res<DayLight>,
    cash: Res<Cash>,
    health: Res<Health>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    cars: Query<(&CarType, &Vehicle)>,
    mut toast_q: ResMut<ToastQueue>,
    mut toast: ResMut<Toast>,
    mut texts: ParamSet<(
        Query<&mut Text, With<CashHud>>,
        Query<&mut Text, With<ClkHud>>,
        Query<&mut Text, With<SpdHud>>,
        Query<&mut Text, With<ToastHud>>,
    )>,
) {
    // Часы из speed-fov.js:81-89: tod * 24 -> hh:mm.
    let h = game_time.time_of_day * 24.0;
    let hh = h as i32;
    let mm = ((h % 1.0) * 60.0) as i32;
    if let Ok(mut t) = texts.p1().single_mut() {
        **t = format!("{:02}:{:02}", hh.clamp(0, 59), mm.clamp(0, 59));
    }
    if let Ok(mut t) = texts.p0().single_mut() {
        **t = format!("${}", cash.0);
    }
    // Спидометр: T.n · км/ч в машине, высота для вертолёта (islands.js:126).
    if let Ok(mut t) = texts.p2().single_mut() {
        if *mode == PlayMode::Drive {
            if let Some(e) = cur.0 {
                if let Ok((ty, v)) = cars.get(e) {
                    **t = if matches!(ty.kind, Kind::Heli) {
                        format!("{} · {} м · {} км/ч", ty.name, v.v as i32, (v.v.abs() * 3.6) as i32)
                    } else {
                        format!("{} · {} км/ч", ty.name, (v.v.abs() * 3.6) as i32)
                    };
                }
            }
        } else {
            **t = String::new();
        }
    }
    // say(): показ 2.2 с, затем скрытие.
    toast.t -= time.delta_secs();
    if let Some(next) = toast_q.0.pop() {
        toast.text = next;
        toast.t = 2.2;
    }
    if let Ok(mut t) = texts.p3().single_mut() {
        **t = if toast.t > 0.0 { toast.text.clone() } else { String::new() };
    }
    let _ = (&health, &light);
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Toast>()
            .init_resource::<ToastQueue>()
            .add_systems(Startup, spawn_hud)
            .add_systems(Update, hud_step.in_set(LoopSet::Camera))
            .add_systems(Update, stealth_hud.in_set(LoopSet::Camera).after(hud_step));
    }
}
