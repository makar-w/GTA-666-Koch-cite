use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use bevy::asset::uuid_handle;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

use crate::core::{GameTime, LoopSet, Player};
use crate::world::Rng;

// Время суток (envStep0 из js/graphics/speed-fov.js, NIGHT и LON из js/graphics/postfx.js)
// и ночное свечение фонарей и неона (gfxBuildGlow из js/graphics/night.js).
// Points с ShaderMaterial заменены billboard-квадами с аддитивным unlit-материалом:
// размер точки aS * uSc / d пикселей на расстоянии d в мире равен ровно aS метрам.
// TODO: ограничение 140 px, затухание clamp(1 - (d - 150) / 170) и smoothstep(1, 9, d),
// световые пятна фонарей на земле (pm), PointLight у ближайших фонарей, цвет неба и солнца от k.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlowKind {
    /// aT = 0: яркость uOn (LON).
    Lamp,
    /// aT = 1: яркость mix(.25, 1, uNight).
    Neon,
}

/// Элемент GLW / lampsP: позиция, цвет, размер aS.
#[derive(Clone, Copy, Debug)]
pub struct GlowPoint {
    pub pos: Vec3,
    pub color: [f32; 3],
    pub size: f32,
    pub kind: GlowKind,
}

impl GlowPoint {
    /// Фонарь из lampsP: высота 7.25, цвет (1, .76, .42), размер 3.
    pub fn lamp(p: Vec2) -> Self {
        Self { pos: Vec3::new(p.x, 7.25, p.y), color: [1.0, 0.76, 0.42], size: 3.0, kind: GlowKind::Lamp }
    }

    /// glowAdd(x, y, z, c, 24, 1) из neon() в buildings.js.
    pub fn neon(pos: Vec3, color: [f32; 3]) -> Self {
        Self { pos, color, size: 24.0, kind: GlowKind::Neon }
    }
}

/// Все точки свечения, которые собрал мир (buildings.rs).
#[derive(Resource, Default)]
pub struct GlowPoints(pub Vec<GlowPoint>);

/// Материалы фасадов (bm в buildings.js): emissiveIntensity = .05 + (1 - k) * .9 из envStep0.
#[derive(Resource, Default)]
pub struct FacadeMaterials(pub Vec<Handle<StandardMaterial>>);

/// lampM из buildings.js: lampM.color.copy(lampOff).lerp(lampOn, 1 - k) в envStep0.
#[derive(Resource, Default)]
pub struct LampMaterial(pub Option<Handle<StandardMaterial>>);

// lampOff и lampOn из js/graphics/sky.js.
const LAMP_OFF: u32 = 0x777777;
const LAMP_ON: u32 = 0xffd27a;

fn update_lamp_material(
    light: Res<DayLight>,
    lamp: Res<LampMaterial>,
    mut last: Local<Option<f32>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(h) = &lamp.0 else {
        return;
    };
    let t = 1.0 - light.k;
    if let Some(prev) = *last {
        if (prev - t).abs() < 0.002 {
            return;
        }
    }
    *last = Some(t);
    let c = lerp3(rgb_hex(LAMP_OFF), rgb_hex(LAMP_ON), t);
    if let Some(mut m) = materials.get_mut(h) {
        m.base_color = Color::srgb(c[0], c[1], c[2]);
    }
}

/// sunM из js/world/sky-basic.js.
#[derive(Component)]
struct SunDisc;

/// moonM из js/world/sky-basic.js.
#[derive(Component)]
struct MoonDisc;

/// sunM: SphereGeometry(14, 16, 12) 0xffe9a0, moonM: SphereGeometry(9, 14, 10) 0xdde6ff, обе fog: false.
/// TODO: ореол sunSp (190x190, аддитивный) и облака из js/graphics/sky.js.
fn spawn_sun_moon(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let sun = rgb_hex(0xffe9a0);
    let moon = rgb_hex(0xdde6ff);
    commands.spawn((
        SunDisc,
        Mesh3d(meshes.add(Sphere::new(14.0).mesh().uv(16, 12))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(sun[0], sun[1], sun[2]),
            unlit: true,
            fog_enabled: false,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        MoonDisc,
        Mesh3d(meshes.add(Sphere::new(9.0).mesh().uv(14, 10))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(moon[0], moon[1], moon[2]),
            unlit: true,
            fog_enabled: false,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Позиция и видимость sunM/moonM из envStep0 (js/graphics/speed-fov.js).
fn update_sun_moon(
    game_time: Res<GameTime>,
    cameras: Query<&Transform, (With<Camera3d>, Without<SunDisc>, Without<MoonDisc>)>,
    mut suns: Query<(&mut Transform, &mut Visibility), (With<SunDisc>, Without<MoonDisc>)>,
    mut moons: Query<(&mut Transform, &mut Visibility), (With<MoonDisc>, Without<SunDisc>)>,
) {
    let Ok(cam) = cameras.single() else {
        return;
    };
    let c = cam.translation;
    let ang = (game_time.time_of_day - 0.25) * TAU;
    let e = ang.sin();
    let off = Vec3::new(ang.cos() * 320.0, e * 320.0, 120.0);
    if let Ok((mut t, mut vis)) = suns.single_mut() {
        t.translation = c + off;
        *vis = if e > -0.15 { Visibility::Inherited } else { Visibility::Hidden };
    }
    if let Ok((mut t, mut vis)) = moons.single_mut() {
        t.translation = c - off;
        *vis = if e < 0.15 { Visibility::Inherited } else { Visibility::Hidden };
    }
}

// Шейдер неба skyDome из js/graphics/postfx.js, встроен в бинарник: trunk не копирует ассеты.
const SKY_SHADER: Handle<Shader> = uuid_handle!("5b1d7c3e-8a42-4f6e-9c1b-2d7e4a9f0c61");

/// skyU из postfx.js, упакованный в vec4.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct SkyUniform {
    pub top: Vec4,
    pub hor: Vec4,
    pub sun: Vec4,
    pub glow: Vec4,
    pub cam: Vec4,
    /// x = uK, y = uT, z = uDusk, w = uNight.
    pub params: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub u: SkyUniform,
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SKY_SHADER)
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    /// side: BackSide и depthWrite: false.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        if let Some(ds) = descriptor.depth_stencil.as_mut() {
            ds.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

#[derive(Component)]
struct SkyDome;

/// skyDome = Mesh(SphereGeometry(480, 24, 16), ShaderMaterial).
fn spawn_sky_dome(
    mut commands: Commands,
    mut shaders: ResMut<Assets<Shader>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let _ = shaders.insert(SKY_SHADER.id(), Shader::from_wgsl(include_str!("shaders/sky.wgsl"), "shaders/sky.wgsl"));
    commands.spawn((
        SkyDome,
        Mesh3d(meshes.add(Sphere::new(480.0).mesh().uv(24, 16))),
        MeshMaterial3d(materials.add(SkyMaterial::default())),
        Transform::default(),
    ));
}

fn v4(c: [f32; 3]) -> Vec4 {
    Vec4::new(c[0], c[1], c[2], 0.0)
}

/// skyFx(e, k, dusk, ang) и skyDome.position.copy(cam.position).
fn update_sky_dome(
    game_time: Res<GameTime>,
    clear: Res<ClearColor>,
    cameras: Query<&Transform, (With<Camera3d>, Without<SkyDome>)>,
    mut domes: Query<(&mut Transform, &MeshMaterial3d<SkyMaterial>), With<SkyDome>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let Ok(cam) = cameras.single() else {
        return;
    };
    let Ok((mut t, mat)) = domes.single_mut() else {
        return;
    };
    t.translation = cam.translation;

    let ang = (game_time.time_of_day - 0.25) * TAU;
    let e = ang.sin();
    let k = (e * 3.0 + 0.35).clamp(0.0, 1.0);
    let er = e / 0.22;
    let dusk = (-(er * er)).exp();
    let night = (1.0 - k * 1.5).clamp(0.0, 1.0);

    // uTop: setRGB(.008, .01, .035).lerp(_tD, k).lerp(_tS, dusk * .5)
    let top = lerp3(lerp3([0.008, 0.01, 0.035], rgb_hex(0x2a74d9), k), rgb_hex(0x4a3a7a), dusk * 0.5);
    let hor = clear.0.to_srgba();
    let (sun, glow) = if e > -0.08 {
        let g = lerp3([1.0, 0.86, 0.62], [1.0, 0.5, 0.25], dusk * 0.8);
        let s = (e * 3.0 + 0.5).clamp(0.0, 1.0);
        ([ang.cos() * 320.0, e * 320.0, 120.0], [g[0] * s, g[1] * s, g[2] * s])
    } else {
        ([-ang.cos() * 320.0, -e * 320.0, -120.0], [0.45 * 0.3, 0.55 * 0.3, 0.3])
    };

    let Some(mut m) = materials.get_mut(&mat.0) else {
        return;
    };
    m.u = SkyUniform {
        top: v4(top),
        hor: v4([hor.red, hor.green, hor.blue]),
        sun: v4(sun),
        glow: v4(glow),
        cam: cam.translation.extend(0.0),
        params: Vec4::new(k, game_time.elapsed, dusk, night),
    };
}

// Облака и ореол солнца из js/graphics/sky.js (skyFxCl).
// Погода wxK (stars-rain.js) затемняет облака и ослабляет ореол.

/// _blob: радиальный градиент от r = 4 до r = 62, стопы 1, .55 (на .45) и 0.
fn blob_alpha(x: usize, y: usize) -> f32 {
    let (u, v) = (x as f32 + 0.5 - 64.0, y as f32 + 0.5 - 64.0);
    let t = (((u * u + v * v).sqrt() - 4.0) / 58.0).clamp(0.0, 1.0);
    if t < 0.45 { 1.0 - 0.45 * t / 0.45 } else { 0.55 * (1.0 - (t - 0.45) / 0.55) }
}

/// premultiplied = true: rgb умножен на альфу, для аддитивного ореола.
fn blob_image(premultiplied: bool) -> Image {
    const S: usize = 128;
    let mut data = Vec::with_capacity(S * S * 4);
    for y in 0..S {
        for x in 0..S {
            let b = (blob_alpha(x, y) * 255.0).round() as u8;
            let c = if premultiplied { b } else { 255 };
            data.extend_from_slice(&[c, c, c, b]);
        }
    }
    let mut image = Image::new(
        Extent3d { width: S as u32, height: S as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

/// Спрайт облака из CLD: исходная позиция userData.o, высота и размер.
#[derive(Component)]
struct Cloud {
    origin: Vec2,
    y: f32,
    size: Vec2,
}

/// sunSp из sky.js.
#[derive(Component)]
struct SunHalo;

/// Общий материал облаков: в skyFxCl у всех CLD одинаковые цвет и opacity.
#[derive(Resource)]
struct CloudMaterial(Handle<StandardMaterial>);

fn spawn_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let blob = images.add(blob_image(false));
    // SpriteMaterial({ map: _blob, transparent, opacity: .6, depthWrite: false, fog: false }).
    let mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.6),
        base_color_texture: Some(blob),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let mut rng = Rng(0x7f4a_7c15);
    for _ in 0..34 {
        let cx = rng.range(-420.0, 420.0);
        let cz = rng.range(-420.0, 420.0);
        let cy = rng.range(130.0, 170.0);
        let n = 4 + ((rng.next() * 4.0) as usize).min(3);
        let sz = rng.range(70.0, 130.0);
        for _ in 0..n {
            let qx = cx + rng.range(-1.0, 1.0) * sz * 0.7;
            let qz = cz + rng.range(-1.0, 1.0) * sz * 0.35;
            let sx = sz * rng.range(0.8, 1.3);
            let sy = sz * rng.range(0.35, 0.5);
            let y = cy + rng.range(-4.0, 4.0);
            commands.spawn((
                Cloud { origin: Vec2::new(qx, qz), y, size: Vec2::new(sx, sy) },
                Mesh3d(quad.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(qx, y, qz).with_scale(Vec3::new(sx, sy, 1.0)),
            ));
        }
    }
    commands.insert_resource(CloudMaterial(mat));

    // sunSp: SpriteMaterial 0xffe9b0, AdditiveBlending, scale 190x190.
    let halo_tex = images.add(blob_image(true));
    let hc = rgb_hex(0xffe9b0);
    commands.spawn((
        SunHalo,
        Mesh3d(quad),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(hc[0], hc[1], hc[2]),
            base_color_texture: Some(halo_tex),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        })),
        Transform::default().with_scale(Vec3::new(190.0, 190.0, 1.0)),
        Visibility::Hidden,
    ));
}

/// skyFxCl(dt): дрейф, перенос по сетке 840 м, цвет и прозрачность облаков, ореол солнца.
fn update_clouds(
    time: Res<Time>,
    game_time: Res<GameTime>,
    cloud_mat: Option<Res<CloudMaterial>>,
    weather: Res<Weather>,
    mut cw: Local<f32>,
    players: Query<&Transform, (With<Player>, Without<Cloud>, Without<SunHalo>)>,
    cameras: Query<&Transform, (With<Camera3d>, Without<Cloud>, Without<SunHalo>, Without<Player>)>,
    mut clouds: Query<(&Cloud, &mut Transform), Without<SunHalo>>,
    mut halos: Query<(&mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), (With<SunHalo>, Without<Cloud>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    *cw += time.delta_secs() * 4.0;
    let ang = (game_time.time_of_day - 0.25) * TAU;
    let e = ang.sin();
    let k = (e * 3.0 + 0.35).clamp(0.0, 1.0);
    let er = e / 0.22;
    let dusk = (-(er * er)).exp();
    // wxFx: ослабление действует только при wxK > .01.
    let wk = if weather.k > 0.01 { weather.k } else { 0.0 };
    let p = players.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);
    let rot = cameras.single().map(|t| t.rotation).unwrap_or(Quat::IDENTITY);

    // _cc.copy(_cNight).lerp(_cDay, k).lerp(_cDusk, dusk * .7), op = .15 + .5k + .2dusk.
    let dusk_c = rgb_hex(0xffa070);
    let cc = lerp3(lerp3(rgb_hex(0x1a2040), [1.0, 1.0, 1.0], k), dusk_c, dusk * 0.7);
    let op = (0.15 + 0.5 * k + 0.2 * dusk).min(1.0);
    if let Some(cm) = &cloud_mat {
        if let Some(mut m) = materials.get_mut(&cm.0) {
            // CLD[i].material.color.multiplyScalar(1 - .45 * wxK)
            let cs = 1.0 - 0.45 * wk;
            m.base_color = Color::srgba(cc[0] * cs, cc[1] * cs, cc[2] * cs, op);
        }
    }
    for (c, mut t) in &mut clouds {
        let x = (c.origin.x + *cw - p.x + 420.0).rem_euclid(840.0) - 420.0 + p.x;
        let z = (c.origin.y - p.z + 420.0).rem_euclid(840.0) - 420.0 + p.z;
        t.translation = Vec3::new(x, c.y, z);
        t.rotation = rot;
        t.scale = Vec3::new(c.size.x, c.size.y, 1.0);
    }

    if let Ok((mut t, mut vis, mat)) = halos.single_mut() {
        let sg = if e >= 0.0 { 1.0 } else { -1.0 };
        t.translation = Vec3::new(p.x + ang.cos() * sg * 380.0, e.abs().max(0.12) * 380.0, p.z + 230.0);
        t.rotation = rot;
        *vis = if e > -0.05 { Visibility::Inherited } else { Visibility::Hidden };
        // Аддитивный режим: opacity переносится в яркость цвета.
        // sunSp.material.opacity *= 1 - wxK
        let o = (0.25 + e * 2.0).clamp(0.0, 0.95) * (1.0 - wk);
        let c = lerp3(rgb_hex(0xffe9b0), dusk_c, dusk * 0.8);
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.base_color = Color::srgb(c[0] * o, c[1] * o, c[2] * o);
        }
    }
}

// Блики lens-flare из js/graphics/lens-flare.js.
// Погода: яркость бликов умножается на (1 - wxK), как в flares().

/// cfg из lens-flare.js: (t, размер, цвет).
const FLARE_CFG: [(f32, f32, u32); 5] = [
    (0.25, 26.0, 0xffd9a0),
    (0.45, 14.0, 0xff9a70),
    (0.62, 40.0, 0x9ad0ff),
    (0.8, 18.0, 0xffe6b0),
    (1.05, 60.0, 0xffb070),
];

#[derive(Component)]
struct Flare {
    t: f32,
    color: [f32; 3],
}

/// FLR: Sprite с _blob, AdditiveBlending, depthWrite: false, fog: false, opacity 0.
fn spawn_flares(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let tex = images.add(blob_image(true));
    for (t, sz, c) in FLARE_CFG {
        commands.spawn((
            Flare { t, color: rgb_hex(c) },
            Mesh3d(quad.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::BLACK,
                base_color_texture: Some(tex.clone()),
                alpha_mode: AlphaMode::Add,
                unlit: true,
                fog_enabled: false,
                cull_mode: None,
                ..default()
            })),
            Transform::default().with_scale(Vec3::new(sz, sz, 1.0)),
            Visibility::Hidden,
        ));
    }
}

/// flares(): позиция бликов вдоль линии солнце-взгляд и прозрачность от угла к sunSp.
fn update_flares(
    game_time: Res<GameTime>,
    weather: Res<Weather>,
    cameras: Query<&Transform, (With<Camera3d>, Without<Flare>, Without<SunHalo>)>,
    halos: Query<(&Transform, &Visibility), (With<SunHalo>, Without<Flare>)>,
    mut flares: Query<
        (&Flare, &mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>),
        (Without<SunHalo>, Without<Camera3d>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (Ok(cam), Ok((halo, halo_vis))) = (cameras.single(), halos.single()) else {
        return;
    };
    let ff = cam.forward().as_vec3();
    let fd = (halo.translation - cam.translation).normalize_or_zero();
    let e = ((game_time.time_of_day - 0.25) * TAU).sin();
    // sunMat.opacity = clamp(.25 + e * 2, 0, .95) из skyFxCl.
    let halo_op = (0.25 + e * 2.0).clamp(0.0, 0.95);
    let shown = if *halo_vis == Visibility::Hidden { 0.0 } else { 1.0 };
    // В wxFx opacity ореола уже умножена на (1 - wxK), а flares() умножает ещё на (1 - wxK).
    let wk = if weather.k > 0.01 { weather.k } else { 0.0 };
    let halo_op = halo_op * (1.0 - wk);
    let a = ((ff.dot(fd) - 0.82) / 0.15).clamp(0.0, 1.0)
        * shown
        * (halo_op * 1.3).clamp(0.0, 1.0)
        * (1.0 - weather.k);
    for (f, mut t, mut vis, mat) in &mut flares {
        if !(a > 0.01) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        t.translation = fd.lerp(ff, f.t * 1.1).normalize_or_zero() * 300.0 + cam.translation;
        t.rotation = cam.rotation;
        // Аддитивный режим: opacity переносится в яркость цвета.
        let o = a * (0.08 + 0.12 * (1.0 - (f.t - 0.5).abs()));
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.base_color = Color::srgb(f.color[0] * o, f.color[1] * o, f.color[2] * o);
        }
    }
}

// Дождь wxRain из js/graphics/stars-rain.js: LineSegments из 1800 капель.
// TODO: звёзды wxStars (1400 точек, opacity nk * (1 - .9 * wxK)), молнии (lightning.js), звук дождя.

const RAIN_COLOR: u32 = 0xbfd4ff;

#[derive(Component)]
struct Rain {
    pts: Vec<[f32; 3]>,
}

/// wxStars in stars-rain.js:1-24 — 1400 points on a 480 m dome around the player.
#[derive(Component)]
struct Stars;

/// wxLightning in lightning.js: a 10-segment jagged bolt, rebuilt per strike.
#[derive(Component)]
struct Bolt;

fn spawn_rain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut rng = Rng(0x6c8e_9cf5);
    let mut pts = Vec::with_capacity(3600);
    for _ in 0..1800 {
        let x = rng.range(-35.0, 35.0);
        let y = rng.range(0.0, 40.0);
        let z = rng.range(-35.0, 35.0);
        pts.push([x, y, z]);
        pts.push([x - 0.15, y - 1.1, z]);
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::LineList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pts.clone());
    let c = rgb_hex(RAIN_COLOR);
    // wxStars: dome of 1400 points, size 2.2 px, opacity driven per frame.
    let mut star_pts = Vec::with_capacity(1400);
    for _ in 0..1400 {
        let a = rng.next() * 6.283;
        let cos_b = rng.next() * 0.95 + 0.05;
        let sin_br = (1.0 - cos_b * cos_b).sqrt() * 480.0;
        star_pts.push([sin_br * a.cos(), cos_b * 480.0, sin_br * a.sin()]);
    }
    let mut star_mesh = Mesh::new(bevy::mesh::PrimitiveTopology::PointList, RenderAssetUsages::RENDER_WORLD);
    star_mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, star_pts);
    // Молния: 10 сегментов (30 вершин), геометрия перезаполняется при ударе.
    let bolt_mesh = Mesh::new(bevy::mesh::PrimitiveTopology::LineStrip, RenderAssetUsages::default());
    commands.spawn((
        Stars,
        Mesh3d(meshes.add(star_mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 1.0, 1.0, 0.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            fog_enabled: false,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        Bolt,
        Mesh3d(meshes.add(bolt_mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0xe8 as f32 / 255.0, 0xef as f32 / 255.0, 0xff as f32 / 255.0, 0.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            fog_enabled: false,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
    // LineBasicMaterial 0xbfd4ff, transparent, opacity 0, fog: false, depthWrite: false.
    commands.spawn((
        Rain { pts },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(c[0], c[1], c[2], 0.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            fog_enabled: false,
            ..default()
        })),
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// wxFx про звёзды: opacity nk * (1 - .9 * wxK), позиция у игрока, видимость ночью.
fn update_stars(
    weather: Res<Weather>,
    light: Res<DayLight>,
    players: Query<&Transform, (With<Player>, Without<Stars>)>,
    mut stars: Query<(&mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), With<Stars>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok((mut st, mut vis, mat)) = stars.single_mut() else { return };
    let Ok(pt) = players.single() else { return };
    // wxStM.opacity = nk * (1 - wxK * .9); nk — ночная яркость (1 - k).
    let nk = light.night;
    let op = nk * (1.0 - 0.9 * weather.k);
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.base_color = Color::srgba(1.0, 1.0, 1.0, op);
    }
    *vis = if op > 0.01 { Visibility::Inherited } else { Visibility::Hidden };
    // wxStars.position.set(P.x, 0, P.z).
    st.translation = Vec3::new(pt.translation.x, 0.0, pt.translation.z);
}

/// Молния из lightning.js: при wxK > .55 случайный удар — ломаная из 10 сегментов
/// в 120-260 м от игрока, вспышка ltF затухает 3.2/с, подсвечивает hemi и небо.
#[allow(clippy::too_many_arguments)]
fn lightning_step(
    time: Res<Time>,
    mut lt: ResMut<Lightning>,
    weather: Res<Weather>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    players: Query<&Transform, (With<Player>, Without<Bolt>)>,
    mut bolts: Query<(&mut Transform, &mut Visibility, &Mesh3d, &MeshMaterial3d<StandardMaterial>), With<Bolt>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ltrng: ResMut<LightningRng>,
) {
    let dt = time.delta_secs();
    let Ok(pt) = players.single() else { return };
    let (px, pz) = (pt.translation.x, pt.translation.z);
    #[allow(unused_assignments)]
    let mut flash = 0.0;
    if weather.k > 0.55 {
        lt.lt_t -= dt;
        if lt.lt_t <= 0.0 {
            lt.lt_t = ltrng.0.range(5.0, 16.0);
            lt.lt_f = 1.0;
            let a = ltrng.0.next() * 6.283;
            let r = ltrng.0.range(120.0, 260.0);
            let z = pz + a.sin() * r;
            let mut bpx = px + a.cos() * r;
            let mut bpy = 190.0f32;
            let let_pts = Vec::with_capacity(30);
            let mut pts = let_pts;
            for _ in 0..9 {
                pts.push([bpx, bpy, z]);
                bpx += ltrng.0.range(-14.0, 14.0);
                bpy -= 24.0 + ltrng.0.range(0.0, 6.0);
            }
            pts.push([bpx, 0.0, z]);
            lt.bolt_pts = pts;
            lt.bolt_dirty = true;
            // thunder(r / 340) — аудио-этап.
        }
    }
    if lt.lt_f > 0.0 {
        lt.lt_f -= dt * 3.2;
        if lt.lt_f < 0.0 {
            lt.lt_f = 0.0;
        }
        // fl = ltF > .5 && ltF < .62 ? .35 : ltF — двойная вспышка.
        flash = if lt.lt_f > 0.5 && lt.lt_f < 0.62 { 0.35 } else { lt.lt_f };
        // hemi.intensity += 2.4 * fl — прибавка к фоновому свету.
        ambient.brightness += 2.4 * flash * 80.0 / 1.1;
        // skyC.lerp(_cDay, .55 * fl) и fog.color = skyC — небо и туман белеют.
        let day = rgb_hex(SKY_DAY);
        let c = clear.0.to_srgba();
        let t = (0.55 * flash).min(1.0);
        clear.0 = Color::srgb(c.red + (day[0] - c.red) * t, c.green + (day[1] - c.green) * t, c.blue + (day[2] - c.blue) * t);
    }
    let Ok((mut bt, mut vis, mesh, mat)) = bolts.single_mut() else { return };
    let op = if lt.lt_f > 0.2 { (lt.lt_f * 1.6).min(1.0) } else { 0.0 };
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.base_color = Color::srgba(0xe8 as f32 / 255.0, 0xef as f32 / 255.0, 0xff as f32 / 255.0, op);
    }
    *vis = if op > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
    // Перестройка ломаной после удара (ltAttr.needsUpdate в JS).
    if lt.bolt_dirty {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, lt.bolt_pts.clone());
        }
        lt.bolt_dirty = false;
    }
    // Позиция болта — у игрока (геометрия уже в мировых координатах, сдвиг не нужен).
    let _ = &mut bt;
}

/// Часть wxFx про дождь: прозрачность, видимость, позиция у игрока и падение капель.
fn update_rain(
    time: Res<Time>,
    weather: Res<Weather>,
    players: Query<&Transform, (With<Player>, Without<Rain>)>,
    mut rains: Query<
        (&mut Rain, &mut Transform, &mut Visibility, &Mesh3d, &MeshMaterial3d<StandardMaterial>),
        Without<Player>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok((mut rain, mut t, mut vis, mesh, mat)) = rains.single_mut() else {
        return;
    };
    // wxRnM.opacity = .4 * min(1, wxK * 2)
    let c = rgb_hex(RAIN_COLOR);
    if let Some(mut m) = materials.get_mut(&mat.0) {
        m.base_color = Color::srgba(c[0], c[1], c[2], 0.4 * (weather.k * 2.0).min(1.0));
    }
    if weather.k <= 0.02 {
        *vis = Visibility::Hidden;
        return;
    }
    *vis = Visibility::Inherited;
    if let Ok(p) = players.single() {
        t.translation = p.translation + Vec3::Y;
    }
    let f = time.delta_secs() * 38.0;
    for seg in rain.pts.chunks_exact_mut(2) {
        let mut y1 = seg[0][1] - f;
        let mut y2 = seg[1][1] - f;
        if y1 < -4.0 {
            y1 += 44.0;
            y2 += 44.0;
        }
        seg[0][1] = y1;
        seg[1][1] = y2;
    }
    if let Some(mut m) = meshes.get_mut(&mesh.0) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, rain.pts.clone());
    }
}

pub fn facade_emissive(k: f32) -> f32 {
    0.05 + (1.0 - k) * 0.9
}

fn update_facades(
    light: Res<DayLight>,
    facades: Res<FacadeMaterials>,
    mut last: Local<Option<f32>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let em = facade_emissive(light.k);
    if let Some(prev) = *last {
        if (prev - em).abs() < 0.002 {
            return;
        }
    }
    *last = Some(em);
    for h in &facades.0 {
        if let Some(mut m) = materials.get_mut(h) {
            m.emissive = LinearRgba::rgb(em, em, em);
        }
    }
}

/// k, NIGHT и LON для текущего времени суток.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct DayLight {
    pub k: f32,
    pub night: f32,
    pub lamps_on: f32,
}

impl DayLight {
    pub fn from_tod(tod: f32) -> Self {
        let ang = (tod - 0.25) * TAU;
        let e = ang.sin();
        let k = (e * 3.0 + 0.35).clamp(0.0, 1.0);
        Self { k, night: (1.0 - k * 1.5).clamp(0.0, 1.0), lamps_on: ((0.6 - k) * 3.0).clamp(0.0, 1.0) }
    }
}

#[derive(Component)]
struct Glow {
    color: [f32; 3],
    size: f32,
    kind: GlowKind,
}

/// Последние применённые яркости, чтобы не трогать материалы каждый кадр.
#[derive(Resource, Default)]
struct GlowState {
    lamp: f32,
    neon: f32,
    init: bool,
}

pub struct NightPlugin;

impl Plugin for NightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GlowPoints>()
            .init_resource::<FacadeMaterials>()
            .init_resource::<LampMaterial>()
            .init_resource::<Weather>()
            .init_resource::<GlowState>()
            .insert_resource(DayLight::from_tod(GameTime::default().time_of_day))
            .add_systems(PostStartup, spawn_glow)
            .add_systems(Update, env_step.in_set(LoopSet::Environment))
            .add_systems(Update, (update_glow, face_camera).chain().after(env_step).in_set(LoopSet::Environment))
            .add_systems(Update, update_facades.after(env_step).in_set(LoopSet::Environment))
            .add_systems(Update, wx_step.after(env_step).in_set(LoopSet::Environment))
            .add_systems(Update, update_sky.after(wx_step).in_set(LoopSet::Environment))
            .add_systems(Update, update_lamp_material.after(env_step).in_set(LoopSet::Environment))
            .add_systems(Startup, spawn_sun_moon)
            .add_systems(Update, update_sun_moon.after(env_step).in_set(LoopSet::Environment))
            .add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .add_systems(Startup, spawn_sky_dome)
            .add_systems(Update, update_sky_dome.after(update_sky).in_set(LoopSet::Environment))
            .add_systems(Startup, spawn_clouds)
            .add_systems(Update, update_clouds.after(env_step).in_set(LoopSet::Environment))
            .add_systems(Startup, spawn_flares)
            .add_systems(Update, update_flares.after(update_clouds).in_set(LoopSet::Environment))
            .add_systems(Startup, spawn_rain)
            .add_systems(Update, update_rain.after(wx_step).in_set(LoopSet::Environment))
            .init_resource::<Lightning>()
            .init_resource::<LightningRng>()
            .add_systems(Update, update_stars.after(wx_step).in_set(LoopSet::Environment))
            .add_systems(Update, lightning_step.after(update_stars).in_set(LoopSet::Environment));
    }
}

/// tod = (tod + dt / 900) % 1 из envStep0.
fn env_step(time: Res<Time>, mut game_time: ResMut<GameTime>, mut light: ResMut<DayLight>) {
    game_time.time_of_day = (game_time.time_of_day + time.delta_secs() / 900.0).rem_euclid(1.0);
    *light = DayLight::from_tod(game_time.time_of_day);
}

// Цвета из js/world/sky.js: skyDay, skyNight, skyDusk.
const SKY_DAY: u32 = 0x79c7ff;
const SKY_NIGHT: u32 = 0x070614;
const SKY_DUSK: u32 = 0xff7a50;

fn rgb_hex(c: u32) -> [f32; 3] {
    [((c >> 16) & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, (c & 0xff) as f32 / 255.0]
}

/// THREE.Color.lerp: в r128 без управления цветом смешиваются sRGB-значения.
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Погода из js/graphics/stars-rain.js (wxFx): wxK плавно идёт к 1 во время дождя и к 0 без него.
/// TODO: сообщение say("Начался дождь" / "Дождь закончился"), звук дождя (гром в lightning.js — аудио-этап).
#[derive(Resource)]
pub struct Weather {
    pub k: f32,
    t: f32,
    on: bool,
    rng: Rng,
}

/// Состояние молнии из lightning.js: ltT — таймер до удара, ltF — вспышка.
#[derive(Resource, Default)]
pub struct Lightning {
    lt_t: f32,
    lt_f: f32,
    bolt_pts: Vec<[f32; 3]>,
    bolt_dirty: bool,
}

/// Отдельный ГПСЧ молний (Math.random в lightning.js).
#[derive(Resource)]
pub struct LightningRng(pub Rng);

impl Default for LightningRng {
    fn default() -> Self {
        Self(Rng(0x9e37_79b9))
    }
}

impl Default for Weather {
    fn default() -> Self {
        let mut rng = Rng(0x2545_f491);
        // wxT = rnd(40, 90)
        let t = rng.range(40.0, 90.0);
        Self { k: 0.0, t, on: false, rng }
    }
}

fn wx_step(time: Res<Time>, mut wx: ResMut<Weather>, mut toast_q: ResMut<crate::hud::ToastQueue>) {
    let dt = time.delta_secs();
    let w = &mut *wx;
    w.t -= dt;
    if w.t <= 0.0 {
        w.on = if w.on { false } else { w.rng.next() < 0.5 };
        w.t = if w.on { w.rng.range(40.0, 80.0) } else { w.rng.range(60.0, 140.0) };
        // say(...) разбирается в hud_step; wx_step кладёт текст в очередь.
        crate::hud::say(&mut toast_q, if w.on { "🌧 Начался дождь" } else { "☀ Дождь закончился" });
    }
    let target = if w.on { 1.0 } else { 0.0 };
    w.k += (target - w.k) * (dt * 0.4).min(1.0);
}

/// Небо и солнце из envStep0 (js/graphics/speed-fov.js).
/// Туман: цвет = skyC, как sc.fog.color.copy(skyC).
/// Hemi-свет: GlobalAmbientLight от k.
/// TODO: sunM/moonM, звёзды.
fn update_sky(
    game_time: Res<GameTime>,
    mut clear: ResMut<ClearColor>,
    mut fogs: Query<&mut DistanceFog>,
    mut ambient: ResMut<GlobalAmbientLight>,
    weather: Res<Weather>,
    players: Query<&Transform, (With<Player>, Without<DirectionalLight>)>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform), Without<Player>>,
) {
    let ang = (game_time.time_of_day - 0.25) * TAU;
    let e = ang.sin();
    let k = (e * 3.0 + 0.35).clamp(0.0, 1.0);
    let er = e / 0.22;
    let dusk = (-(er * er)).exp();
    let dusk_c = rgb_hex(SKY_DUSK);
    // skyC.copy(skyNight).lerp(skyDay, k).lerp(skyDusk, dusk * .55)
    let sky = lerp3(lerp3(rgb_hex(SKY_NIGHT), rgb_hex(SKY_DAY), k), dusk_c, dusk * 0.55);
    // wxFx: при wxK > .01 skyC.multiplyScalar(1 - .35 * wxK).
    let wk = if weather.k > 0.01 { weather.k } else { 0.0 };
    let dim = 1.0 - 0.35 * wk;
    clear.0 = Color::srgb(sky[0] * dim, sky[1] * dim, sky[2] * dim);
    // sc.fog.color.copy(skyC); fog.near = lerp(80, 25, wxK), fog.far = lerp(FOGF, 170, wxK).
    // TODO: FOGF в JS не найден, взят far = 320 из scene.js.
    for mut fog in &mut fogs {
        fog.color = clear.0;
        fog.falloff = FogFalloff::Linear { start: 80.0 + (25.0 - 80.0) * wk, end: 320.0 + (170.0 - 320.0) * wk };
    }

    // hemi = HemisphereLight(0xbfd8ff, 0x403050), hemi.intensity = .05 + 1.05 * k.
    // В Bevy нет полусферического света: ровный фоновый свет со средним цветом неба и земли,
    // дневные 1.1 соответствуют стандартным 80 кд/м².
    let hemi = lerp3(rgb_hex(0xbfd8ff), rgb_hex(0x403050), 0.5);
    ambient.color = Color::srgb(hemi[0], hemi[1], hemi[2]);
    // hemi.intensity *= 1 - .3 * wxK
    let hemi_brightness = 80.0 * (0.05 + 1.05 * k) / 1.1 * (1.0 - 0.3 * wk);
    // sun.intensity = lerp(.05, 1.25, k); 1.25 соответствует дневным 10000 лк.
    let inten = 0.05 + (1.25 - 0.05) * k;
    // sun.intensity *= 1 - .65 * wxK
    let sun_lux = 10_000.0 * inten / 1.25 * (1.0 - 0.65 * wk);
    // Затенение граней отключено: солнце не светит направленно, его вклад перенесён в ровный фоновый свет.
    // lux / π соответствует яркости грани, обращённой прямо к солнцу (по Ламберту).
    ambient.brightness = hemi_brightness + sun_lux / std::f32::consts::PI;

    let Ok((mut sun, mut st)) = suns.single_mut() else {
        return;
    };
    sun.illuminance = 0.0;
    let c = if e > 0.0 { lerp3(rgb_hex(0xfff0dd), dusk_c, dusk * 0.5) } else { rgb_hex(0x7f94ff) };
    sun.color = Color::srgb(c[0], c[1], c[2]);

    let p = players.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);
    let sg = if e >= 0.0 { 1.0 } else { -1.0 };
    let pos = Vec3::new(p.x + ang.cos() * sg * 90.0, e.abs().max(0.3) * 90.0, p.z + 55.0);
    *st = Transform::from_translation(pos).looking_at(Vec3::new(p.x, 0.0, p.z), Vec3::Y);
}

/// Спад яркости из фрагментного шейдера night.js: pow(1 - r, 2.4) + pow(1 - 3r, 2) * .9.
fn glow_image() -> Image {
    const S: usize = 128;
    let mut data = Vec::with_capacity(S * S * 4);
    for y in 0..S {
        for x in 0..S {
            let u = (x as f32 + 0.5) / S as f32 - 0.5;
            let v = (y as f32 + 0.5) / S as f32 - 0.5;
            let r = (u * u + v * v).sqrt() * 2.0;
            let a = (1.0 - r).clamp(0.0, 1.0).powf(2.4) + (1.0 - r * 3.0).clamp(0.0, 1.0).powi(2) * 0.9;
            let b = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            data.extend_from_slice(&[b, b, b, b]);
        }
    }
    let mut image = Image::new(
        Extent3d { width: S as u32, height: S as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}

fn glow_color(c: [f32; 3], vis: f32) -> Color {
    // В three.js r128 цвет выводится без перевода в sRGB, поэтому задаём его как sRGB-значения.
    Color::srgb(c[0] * vis, c[1] * vis, c[2] * vis)
}

fn visibility(kind: GlowKind, light: &DayLight) -> f32 {
    match kind {
        GlowKind::Lamp => light.lamps_on,
        GlowKind::Neon => 0.25 + 0.75 * light.night,
    }
}

fn spawn_glow(
    mut commands: Commands,
    mut points: ResMut<GlowPoints>,
    light: Res<DayLight>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let tex = images.add(glow_image());
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let mut mat_cache: std::collections::HashMap<(GlowKind, [u8; 3]), Handle<StandardMaterial>> =
        std::collections::HashMap::new();
    for p in points.0.drain(..) {
        let key = (
            p.kind,
            [
                (p.color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (p.color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (p.color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            ],
        );
        let mat = mat_cache
            .entry(key)
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: glow_color(p.color, visibility(p.kind, &light)),
                    base_color_texture: Some(tex.clone()),
                    alpha_mode: AlphaMode::Add,
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })
            })
            .clone();
        commands.spawn((
            Glow { color: p.color, size: p.size, kind: p.kind },
            Mesh3d(quad.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(p.pos).with_scale(Vec3::splat(p.size)),
        ));
    }
    points.0.shrink_to_fit();
}

/// uOn и uNight из gfxLamps: яркость меняется только вместе с временем суток.
fn update_glow(
    light: Res<DayLight>,
    mut state: ResMut<GlowState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glows: Query<(&Glow, &MeshMaterial3d<StandardMaterial>, &mut Visibility)>,
) {
    let lamp = visibility(GlowKind::Lamp, &light);
    let neon = visibility(GlowKind::Neon, &light);
    if state.init && (lamp - state.lamp).abs() < 0.002 && (neon - state.neon).abs() < 0.002 {
        return;
    }
    *state = GlowState { lamp, neon, init: true };
    for (g, mat, mut vis) in &mut glows {
        let v = visibility(g.kind, &light);
        *vis = if v < 0.01 { Visibility::Hidden } else { Visibility::Inherited };
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.base_color = glow_color(g.color, v);
        }
    }
}

/// Points всегда смотрят в камеру: поворачиваем квад так же, как камеру.
fn face_camera(
    cameras: Query<&Transform, (With<Camera3d>, Without<Glow>)>,
    mut glows: Query<(&Glow, &mut Transform)>,
) {
    let Ok(cam) = cameras.single() else {
        return;
    };
    for (g, mut t) in &mut glows {
        t.rotation = cam.rotation;
        t.scale = Vec3::splat(g.size);
    }
}
