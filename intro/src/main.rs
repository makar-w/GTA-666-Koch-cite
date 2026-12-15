mod core {
    use bevy::prelude::*;
    #[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum GameState {
        #[default]
        Intro,
        Playing,
        #[allow(dead_code)]
        Paused,
    }
}
#[path = "../../game/src/intro.rs"]
mod intro;
use bevy::prelude::*;
use core::GameState;
const MENU_FONT: &[u8] = include_bytes!("../../game/fonts/FiraSans-Bold.ttf");
const GAME_URL: &str = "game/";
#[derive(Component)]
struct MenuRoot;
#[derive(Component, Clone, Copy)]
enum MenuBtn {
    Continue,
    Story,
    Free,
}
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
            meta_check: bevy::asset::AssetMetaCheck::Never,
            ..default()
        }))
        .insert_resource(ClearColor(Color::BLACK))
        .init_state::<GameState>()
        .add_plugins(intro::IntroPlugin)
        .add_systems(Startup, |mut c: Commands| { c.spawn(Camera2d); })
        .add_systems(OnEnter(GameState::Playing), spawn_menu)
        .add_systems(Update, menu_click.run_if(in_state(GameState::Playing)))
        .add_observer(on_menu_activate)
        .run();
}
fn spawn_menu(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    mut font_handle: Local<Option<Handle<Font>>>,
) {
    let slot = font_handle.get_or_insert_with(|| fonts.add(Font::from_bytes(MENU_FONT.to_vec())));
    if fonts.get(&*slot).is_none() {
        *slot = fonts.add(Font::from_bytes(MENU_FONT.to_vec()));
    }
    let font = slot.clone();
    let tf = |px: f32| TextFont {
        font: bevy::text::FontSource::Handle(font.clone()),
        font_size: bevy::text::FontSize::Px(px),
        ..default()
    };
    let white = Color::WHITE;
    let red = Color::srgb_u8(0xe0, 0x14, 0x1e);
    let gold = Color::srgb_u8(0xff, 0xd8, 0x4a);
    let has_save = has_save();
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(0x1a, 0x00, 0x05)),
        ))
        .with_children(|p| {
            p.spawn(Node { column_gap: Val::Px(18.0), ..default() }).with_children(|l| {
                l.spawn((Text::new("GTA"), tf(110.0), TextColor(white)));
                l.spawn((Text::new("666"), tf(110.0), TextColor(red)));
            });
            p.spawn((Text::new("К О Ч   С И Т И"), tf(36.0), TextColor(gold)));
            let mut btn = |kind: MenuBtn, title: &str, sub: &str, color: Color| {
                p.spawn((
                    kind,
                    bevy::ui_widgets::Button,
                    Node {
                        width: Val::Px(420.0),
                        max_width: Val::Vw(86.0),
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(13.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(color),
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.08)),
                ))
                .with_children(|b| {
                    b.spawn((Text::new(title), tf(26.0), TextColor(color)));
                    b.spawn((Text::new(sub), tf(12.0), TextColor(color.with_alpha(0.75))));
                });
            };
            if has_save {
                btn(MenuBtn::Continue, "ПРОДОЛЖИТЬ", "Последнее сохранение", gold);
            }
            btn(MenuBtn::Story, "СЮЖЕТНЫЙ РЕЖИМ", "Месть, мафия и кат-сцены", white);
            btn(MenuBtn::Free, "БЕСКОНЕЧНЫЕ ДЕНЬГИ", "Покупай, тюнингуй, пробуй всё", gold);
        });
}
fn menu_click(
    mut bg: Query<(Has<bevy::ui::Pressed>, &mut BackgroundColor), With<MenuBtn>>,
) {
    let active = Color::srgb_u8(0xe0, 0x14, 0x1e);
    let idle = Color::srgba(1.0, 1.0, 1.0, 0.08);
    for (pressed, mut c) in &mut bg {
        let want = if pressed { active } else { idle };
        if c.0 != want { c.0 = want; }
    }
}
fn on_menu_activate(ev: On<bevy::ui_widgets::Activate>, q: Query<&MenuBtn>) {
    if let Ok(b) = q.get(ev.entity) {
        launch(*b);
    }
}
#[cfg(target_arch = "wasm32")]
fn has_save() -> bool {
    let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else { return false };
    ["gta666_save_story", "gta666_save_free"].iter().any(|k| ls.get_item(k).ok().flatten().is_some())
}
#[cfg(not(target_arch = "wasm32"))]
fn has_save() -> bool {
    false
}
#[cfg(target_arch = "wasm32")]
fn launch(b: MenuBtn) {
    let Some(w) = web_sys::window() else { return };
    let v = match b {
        MenuBtn::Continue => "best:1",
        MenuBtn::Story => "story:0",
        MenuBtn::Free => "free:1",
    };
    if let Ok(Some(ss)) = w.session_storage() {
        let _ = ss.set_item("g666go", v);
    }
    let _ = w.location().set_href(GAME_URL);
}
#[cfg(not(target_arch = "wasm32"))]
fn launch(_: MenuBtn) {
    let _ = GAME_URL;
}