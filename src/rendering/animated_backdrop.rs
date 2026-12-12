//! Runtime playback for data-driven animated parallax backdrops (`bg_<layer>_anim.ron`).
//!
//! Each animated layer is packed as a single GPU texture atlas and sliced per frame via
//! `Sprite.rect` with `ImageSampler::nearest()`, so all three horizontal parallax wrap tiles
//! stay pixel-sharp and 100% frame-synchronized with zero extra draw calls or `TextureAtlasLayout`
//! setup requirements.

use std::path::Path;

use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::prelude::*;

use crate::backdrop_manifest::AnimatedBackdropManifest;
use crate::state::AppState;

/// Loaded runtime handles for one animated parallax layer.
#[derive(Debug, Clone)]
pub struct LoadedAnimatedBackdrop {
    pub image: Handle<Image>,
    pub manifest: AnimatedBackdropManifest,
}

/// Drives frame slicing on a parallax backdrop [`Sprite`] from an [`AnimatedBackdropManifest`].
#[derive(Component, Debug, Clone)]
pub struct AnimatedBackdropSprite {
    pub manifest: AnimatedBackdropManifest,
    pub elapsed: f32,
    pub current_frame: u32,
}

impl AnimatedBackdropSprite {
    /// Creates an animator starting at frame `0`.
    pub fn new(manifest: AnimatedBackdropManifest) -> Self {
        Self {
            manifest,
            elapsed: 0.0,
            current_frame: 0,
        }
    }

    /// Advances playback by `dt_secs` and returns the active frame index.
    pub fn tick(&mut self, dt_secs: f32) -> u32 {
        if dt_secs > 0.0 && dt_secs.is_finite() {
            let cycle = self.manifest.cycle_secs();
            self.elapsed += dt_secs;
            if cycle > 0.0 {
                self.elapsed = self.elapsed.rem_euclid(cycle);
            }
        }
        self.current_frame = self.manifest.frame_at_time(self.elapsed);
        self.current_frame
    }

    /// Returns the exact integer pixel source rect for the active frame.
    pub fn current_rect(&self) -> Rect {
        self.manifest.frame_rect(self.current_frame)
    }
}

/// Attempts to load an animated backdrop layer for `backdrop_id` and `layer_slot` (`"far"`,
/// `"mid"`, or `"near"`). Returns `None` cleanly if no animated manifest or atlas exists on disk,
/// allowing callers to fall back to static parallax textures without panicking.
pub fn load_animated_backdrop_layer(
    asset_server: &AssetServer,
    backdrop_id: &str,
    layer_slot: &str,
) -> Option<LoadedAnimatedBackdrop> {
    let manifest_rel = AnimatedBackdropManifest::manifest_rel_path(backdrop_id, layer_slot);
    let manifest_disk = Path::new("assets").join(&manifest_rel);
    if !manifest_disk.exists() {
        return None;
    }

    let manifest = match AnimatedBackdropManifest::load_from_file(&manifest_disk) {
        Ok(m) => m,
        Err(err) => {
            warn!("{err}; falling back to static {layer_slot} backdrop.");
            return None;
        }
    };

    let atlas_disk = Path::new("assets").join(&manifest.atlas_path);
    if !atlas_disk.exists() {
        warn!(
            "Animated backdrop atlas missing at {}; falling back to static {layer_slot} backdrop.",
            atlas_disk.display()
        );
        return None;
    }

    let image = asset_server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = true;
            s.sampler = ImageSampler::nearest();
        })
        .load(manifest.atlas_path.clone());

    Some(LoadedAnimatedBackdrop { image, manifest })
}

/// Advances all active [`AnimatedBackdropSprite`] parallax tiles and updates their `Sprite.rect`.
///
/// Pauses cleanly while [`AppState::Paused`] is active so animated backgrounds freeze alongside
/// gameplay during pause menus.
pub fn tick_animated_backdrops(
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut query: Query<(&mut AnimatedBackdropSprite, &mut Sprite)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();
    for (mut anim, mut sprite) in &mut query {
        let prev = anim.current_frame;
        let next = anim.tick(dt);
        if next != prev || sprite.rect.is_none() {
            sprite.rect = Some(anim.current_rect());
        }
    }
}
