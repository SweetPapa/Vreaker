//! Pure, headless-safe animated parallax backdrop manifest schema (`bg_<layer>_anim.ron`).
//!
//! Shared between the animated background pipeline (`tools/bg_pipeline/`), the Bevy 2D
//! parallax renderer (`src/rendering/animated_backdrop.rs`), and headless unit tests so
//! every shipped backdrop manifest is validated by `cargo test` without a GPU or window.

use std::fs;
use std::path::Path;

use bevy::math::{Rect, Vec2};
use serde::{Deserialize, Serialize};

/// Safe cross-GPU maximum 2D texture dimension (`wgpu` minimum guaranteed limit).
pub const MAX_BACKDROP_ATLAS_DIM: u32 = 8192;

/// Frame playback order for an animated backdrop strip/grid.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackdropPlayback {
    /// Seamless forward loop (`0 -> 1 -> ... -> N-1 -> 0`). Preferred for directional motion
    /// such as pouring molten metal, falling snow, drifting clouds, or swirling portals.
    #[default]
    Loop,
    /// Forward then reverse (`0 -> ... -> N-1 -> N-2 -> ... -> 1 -> 0`).
    PingPong,
}

/// Top-level manifest for one animated parallax backdrop layer (e.g. `bg_far_anim.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimatedBackdropManifest {
    /// Relative path inside `assets/` to the packed spritesheet PNG
    /// (e.g. `"textures/backdrops/foundry/bg_far_anim.png"`).
    pub atlas_path: String,
    /// Pixel dimensions `(width, height)` of a single animation frame in the atlas.
    pub frame_size: (u32, u32),
    /// Number of columns in the packed atlas PNG.
    pub columns: u32,
    /// Number of rows in the packed atlas PNG.
    pub rows: u32,
    /// Number of active frames (`1..=columns * rows`).
    pub frame_count: u32,
    /// Playback speed in frames per second.
    pub fps: f32,
    /// Loop mode (defaults to [`BackdropPlayback::Loop`]).
    #[serde(default)]
    pub playback: BackdropPlayback,
    /// Optional horizontal parallax scroll factor override.
    #[serde(default)]
    pub parallax_x: Option<f32>,
    /// Optional vertical parallax scroll factor override.
    #[serde(default)]
    pub parallax_y: Option<f32>,
    /// Optional sRGBA tint multiplier `(r, g, b, a)` applied to the sprite.
    #[serde(default)]
    pub tint: Option<(f32, f32, f32, f32)>,
}

impl AnimatedBackdropManifest {
    /// Parses an [`AnimatedBackdropManifest`] from a RON string.
    pub fn from_ron_str(source: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(source)
    }

    /// Loads and validates an [`AnimatedBackdropManifest`] from disk.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let path_ref = path.as_ref();
        let text = fs::read_to_string(path_ref).map_err(|err| {
            format!(
                "Failed reading animated backdrop manifest {}: {}",
                path_ref.display(),
                err
            )
        })?;
        let manifest = Self::from_ron_str(&text).map_err(|err| {
            format!(
                "Failed parsing animated backdrop manifest {}: {}",
                path_ref.display(),
                err
            )
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Relative path inside `assets/` for a backdrop id and layer slot (`"far"`, `"mid"`, `"near"`).
    pub fn manifest_rel_path(backdrop_id: &str, layer_slot: &str) -> String {
        format!("textures/backdrops/{backdrop_id}/bg_{layer_slot}_anim.ron")
    }

    /// Total cell capacity of the atlas grid (`columns * rows`).
    pub fn capacity(&self) -> u32 {
        self.columns.saturating_mul(self.rows)
    }

    /// Total pixel dimensions `(width, height)` of the packed atlas image.
    pub fn atlas_dimensions(&self) -> (u32, u32) {
        (
            self.frame_size.0.saturating_mul(self.columns),
            self.frame_size.1.saturating_mul(self.rows),
        )
    }

    /// Total duration of one complete playback cycle in seconds.
    pub fn cycle_secs(&self) -> f32 {
        if self.fps <= 0.0 || self.frame_count == 0 {
            return 0.0;
        }
        let steps = match self.playback {
            BackdropPlayback::Loop => self.frame_count,
            BackdropPlayback::PingPong => {
                if self.frame_count <= 2 {
                    self.frame_count
                } else {
                    self.frame_count * 2 - 2
                }
            }
        };
        steps as f32 / self.fps
    }

    /// Resolves the zero-based atlas frame index at `elapsed_secs`.
    pub fn frame_at_time(&self, elapsed_secs: f32) -> u32 {
        let count = self.frame_count.max(1);
        if count == 1 || self.fps <= 0.0 || !self.fps.is_finite() {
            return 0;
        }
        let step = (elapsed_secs.max(0.0) * self.fps).floor() as u64;
        match self.playback {
            BackdropPlayback::Loop => (step % count as u64) as u32,
            BackdropPlayback::PingPong => {
                if count <= 2 {
                    (step % count as u64) as u32
                } else {
                    let span = (count as u64) * 2 - 2;
                    let phase = step % span;
                    if phase < count as u64 {
                        phase as u32
                    } else {
                        (span - phase) as u32
                    }
                }
            }
        }
    }

    /// Computes exact integer-aligned source pixel [`Rect`] for `frame_index` inside the atlas.
    pub fn frame_rect(&self, frame_index: u32) -> Rect {
        let cols = self.columns.max(1);
        let max_idx = self.frame_count.max(1).saturating_sub(1);
        let clamped = frame_index.min(max_idx);
        let col = clamped % cols;
        let row = clamped / cols;
        let fw = self.frame_size.0 as f32;
        let fh = self.frame_size.1 as f32;
        let min = Vec2::new(col as f32 * fw, row as f32 * fh);
        Rect::from_corners(min, min + Vec2::new(fw, fh))
    }

    /// Validates structural and GPU portability invariants so malformed manifests fail loudly in tests.
    pub fn validate(&self) -> Result<(), String> {
        if self.atlas_path.trim().is_empty() {
            return Err("Animated backdrop manifest has empty atlas_path".to_string());
        }
        if self.frame_size.0 == 0 || self.frame_size.1 == 0 {
            return Err(format!("Invalid zero frame_size: {:?}", self.frame_size));
        }
        if self.columns == 0 || self.rows == 0 {
            return Err(format!(
                "Invalid zero atlas grid dimensions: {}x{}",
                self.columns, self.rows
            ));
        }
        if self.frame_count == 0 || self.frame_count > self.capacity() {
            return Err(format!(
                "Invalid frame_count {} for grid capacity {}",
                self.frame_count,
                self.capacity()
            ));
        }
        if self.fps <= 0.0 || !self.fps.is_finite() {
            return Err(format!("Invalid fps: {}", self.fps));
        }
        let (atlas_w, atlas_h) = self.atlas_dimensions();
        if atlas_w > MAX_BACKDROP_ATLAS_DIM || atlas_h > MAX_BACKDROP_ATLAS_DIM {
            return Err(format!(
                "Atlas dimensions {}x{} exceed max portable GPU texture size {}",
                atlas_w, atlas_h, MAX_BACKDROP_ATLAS_DIM
            ));
        }
        if let Some((r, g, b, a)) = self.tint
            && (!r.is_finite() || !g.is_finite() || !b.is_finite() || !a.is_finite())
        {
            return Err(format!("Invalid non-finite tint: {:?}", self.tint));
        }
        Ok(())
    }
}
