//! The game's UI font: the full Fira Mono Medium.
//!
//! Bevy's built-in default font is the same typeface cut down to the 95 printable ASCII glyphs,
//! so `•`, `°`, `—` and `≈` (used across the HUD, menus and story lines) rendered as empty boxes.
//! Installing the full font as the default font fixes every `Text` at once, with no change to
//! the look. If the file is missing, the built-in font stays and a warning is logged.

use bevy::asset::AssetId;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;

/// Path under the assets folder. The font's license is `fonts/FiraMono-OFL.txt` (SIL OFL 1.1).
pub const UI_FONT_PATH: &str = "fonts/FiraMono-Medium.ttf";

/// Replaces Bevy's default font with the full font. Call after `DefaultPlugins` is added; does
/// nothing in headless apps with no text plugin.
pub(crate) fn install_full_default_font(app: &mut App) {
    let Some(mut fonts) = app.world_mut().get_resource_mut::<Assets<Font>>() else {
        return;
    };
    let path = FileAssetReader::get_base_path().join("assets").join(UI_FONT_PATH);
    match std::fs::read(&path) {
        Ok(bytes) => {
            if let Err(e) = fonts.insert(AssetId::default(), Font::from_bytes(bytes)) {
                warn!("UI font: couldn't replace the default font: {e:?}");
            }
        }
        Err(e) => warn!(
            "UI font: {} not found ({e}); symbols like • will render as boxes",
            path.display()
        ),
    }
}
