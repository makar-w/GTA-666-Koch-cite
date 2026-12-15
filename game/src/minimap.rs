use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::asset::RenderAssetUsages;

use crate::core::{LoopSet, PlayMode, Vehicle, Player};
use crate::vehicles::{CarType, CurrentCar, Kind};
use crate::world::{on_dk, WorldMap, CELL, N, RD, WS};

/// MML = 120, MMSZ = 1024 (minimap.js:3,37).
const MML: u32 = 120;
const MMSZ: u32 = 1024;

/// ZC в minimap.js:4-13 — цвета зон на карте.
fn zone_color(t: u8) -> Option<[u8; 3]> {
    Some(match t {
        b't' => [74, 83, 114],
        b'b' => [216, 199, 138],
        b'h' => [63, 122, 58],
        b'i' => [74, 74, 80],
        b'p' => [46, 122, 58],
        b'g' => [58, 106, 58],
        b'd' => [216, 180, 106],
        b'm' => [90, 95, 120],
        _ => return None,
    })
}

/// mmCol в minimap.js:40-54: цвет точки базовой карты.
fn mm_col(world: &WorldMap, x: f32, z: f32) -> [u8; 3] {
    let t = world.zone_at(x, z);
    if t == b'u' {
        return if on_dk(z) { [43, 46, 58] } else { [11, 93, 143] };
    }
    let v = world.lf(x, z);
    if v >= 0.28 {
        if t == b'k' || v < 0.4 {
            return [232, 216, 160];
        }
        if x % CELL >= RD && z % CELL >= RD {
            if let Some(c) = zone_color(t) {
                return c;
            }
        }
        return [43, 46, 58];
    }
    if world.lfs(x, z) >= 0.3 {
        [79, 112, 64]
    } else {
        [11, 93, 143]
    }
}

/// mmBase в minimap.js:56-97: полная карта 1024x1024 запекается на старте.
fn bake_base(world: &WorldMap) -> Image {
    let mut px = vec![0u8; (MMSZ * MMSZ * 4) as usize];
    let sc = WS / MMSZ as f32;
    for r in 0..MMSZ as usize {
        let z = (r as f32 + 0.5) * sc;
        for c in 0..MMSZ as usize {
            let x = (c as f32 + 0.5) * sc;
            let col = mm_col(world, x, z);
            let o = (r * MMSZ as usize + c) * 4;
            px[o] = col[0];
            px[o + 1] = col[1];
            px[o + 2] = col[2];
            px[o + 3] = 255;
        }
    }
    Image::new(
        Extent3d {
            width: MMSZ,
            height: MMSZ,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Ресурс с хэндлом базовой карты и окном вида (MV в minimap.js:15-19).
#[derive(Resource)]
struct MiniMapState {
    base: Handle<Image>,
    /// Окно 120x120, обновляется каждый кадр.
    view: Handle<Image>,
    cx: f32,
    cz: f32,
    k: f32,
}

/// drawMap в minimap.js:195: окно карты из базовой текстуры + дороги + блипы.
#[allow(clippy::too_many_arguments)]
fn minimap_step(
    mut st: ResMut<MiniMapState>,
    world: Res<WorldMap>,
    mode: Res<PlayMode>,
    cur: Res<CurrentCar>,
    time: Res<Time>,
    players: Query<&Transform, With<Player>>,
    cars: Query<(&Transform, &CarType, &Vehicle), Without<Player>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(pt) = players.single() else { return };
    // MV.cx/cz = P; tk = 60/(120 + dv*140); MV.k += (tk - MV.k) * .06.
    let dv = if *mode == PlayMode::Drive {
        cur.0.and_then(|e| cars.get(e).ok()).map_or(0.0, |(_, _, v)| (v.v.abs() / 45.0).min(1.0))
    } else {
        0.0
    };
    let tk = 60.0 / (120.0 + dv * 140.0);
    st.k += (tk - st.k) * (0.06 * time.delta_secs() * 60.0).min(1.0);
    st.cx = pt.translation.x;
    st.cz = pt.translation.z;
    let (cx, cz, k) = (st.cx, st.cz, st.k);

    let Some(base) = images.get(&st.base) else { return };
    let Some(base_px) = base.data.as_deref() else { return };
    let sc = WS / MMSZ as f32;

    // Окно 120x120.
    let mut px = vec![0u8; (MML * MML * 4) as usize];
    let put = |px: &mut [u8], c: i32, r: i32, col: [u8; 3]| {
        if c >= 0 && r >= 0 && c < MML as i32 && r < MML as i32 {
            let o = ((r as u32 * MML + c as u32) * 4) as usize;
            px[o] = col[0];
            px[o + 1] = col[1];
            px[o + 2] = col[2];
            px[o + 3] = 255;
        }
    };
    for r in 0..MML as i32 {
        for c in 0..MML as i32 {
            let wx = cx + (c as f32 - 60.0) / k;
            let wz = cz + (r as f32 - 60.0) / k;
            let bc = ((wx / sc) as isize).clamp(0, MMSZ as isize - 1) as usize;
            let br = ((wz / sc) as isize).clamp(0, MMSZ as isize - 1) as usize;
            let o = (br * MMSZ as usize + bc) * 4;
            put(&mut px, c, r, [base_px[o], base_px[o + 1], base_px[o + 2]]);
        }
    }
    // Дороги поверх: полосы CELL-сетки на суше (блок cellLand в drawMap).
    let h = 60.0 / k + CELL;
    let i0 = ((cx - h) / CELL).floor().max(0.0) as i32;
    let i1 = ((cx + h) / CELL).floor().min((N - 1) as f32) as i32;
    let j0 = ((cz - h) / CELL).floor().max(0.0) as i32;
    let j1 = ((cz + h) / CELL).floor().min((N - 1) as f32) as i32;
    let road_w = (CELL * k + 0.6) as i32;
    let rdk = (RD * k) as i32;
    let inner_w = ((CELL - RD) * k + 0.3) as i32;
    for i in i0..=i1 {
        for j in j0..=j1 {
            let t = world.zone_at(i as f32 * CELL + 1.0, j as f32 * CELL + 1.0);
            let land = t != b'u'
                && t != b'k'
                && t != b'.'
                && t != b's'
                && world.lf(i as f32 * CELL, j as f32 * CELL) >= 0.4;
            if !land {
                continue;
            }
            let x0 = (60.0 + (i as f32 * CELL - cx) * k) as i32;
            let y0 = (60.0 + (j as f32 * CELL - cz) * k) as i32;
            for dy in -1..=road_w {
                for dx in -1..=road_w {
                    put(&mut px, x0 + dx, y0 + dy, [43, 46, 58]);
                }
            }
            if let Some(zc) = zone_color(t) {
                for dy in 0..=inner_w {
                    for dx in 0..=inner_w {
                        put(&mut px, x0 + rdk + dx, y0 + rdk + dy, zc);
                    }
                }
            }
        }
    }
    // Блипы: вертолёты и катера #8fb3ff квадратами 5x5, игрок — белая точка.
    for (t, ty, _) in cars.iter() {
        if matches!(ty.kind, Kind::Heli | Kind::Boat) {
            let bx = (60.0 + (t.translation.x - cx) * k) as i32;
            let by = (60.0 + (t.translation.z - cz) * k) as i32;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    put(&mut px, bx + dx, by + dy, [0x8f, 0xb3, 0xff]);
                }
            }
        }
    }
    let pcx = 60i32;
    let pcz = 60i32;
    for dy in -2..=2 {
        for dx in -2..=2 {
            put(&mut px, pcx + dx, pcz + dy, [255, 255, 255]);
        }
    }

    if let Some(mut img) = images.get_mut(&st.view) {
        img.data = Some(px);
    }
}

/// Панель 120x120 в левом верхнем углу (#mm в index.html:45,117).
fn spawn_minimap(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    world: Res<WorldMap>,
) {
    let base = images.add(bake_base(&world));
    let view = images.add(Image::new(
        Extent3d {
            width: MML,
            height: MML,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8; (MML * MML * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                right: Val::Px(8.0),
                width: Val::Px(MML as f32),
                height: Val::Px(MML as f32),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.45)),
            BackgroundColor(Color::srgb_u8(0x11, 0x11, 0x11)),
        ))
        .with_child((
            ImageNode::new(view.clone()),
            Node::default(),
        ));
    commands.insert_resource(MiniMapState {
        base,
        view,
        cx: 370.0,
        cz: 370.0,
        k: 0.5,
    });
}

pub struct MiniMapPlugin;

impl Plugin for MiniMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_minimap)
            .add_systems(Update, minimap_step.in_set(LoopSet::Camera));
    }
}
