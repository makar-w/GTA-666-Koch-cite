use bevy::prelude::*;

/// Профиль качества по образцу js/engine/scene.js и js/graphics/quality.js.
/// Тени в игре отключены полностью (см. disable_shadows в main.rs), поэтому размер карты теней здесь не задаётся.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Medium,
    High,
}

impl Quality {
    /// Bloom выключается на слабых устройствах, как в gfxRender.
    pub fn bloom_enabled(self) -> bool {
        !matches!(self, Quality::Low)
    }
}

impl Default for Quality {
    fn default() -> Self {
        // TODO: определять по navigator.deviceMemory и (hover:hover) через web-sys
        Quality::Medium
    }
}

pub struct QualityPlugin;

impl Plugin for QualityPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Quality::default());
    }
}
