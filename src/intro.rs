use bevy::prelude::*;

use crate::core::GameState;

const DURATION: f32 = 9.5;
const BATH_END: f32 = 4.0;
const LETTERS: [char; 10] = ['G', 'T', 'A', '6', '6', '6', 'K', 'O', 'C', 'H'];
const GLYPH_PATHS: [&str; LETTERS.len()] = [
    "intro/glyph_G.png",
    "intro/glyph_T.png",
    "intro/glyph_A.png",
    "intro/glyph_6.png",
    "intro/glyph_6.png",
    "intro/glyph_6.png",
    "intro/glyph_K.png",
    "intro/glyph_O.png",
    "intro/glyph_C.png",
    "intro/glyph_H.png",
];

use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

#[derive(Clone, Copy, Debug, ShaderType)]
struct IntroShapeUniform {
    params: Vec4,
    fill: Vec4,
    stroke: Vec4,
    tri_ab: Vec4,
    tri_c: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct IntroShapeMaterial {
    #[uniform(0)]
    shape: IntroShapeUniform,
}

impl UiMaterial for IntroShapeMaterial {
    fn fragment_shader() -> ShaderRef {
        "intro/shape.wgsl".into()
    }
}

#[derive(Debug)]
struct SvgElement {
    parent: Option<usize>,
    tag: Box<str>,
    attrs: Vec<(Box<str>, Box<str>)>,
    text: Option<Box<str>>,
}

#[derive(Asset, TypePath, Debug)]
struct BanyaSvg {
    elements: Vec<SvgElement>,
}

impl SvgElement {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find_map(|(key, value)| {
            (key.as_ref() == name).then_some(value.as_ref())
        })
    }

    fn number(&self, name: &str) -> Option<f32> {
        self.attr(name)?.parse().ok()
    }
}

impl BanyaSvg {
    fn ancestors_inclusive(&self, index: usize) -> impl Iterator<Item = &SvgElement> {
        std::iter::successors(self.elements.get(index), |element| {
            element.parent.and_then(|parent| self.elements.get(parent))
        })
    }

    fn inherited_attr(&self, index: usize, name: &str) -> Option<&str> {
        self.ancestors_inclusive(index).find_map(|element| element.attr(name))
    }

    fn ancestor_opacity(&self, index: usize) -> f32 {
        self.ancestors_inclusive(index).skip(1)
            .filter_map(|element| element.number("opacity"))
            .map(|alpha| alpha.clamp(0.0, 1.0))
            .product()
    }
}

#[derive(Default, TypePath)]
struct BanyaSvgLoader;

impl bevy::asset::AssetLoader for BanyaSvgLoader {
    type Asset = BanyaSvg;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn bevy::asset::io::Reader,
        _: &(),
        _: &mut bevy::asset::LoadContext<'_>,
    ) -> Result<BanyaSvg, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let source = std::str::from_utf8(&bytes).map_err(std::io::Error::other)?;
        let doc = roxmltree::Document::parse(source).map_err(std::io::Error::other)?;
        let mut elements = Vec::new();
        let mut open: Vec<(roxmltree::NodeId, usize)> = Vec::new();
        for node in doc.root_element().descendants().filter(|node| node.is_element()) {
            let tag = node.tag_name().name();
            let parent = match node.parent() {
                Some(p) => {
                    let pid = p.id();
                    while open.last().is_some_and(|&(id, _)| id != pid) {
                        open.pop();
                    }
                    open.last().map(|&(_, index)| index)
                }
                None => {
                    open.clear();
                    None
                }
            };
            open.push((node.id(), elements.len()));
            elements.push(SvgElement {
                parent,
                tag: tag.into(),
                attrs: node.attributes().map(|a| (a.name().into(), a.value().into())).collect(),
                text: match tag {
                    "text" | "style" => node.text().map(Into::into),
                    _ => None,
                },
            });
        }
        Ok(BanyaSvg { elements })
    }

    fn extensions(&self) -> &[&str] {
        &["svg"]
    }
}

pub struct IntroPlugin;

impl Plugin for IntroPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<BanyaSvg>()
            .init_asset_loader::<BanyaSvgLoader>()
            .add_plugins(UiMaterialPlugin::<IntroShapeMaterial>::default())
            .add_systems(OnEnter(GameState::Intro), preload_intro)
            .add_systems(
                Update,
                ((
                    spawn_intro.run_if(intro_assets_ready),
                    build_bath_scene,
                    animate_steam.run_if(resource_exists::<IntroClock>),
                    animate_intro.run_if(resource_exists::<IntroClock>),
                ).chain(), skip_intro)
                    .run_if(in_state(GameState::Intro)),
            )
            .add_systems(OnExit(GameState::Intro), despawn_intro);
    }
}

#[derive(Component)]
struct IntroRoot;

#[derive(Component)]
struct IntroAudio;

#[derive(Component)]
struct BathLayer;

#[derive(Component)]
struct PendingBathSvg(Handle<BanyaSvg>);

#[derive(Component)]
struct BathFade;

#[derive(Component)]
struct LogoLayer;

#[derive(Component)]
struct Flash {
    offset: f32,
}

#[derive(Component)]
struct Letter(usize);

#[derive(Component)]
struct GlyphLayer(u8);

#[derive(Resource)]
struct IntroAssets {
    bath: Handle<BanyaSvg>,
    glyphs: [Handle<Image>; LETTERS.len()],
    audio: Handle<AudioSource>,
}

#[derive(Component)]
struct IntroLoadingCover;

fn preload_intro(mut commands: Commands, server: Res<AssetServer>) {
    commands.spawn((
        IntroRoot,
        IntroLoadingCover,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0), top: Val::Px(0.0),
            width: Val::Percent(100.0), height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(i32::MAX),
    ));
    commands.insert_resource(IntroAssets {
        bath: server.load("intro/banya.svg"),
        glyphs: GLYPH_PATHS.map(|path| server.load(path)),
        audio: server.load("intro/zastavka.ogg"),
    });
}

#[derive(Resource)]
struct IntroClock {
    start: f32,
}

fn clamp01(n: f32) -> f32 {
    n.clamp(0.0, 1.0)
}

fn ease(n: f32) -> f32 {
    let n = clamp01(n);
    n * n * (3.0 - 2.0 * n)
}

fn pulse(t: f32, offset: f32) -> f32 {
    let p = ((t - offset) % 1.28 + 1.28) % 1.28;
    0f32.max(1.0 - (p - 0.12).abs() / 0.085)
        .max(1.0 - (p - 0.34).abs() / 0.085)
}

fn rect(p: &mut ChildSpawnerCommands, left: f32, top: f32, w: f32, h: f32, color: Color) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(left),
            top: Val::Percent(top),
            width: Val::Percent(w),
            height: Val::Percent(h),
            ..default()
        },
        BackgroundColor(color),
    ));
}

fn svg_rect(p: &mut ChildSpawnerCommands, x: f32, y: f32, w: f32, h: f32, color: Color) {
    rect(p, x / 5.6, y / 3.3, w / 5.6, h / 3.3, color);
}

fn svg_color(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    let len = hex.len();
    if len != 3 && len != 6 { return None; }
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let (r, g, b) = if len == 3 {
        (((rgb >> 8) & 15) * 17, ((rgb >> 4) & 15) * 17, (rgb & 15) * 17)
    } else {
        (rgb >> 16, (rgb >> 8) & 255, rgb & 255)
    };
    Some(Color::srgb_u8(r as u8, g as u8, b as u8))
}

fn bath_gradient(svg: &BanyaSvg, fill: &str, alpha: f32) -> Option<BackgroundGradient> {
    let id = fill.strip_prefix("url(#")?.strip_suffix(')')?;
    let (index, def) = svg.elements.iter().enumerate()
        .find(|(_, element)| element.attr("id") == Some(id))?;
    let mut stops = Vec::new();
    for stop in svg.elements.iter().filter(|e| e.parent == Some(index) && e.tag.as_ref() == "stop") {
        let offset = stop.attr("offset")?;
        let percent = match offset.strip_suffix('%') {
            Some(value) => value.parse::<f32>().ok()?,
            None => offset.parse::<f32>().ok()? * 100.0,
        };
        let color = svg_color(stop.attr("stop-color")?)?;
        let opacity = stop.number("stop-opacity").unwrap_or(1.0) * alpha;
        stops.push(ColorStop::percent(color.with_alpha(opacity.clamp(0.0, 1.0)), percent));
    }
    if stops.is_empty() { return None; }
    let gradient = match def.tag.as_ref() {
        "linearGradient" => Gradient::Linear(LinearGradient::to_bottom(stops)),
        "radialGradient" => Gradient::Radial(RadialGradient::new(
            UiPosition::CENTER,
            RadialGradientShape::Ellipse(Val::Percent(50.0), Val::Percent(50.0)),
            stops,
        )),
        _ => return None,
    };
    Some(BackgroundGradient(vec![gradient]))
}

fn spawn_bath_rect(p: &mut ChildSpawnerCommands, svg: &BanyaSvg, index: usize) {
    let el = &svg.elements[index];
    let (x, y) = (el.number("x").unwrap_or(0.0), el.number("y").unwrap_or(0.0));
    let (Some(w), Some(h)) = (el.number("width"), el.number("height")) else { return; };
    if w <= 0.0 || h <= 0.0 { return; }
    let alpha = svg.ancestor_opacity(index) * el.number("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let fill = svg.inherited_attr(index, "fill").unwrap_or("#000");
    if let Some(color) = svg_color(fill) {
        svg_rect(p, x, y, w, h, color.with_alpha(alpha));
    } else if let Some(gradient) = bath_gradient(svg, fill, alpha) {
        p.spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(x / 5.6), top: Val::Percent(y / 3.3),
            width: Val::Percent(w / 5.6), height: Val::Percent(h / 3.3),
            ..default()
        }, gradient));
    }

    let Some(stroke) = svg.inherited_attr(index, "stroke").and_then(svg_color) else { return; };
    let s = svg.inherited_attr(index, "stroke-width").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    if s <= 0.0 { return; }
    let color = stroke.with_alpha(alpha);
    let half = s * 0.5;
    svg_rect(p, x - half, y - half, w + s, s, color);
    svg_rect(p, x - half, y + h - half, w + s, s, color);
    if h > s {
        svg_rect(p, x - half, y + half, s, h - s, color);
        svg_rect(p, x + w - half, y + half, s, h - s, color);
    }
}

fn spawn_bath_polygon(
    p: &mut ChildSpawnerCommands,
    svg: &BanyaSvg,
    index: usize,
    materials: &mut Assets<IntroShapeMaterial>,
) {
    let el = &svg.elements[index];
    let Some(points) = el.attr("points") else { return; };
    let mut coords = points.split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty());
    let mut vertices = [Vec2::ZERO; 3];
    for v in &mut vertices {
        let mut number = || coords.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
        let (Some(x), Some(y)) = (number(), number()) else { return; };
        *v = Vec2::new(x, y);
    }
    if coords.next().is_some() { return; }
    let [a, b, c] = vertices;
    if (b - a).perp_dot(c - a).abs() <= f32::EPSILON { return; }
    let paint = |value: &str| svg_color(value).map_or(Vec4::ZERO, |color| {
        let rgba = color.to_linear();
        Vec4::new(rgba.red, rgba.green, rgba.blue, rgba.alpha)
    });
    let fill = paint(svg.inherited_attr(index, "fill").unwrap_or("#000"));
    let stroke = paint(svg.inherited_attr(index, "stroke").unwrap_or("none"));
    let width = if stroke.w > 0.0 {
        svg.inherited_attr(index, "stroke-width").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).max(0.0)
    } else { 0.0 };
    if fill.w == 0.0 && width == 0.0 { return; }
    let pad = Vec2::splat(width * 0.5 + 1.0);
    let min = a.min(b).min(c) - pad;
    let size = a.max(b).max(c) + pad - min;
    let [a, b, c] = vertices.map(|point| (point - min) / size);
    let opacity = svg.ancestor_opacity(index) * el.number("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let material = materials.add(IntroShapeMaterial { shape: IntroShapeUniform {
        params: Vec4::new(1.0, width, opacity, size.x), fill, stroke,
        tri_ab: Vec4::new(a.x, a.y, b.x, b.y), tri_c: Vec4::new(c.x, c.y, 0.0, 0.0),
    } });
    p.spawn((Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(min.x / 5.6), top: Val::Percent(min.y / 3.3),
        width: Val::Percent(size.x / 5.6), height: Val::Percent(size.y / 3.3),
        ..default()
    }, MaterialNode(material)));
}

#[derive(Component)]
struct SteamPuff {
    delay_secs: f32,
    diameter_svg: f32,
}

fn spawn_bath_circle(
    p: &mut ChildSpawnerCommands,
    svg: &BanyaSvg,
    index: usize,
    materials: &mut Assets<IntroShapeMaterial>,
) {
    let el = &svg.elements[index];
    let Some(r) = el.number("r").filter(|r| *r > 0.0) else { return; };
    let cx = el.number("cx").unwrap_or(0.0);
    let cy = el.number("cy").unwrap_or(0.0);
    let Some(fill) = svg_color(svg.inherited_attr(index, "fill").unwrap_or("#000")) else { return; };
    let classes = el.attr("class").unwrap_or("");
    let has_class = |name: &str| classes.split_ascii_whitespace().any(|c| c == name);
    let delay_secs = if has_class("st3") { 2.6 } else if has_class("st2") { 1.3 } else { 0.0 };
    let is_steam = has_class("st");
    let opacity = if is_steam && delay_secs == 0.0 { 0.0 } else { el.number("opacity").unwrap_or(1.0) };
    let linear = fill.to_linear();
    let material = materials.add(IntroShapeMaterial { shape: IntroShapeUniform {
        params: Vec4::new(0.0, 0.0, opacity, 0.0),
        fill: Vec4::new(linear.red, linear.green, linear.blue, svg.ancestor_opacity(index)),
        stroke: Vec4::ZERO, tri_ab: Vec4::ZERO, tri_c: Vec4::ZERO,
    } });
    let diameter_svg = 2.0 * r;
    let mut circle = p.spawn((Node {
        position_type: PositionType::Absolute,
        left: Val::Percent((cx - r) / 5.6), top: Val::Percent((cy - r) / 3.3),
        width: Val::Percent(diameter_svg / 5.6), height: Val::Percent(diameter_svg / 3.3),
        ..default()
    }, MaterialNode(material)));
    if is_steam { circle.insert(SteamPuff { delay_secs, diameter_svg }); }
}

fn spawn_bath_line(p: &mut ChildSpawnerCommands, svg: &BanyaSvg, index: usize) {
    let line = &svg.elements[index];
    let Some(stroke) = svg.inherited_attr(index, "stroke").and_then(svg_color) else { return; };
    let width = svg.inherited_attr(index, "stroke-width")
        .and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
    if width <= 0.0 { return; }
    let alpha = svg.ancestor_opacity(index) * line.number("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let color = stroke.with_alpha(alpha);
    let (x1, y1) = (line.number("x1").unwrap_or(0.0), line.number("y1").unwrap_or(0.0));
    let (x2, y2) = (line.number("x2").unwrap_or(0.0), line.number("y2").unwrap_or(0.0));
    if y1 == y2 && x1 != x2 {
        svg_rect(p, x1.min(x2), y1 - width * 0.5, (x2 - x1).abs(), width, color);
    } else if x1 == x2 && y1 != y2 {
        svg_rect(p, x1 - width * 0.5, y1.min(y2), width, (y2 - y1).abs(), color);
    }
}

fn spawn_bath_sign(p: &mut ChildSpawnerCommands, svg: &BanyaSvg, index: usize) {
    let el = &svg.elements[index];
    let Some(text) = el.text.as_deref() else { return; };
    let Some(color) = svg.inherited_attr(index, "fill").and_then(svg_color) else { return; };
    let color = color.with_alpha(svg.ancestor_opacity(index) * el.number("opacity").unwrap_or(1.0));
    let em = el.number("font-size").unwrap_or(26.0);
    let cell = em / 9.0;
    let gap = el.number("letter-spacing").unwrap_or(0.0);
    let count = text.chars().count();
    if count == 0 || cell <= 0.0 { return; }
    let width = count as f32 * 5.0 * cell + count.saturating_sub(1) as f32 * gap;
    let x = el.number("x").unwrap_or(0.0);
    let mut left = if el.attr("text-anchor") == Some("middle") { x - width * 0.5 } else { x };
    let top = el.number("y").unwrap_or(0.0) - 7.0 * cell;
    for ch in text.chars() {
        let rows: [u8; 7] = match ch {
            'Б' => [31, 16, 16, 30, 17, 17, 30],
            'А' => [14, 17, 17, 31, 17, 17, 17],
            'Н' => [17, 17, 17, 31, 17, 17, 17],
            'Я' => [15, 17, 17, 15, 5, 9, 17],
            _ => [0; 7],
        };
        for (row, bits) in rows.into_iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                if bits & (16 >> col) == 0 { col += 1; continue; }
                let start = col;
                while col < 5 && bits & (16 >> col) != 0 { col += 1; }
                svg_rect(p, left + start as f32 * cell, top + row as f32 * cell,
                    (col - start) as f32 * cell, cell, color);
            }
        }
        left += 5.0 * cell + gap;
    }
}

fn build_bath_scene(
    mut commands: Commands,
    baths: Query<(Entity, &PendingBathSvg), With<BathLayer>>,
    svgs: Res<Assets<BanyaSvg>>,
    mut materials: ResMut<Assets<IntroShapeMaterial>>,
) {
    for (entity, pending) in &baths {
        let Some(svg) = svgs.get(&pending.0) else { continue; };
        let mut bath = commands.entity(entity);
        bath.with_children(|p| {
            for (index, element) in svg.elements.iter().enumerate() {
                match element.tag.as_ref() {
                    "rect" => spawn_bath_rect(p, svg, index),
                    "line" => spawn_bath_line(p, svg, index),
                    "circle" => spawn_bath_circle(p, svg, index, &mut materials),
                    "polygon" => spawn_bath_polygon(p, svg, index, &mut materials),
                    "text" => spawn_bath_sign(p, svg, index),
                    _ => {}
                }
            }
        });
        bath.remove::<PendingBathSvg>();
    }
}

fn intro_assets_ready(
    pending: Option<Res<IntroAssets>>,
    baths: Res<Assets<BanyaSvg>>,
    images: Res<Assets<Image>>,
    audio: Res<Assets<AudioSource>>,
) -> bool {
    pending.is_some_and(|assets| {
        baths.get(&assets.bath).is_some()
            && assets.glyphs.iter().all(|glyph| images.get(glyph).is_some())
            && audio.get(&assets.audio).is_some()
    })
}

#[cfg(target_arch = "wasm32")]
const WEB_INTRO_AUDIO_ID: &str = "intro-audio";

#[cfg(target_arch = "wasm32")]
fn spawn_web_intro_audio() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let (Ok(video), Ok(source)) = (document.create_element("video"), document.create_element("source")) else {
        return;
    };
    for (name, value) in [
        ("id", WEB_INTRO_AUDIO_ID),
        ("controls", ""),
        ("autoplay", ""),
        ("name", "media"),
        ("crossorigin", "anonymous"),
    ] {
        let _ = video.set_attribute(name, value);
    }
    let _ = source.set_attribute("src", "assets/intro/zastavka.ogg");
    let _ = source.set_attribute("type", "audio/ogg");
    let _ = video.append_child(&source);
    let _ = body.append_child(&video);
}

fn spawn_intro(
    mut commands: Commands,
    assets: Res<IntroAssets>,
    time: Res<Time<Real>>,
    covers: Query<Entity, With<IntroLoadingCover>>,
) {
    for cover in &covers {
        commands.entity(cover).despawn();
    }
    commands.insert_resource(IntroClock { start: time.elapsed_secs() });
    commands.remove_resource::<IntroAssets>();
    #[cfg(not(target_arch = "wasm32"))]
    commands.spawn((
        IntroAudio,
        AudioPlayer::new(assets.audio.clone()),
        PlaybackSettings::DESPAWN,
    ));
    #[cfg(target_arch = "wasm32")]
    spawn_web_intro_audio();
    let glyphs = &assets.glyphs;

    let blue = Color::srgb_u8(0x16, 0x49, 0xdb);
    let red = Color::srgb_u8(0xd1, 0x1b, 0x24);

    commands
        .spawn((
            IntroRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::BLACK),
            GlobalZIndex(i32::MAX),
        ))
        .with_children(|root| {
            for (cx, offset, color, middle) in [
                (4.0, 0.0, blue, Color::srgb_u8(0x0a, 0x20, 0x5b)),
                (96.0, 0.64, red, Color::srgb_u8(0x4d, 0x08, 0x0d)),
            ] {
                let rx = 100.0 * 270.0 / 1280.0;
                let ry = 100.0 * 240.0 / 720.0;
                root.spawn((
                    Flash { offset },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(cx - rx),
                        top: Val::Percent(48.0 - ry),
                        width: Val::Percent(2.0 * rx),
                        height: Val::Percent(2.0 * ry),
                        ..default()
                    },
                    BackgroundGradient(vec![Gradient::Radial(RadialGradient::new(
                        UiPosition::CENTER,
                        RadialGradientShape::Ellipse(Val::Percent(50.0), Val::Percent(50.0)),
                        vec![ColorStop::percent(color.with_alpha(0.0), 0.0),
                             ColorStop::percent(middle.with_alpha(0.0), 35.0),
                             ColorStop::percent(middle.with_alpha(0.0), 100.0)],
                    ))]),
                ));
            }

            root.spawn((
                BathLayer,
                PendingBathSvg(assets.bath.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    margin: UiRect { left: Val::Auto, right: Val::Auto, ..default() },
                    width: Val::Percent(100.0),
                    max_width: Val::Vh(91.0 * 560.0 / 330.0),
                    height: Val::Auto,
                    aspect_ratio: Some(560.0 / 330.0),
                    ..default()
                },
            ))
            .with_children(|b| {
                b.spawn((
                    BathFade,
                    ZIndex(1),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::BLACK.with_alpha(0.0)),
                ));
            });

            root.spawn((
                LogoLayer,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0), right: Val::Px(0.0),
                    top: Val::Px(0.0), bottom: Val::Px(0.0),
                    margin: UiRect::all(Val::Auto),
                    width: Val::Percent(100.0),
                    max_width: Val::Vh(100.0 * 1280.0 / 720.0),
                    height: Val::Auto,
                    aspect_ratio: Some(1280.0 / 720.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Percent(100.0 * 8.0 / 1280.0),
                    ..default()
                },
            ))
            .with_children(|l| {
                for (i, glyph) in glyphs.iter().enumerate() {
                    let extra = if i == 3 || i == 6 { 2.1875 } else { 0.0 };
                    l.spawn(Node {
                        width: Val::Percent(100.0 * 80.0 / 1280.0),
                        height: Val::Percent(100.0 * 100.0 / 720.0),
                        margin: UiRect::left(Val::Percent(extra)),
                        ..default()
                    }).with_children(|layers| {
                        for layer in (0..=10u8).rev() {
                            layers.spawn((
                                Letter(i), GlyphLayer(layer),
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(0.0), top: Val::Px(0.0),
                                    width: Val::Percent(100.0), height: Val::Percent(100.0),
                                    ..default()
                                },
                                ImageNode::new(glyph.clone()).with_color(Color::WHITE.with_alpha(0.0)),
                            ));
                        }
                    });
                }
            });
        });
}

fn steam_ease_in(x: f32) -> f32 {
    if x <= 0.0 { return 0.0; }
    if x >= 1.0 { return 1.0; }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..12 {
        let u = (lo + hi) * 0.5;
        let v = 1.0 - u;
        let curve_x = 3.0 * v * v * u * 0.42 + 3.0 * v * u * u + u * u * u;
        if curve_x < x { lo = u; } else { hi = u; }
    }
    let u = (lo + hi) * 0.5;
    u * u * (3.0 - 2.0 * u)
}

fn animate_steam(
    time: Res<Time<Real>>,
    clock: Res<IntroClock>,
    mut puffs: Query<(&SteamPuff, &MaterialNode<IntroShapeMaterial>, &mut UiTransform)>,
    mut materials: ResMut<Assets<IntroShapeMaterial>>,
) {
    let t = time.elapsed_secs() - clock.start;
    if t >= BATH_END { return; }
    for (puff, material, mut transform) in &mut puffs {
        let age = t - puff.delay_secs;
        if age < 0.0 { continue; }
        let phase = age.rem_euclid(4.0) / 4.0;
        let motion = steam_ease_in(phase);
        transform.translation.y = Val::Percent((24.0 - 94.0 * motion) * 100.0 / puff.diameter_svg);
        transform.scale = Vec2::splat(0.6 + 0.9 * motion);
        let alpha = if phase < 0.3 {
            0.55 * steam_ease_in(phase / 0.3)
        } else {
            0.55 * (1.0 - steam_ease_in((phase - 0.3) / 0.7))
        };
        if let Some(mut mat) = materials.get_mut(&material.0) { mat.shape.params.z = alpha; }
    }
}

fn animate_intro(
    time: Res<Time<Real>>,
    clock: Res<IntroClock>,
    mut next: ResMut<NextState<GameState>>,
    mut root: Query<&mut BackgroundColor, (With<IntroRoot>, Without<Flash>, Without<BathFade>)>,
    mut flashes: Query<(&Flash, &mut BackgroundGradient)>,
    mut bath: Query<&mut Visibility, (With<BathLayer>, Without<LogoLayer>)>,
    mut bath_fade: Query<&mut BackgroundColor, (With<BathFade>, Without<IntroRoot>, Without<Flash>)>,
    mut logo: Query<&mut Visibility, (With<LogoLayer>, Without<BathLayer>)>,
    mut letters: Query<(&Letter, &GlyphLayer, &mut ImageNode, &mut UiTransform, &mut Visibility), (Without<BathLayer>, Without<LogoLayer>)>,
) {
    let t = time.elapsed_secs() - clock.start;
    if t >= DURATION {
        next.set(GameState::Playing);
        return;
    }
    let is_bath = t < BATH_END;
    let local = if is_bath { t } else { t - BATH_END };
    let bath_fade_k = if is_bath { clamp01((BATH_END - t) / 0.35) } else { 0.0 };

    for mut bg in &mut root {
        bg.0 = if is_bath { Color::BLACK } else { Color::srgb_u8(0x0b, 0x0e, 0x15) };
    }
    for (flash, mut gradient) in &mut flashes {
        let k = pulse(local, flash.offset) * if is_bath { bath_fade_k } else { 1.0 };
        let Some(Gradient::Radial(radial)) = gradient.0.first() else { continue; };
        if radial.stops.first().is_some_and(|stop| stop.color.alpha() == k) {
            continue;
        }
        if let Some(Gradient::Radial(radial)) = gradient.0.first_mut() {
            for stop in radial.stops.iter_mut().take(2) {
                stop.color = stop.color.with_alpha(k);
            }
        }
    }
    for mut v in &mut bath {
        *v = if is_bath { Visibility::Inherited } else { Visibility::Hidden };
    }
    for mut bg in &mut bath_fade {
        bg.0 = Color::BLACK.with_alpha(1.0 - bath_fade_k);
    }

    let m = local - 0.55;
    let show_logo = !is_bath && m >= 0.0;
    for mut v in &mut logo {
        *v = if show_logo { Visibility::Inherited } else { Visibility::Hidden };
    }
    if !show_logo {
        return;
    }
    let fade = ease(m / 0.16);
    let poses = std::array::from_fn::<_, { LETTERS.len() }, _>(|i| {
        let fi = i as f32;
        let sign = if i % 2 == 1 { -1.0 } else { 1.0 };
        let a = ease((m - (0.09 + ((i * 3) % 7) as f32 * 0.045)) / 0.53);
        let b = ease((m - (0.78 + ((i * 5) % 8) as f32 * 0.043)) / 0.56);
        let f = ease((m - (1.65 + fi * 0.04)) / 0.62);
        let ax = 180.0 * b * (1.0 - f) * sign;
        let ay = (180.0 * a + 180.0 * f) * sign;
        let az = (1.0 - f) * 13.0 * (fi * 1.4).sin() * (std::f32::consts::PI * (a + b) / 2.0).sin();
        (ax.to_radians().sin_cos(), ay.to_radians().sin_cos(), Rot2::degrees(az), f > 0.999)
    });
    for (letter, layer, mut image, mut transform, mut visibility) in &mut letters {
        let ((sx, cx), (sy, cy), rotation, hide_sides) = poses[letter.0];
        let side = layer.0 != 0;
        let visible = if side && hide_sides { Visibility::Hidden } else { Visibility::Inherited };
        if *visibility != visible { *visibility = visible; }
        if visible == Visibility::Hidden { continue; }
        let z = -2.0 * f32::from(layer.0);
        let shift = rotation * Vec2::new(z * cx * sy, -z * sx);
        transform.translation.x = Val::Percent(100.0 * shift.x / 80.0);
        transform.translation.y = Val::Percent(100.0 * shift.y / 100.0);
        transform.scale = Vec2::new(cy, cx);
        transform.rotation = rotation;
        let shade = if side { 0.8 } else { 1.0 };
        image.color = Color::srgba(shade, shade, shade, fade);
    }
}

fn skip_intro(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pending: Option<Res<IntroAssets>>,
    server: Res<AssetServer>,
    mut next: ResMut<NextState<GameState>>,
) {
    if keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() {
        next.set(GameState::Playing);
        return;
    }
    let Some(assets) = pending else { return; };
    let failed = |state| matches!(state, Some(bevy::asset::LoadState::Failed(_)));
    if failed(server.get_load_state(assets.bath.id()))
        || failed(server.get_load_state(assets.audio.id()))
        || assets.glyphs.iter().any(|glyph| failed(server.get_load_state(glyph.id())))
    {
        next.set(GameState::Playing);
    }
}

fn despawn_intro(
    mut commands: Commands,
    roots: Query<Entity, Or<(With<IntroRoot>, With<IntroAudio>)>>,
) {
    for e in &roots {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<IntroClock>();
    commands.remove_resource::<IntroAssets>();
}