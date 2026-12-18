//! Looping background music (BGM) player with smooth `0.8s` Stage → Boss crossfading,
//! Title theme, Stage Clear victory fanfare, Pause + comms ducking, persisted volume
//! settings (`assets/config/audio_settings.ron`), and graceful silent fallback when
//! optional music files are absent.

use std::path::{Path, PathBuf};

use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::enemies::EncounterStatus;
use crate::state::{AppState, CampaignState, StageId, StageRestartEvent, StageSwitchEvent};
use crate::story::StoryCommsState;

/// Crossfade duration (`seconds`) when transitioning between Stage 1 and Boss themes.
pub const BGM_CROSSFADE_SECS: f32 = 0.8;

/// User-local saved volume levels (git-ignored, same folder as `controls.ron` / `campaign_save.ron`).
pub const AUDIO_SETTINGS_PATH: &str = "assets/config/audio_settings.ron";

/// BGM gain while the Pause menu is open.
pub const PAUSE_DUCK_GAIN: f32 = 0.52;

/// BGM gain while a story comms dispatch (or boss-intro monologue) is on screen.
pub const COMMS_DUCK_GAIN: f32 = 0.55;

/// Time (`seconds`) for the BGM to ramp from full level down to [`COMMS_DUCK_GAIN`].
pub const DUCK_ATTACK_SECS: f32 = 0.25;

/// Time (`seconds`) for the BGM to ramp from [`COMMS_DUCK_GAIN`] back up to full level.
pub const DUCK_RELEASE_SECS: f32 = 0.6;

/// Live user-adjustable audio levels exposed in the Pause Menu (Gamepad + Keyboard + Mouse).
///
/// `master_volume` scales every bus (music, gameplay SFX, UI SFX, the snowmobile engine loop).
/// Persisted to [`AUDIO_SETTINGS_PATH`]; `#[serde(default)]` lets older files that lack a
/// field load cleanly.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            music_volume: 0.75,
            sfx_volume: 0.45,
        }
    }
}

/// Applies `delta`, snaps to the nearest 5% step and clamps to `0..=1`.
fn step_volume(value: f32, delta: f32) -> f32 {
    (((value + delta) * 20.0).round() / 20.0).clamp(0.0, 1.0)
}

/// Clamps a loaded level to `0..=1`, replacing non-finite values with `fallback`.
fn sanitize_volume(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

impl AudioSettings {
    pub fn adjust_master(&mut self, delta: f32) {
        self.master_volume = step_volume(self.master_volume, delta);
    }

    pub fn adjust_music(&mut self, delta: f32) {
        self.music_volume = step_volume(self.music_volume, delta);
    }

    pub fn adjust_sfx(&mut self, delta: f32) {
        self.sfx_volume = step_volume(self.sfx_volume, delta);
    }

    /// Music bus level after the master fader (`0..=1`).
    pub fn effective_music(&self) -> f32 {
        (self.music_volume * self.master_volume).clamp(0.0, 1.0)
    }

    /// SFX bus level (gameplay + UI + engine loop) after the master fader (`0..=1`).
    pub fn effective_sfx(&self) -> f32 {
        (self.sfx_volume * self.master_volume).clamp(0.0, 1.0)
    }

    /// Returns a copy with every level clamped to `0..=1` (non-finite values reset to default).
    pub fn sanitized(self) -> Self {
        let d = Self::default();
        Self {
            master_volume: sanitize_volume(self.master_volume, d.master_volume),
            music_volume: sanitize_volume(self.music_volume, d.music_volume),
            sfx_volume: sanitize_volume(self.sfx_volume, d.sfx_volume),
        }
    }

    /// Loads settings from a RON file; a missing or corrupt file silently yields defaults.
    pub fn load_from_path(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| ron::from_str::<AudioSettings>(&text).ok())
            .map(Self::sanitized)
            .unwrap_or_default()
    }

    /// Writes settings as pretty RON, creating the parent folder if needed.
    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let pretty = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(std::io::Error::other)?;
        std::fs::write(path, pretty)
    }

    /// Loads the user's saved levels from [`AUDIO_SETTINGS_PATH`] (defaults if absent/corrupt).
    pub fn load_default() -> Self {
        Self::load_from_path(Path::new(AUDIO_SETTINGS_PATH))
    }

    /// Saves to [`AUDIO_SETTINGS_PATH`], ignoring I/O errors (read-only installs keep running).
    pub fn save_to_disk(&self) {
        let _ = self.save_to_path(Path::new(AUDIO_SETTINGS_PATH));
    }
}

/// Where [`AudioSettings`] are persisted and the last values written there. A save happens
/// whenever the live settings differ from `last_saved` (i.e. right after a volume change).
#[derive(Resource, Debug, Clone)]
pub struct AudioSettingsStore {
    pub path: PathBuf,
    pub last_saved: AudioSettings,
}

impl Default for AudioSettingsStore {
    fn default() -> Self {
        Self {
            path: PathBuf::from(AUDIO_SETTINGS_PATH),
            last_saved: AudioSettings::default(),
        }
    }
}

/// Smoothed BGM duck gain (`1.0` = no duck), ramped toward [`bgm_duck_target`] every frame.
#[derive(Resource, Debug, Clone, Copy)]
pub struct BgmDuck {
    pub gain: f32,
}

impl Default for BgmDuck {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

/// Target BGM duck gain: the Pause duck and the comms/boss-intro duck multiply together.
pub fn bgm_duck_target(paused: bool, comms_on_screen: bool, boss_intro_active: bool) -> f32 {
    let pause = if paused { PAUSE_DUCK_GAIN } else { 1.0 };
    let comms = if comms_on_screen || boss_intro_active {
        COMMS_DUCK_GAIN
    } else {
        1.0
    };
    pause * comms
}

/// Moves `current` toward `target` at a fixed rate: a full comms duck takes
/// [`DUCK_ATTACK_SECS`] going down and [`DUCK_RELEASE_SECS`] coming back up.
pub fn step_bgm_duck(current: f32, target: f32, dt: f32) -> f32 {
    let depth = 1.0 - COMMS_DUCK_GAIN;
    let dt = dt.max(0.0);
    if current > target {
        (current - dt * depth / DUCK_ATTACK_SECS).max(target)
    } else {
        (current + dt * depth / DUCK_RELEASE_SECS).min(target)
    }
}

/// Final linear sink volume for one BGM channel (crossfade × music × master × trim × duck).
pub fn bgm_channel_volume(
    fade: f32,
    settings: &AudioSettings,
    track: MusicTrackId,
    duck_gain: f32,
) -> f32 {
    (fade * settings.effective_music() * track.loudness_trim() * duck_gain).clamp(0.0, 1.0)
}

/// Logical BGM track states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MusicTrackId {
    Title,
    Stage1,
    Boss,
    Stage2,
    BossBorealis,
    Stage3,
    BossVex9,
    Stage4,
    BossArchitect,
    BossArchitectClimax,
    StageClear,
    Ending,
}

impl MusicTrackId {
    /// Per-track gain that pulls the few hot masters down toward the ~-16 LUFS the rest of
    /// the soundtrack sits at (measured with ffmpeg `ebur128`): `stage2_theme` is -13.8 LUFS
    /// and `boss_borealis` -13.2 LUFS (both with true peaks above 0 dBFS), `stage_clear` -11.3.
    pub fn loudness_trim(self) -> f32 {
        match self {
            Self::Stage2 => 0.78,
            Self::BossBorealis => 0.72,
            Self::StageClear => 0.65,
            _ => 1.0,
        }
    }
}

/// Optional BGM asset handles loaded gracefully from `assets/audio/music/`.
#[derive(Resource, Default, Clone)]
pub struct MusicTracks {
    pub title: Option<Handle<AudioSource>>,
    pub stage1: Option<Handle<AudioSource>>,
    pub boss: Option<Handle<AudioSource>>,
    pub stage2: Option<Handle<AudioSource>>,
    pub boss_borealis: Option<Handle<AudioSource>>,
    pub stage3: Option<Handle<AudioSource>>,
    pub boss_vex9: Option<Handle<AudioSource>>,
    pub stage4: Option<Handle<AudioSource>>,
    pub boss_architect: Option<Handle<AudioSource>>,
    pub boss_architect_climax: Option<Handle<AudioSource>>,
    pub stage_clear: Option<Handle<AudioSource>>,
    pub ending: Option<Handle<AudioSource>>,
}

impl MusicTracks {
    pub fn handle_for(&self, id: MusicTrackId) -> Option<Handle<AudioSource>> {
        match id {
            MusicTrackId::Title => self.title.clone(),
            MusicTrackId::Stage1 => self.stage1.clone(),
            MusicTrackId::Boss => self.boss.clone(),
            MusicTrackId::Stage2 => self.stage2.clone(),
            MusicTrackId::BossBorealis => self.boss_borealis.clone(),
            MusicTrackId::Stage3 => self.stage3.clone().or_else(|| self.stage2.clone()),
            MusicTrackId::BossVex9 => self.boss_vex9.clone().or_else(|| self.boss_borealis.clone()),
            MusicTrackId::Stage4 => self.stage4.clone().or_else(|| self.stage3.clone()),
            MusicTrackId::BossArchitect => {
                self.boss_architect.clone().or_else(|| self.boss_vex9.clone())
            }
            MusicTrackId::BossArchitectClimax => self
                .boss_architect_climax
                .clone()
                .or_else(|| self.boss_architect.clone()),
            MusicTrackId::StageClear => self.stage_clear.clone(),
            MusicTrackId::Ending => self.ending.clone().or_else(|| self.title.clone()),
        }
    }
}

/// Component attached to each active BGM audio entity tracking its normalized crossfade gain (`0..=1`).
#[derive(Component, Debug, Clone, Copy)]
pub struct BgmChannel {
    pub track: MusicTrackId,
    pub fade: f32,
    pub fading_out: bool,
}

/// Tracks the currently desired BGM track so transitions spawn new channels cleanly without restarts.
#[derive(Resource, Debug, Default)]
struct ActiveMusicState {
    desired: Option<MusicTrackId>,
}

/// Plugin registering looping BGM loading, `0.8s` crossfades, and live Pause volume control.
pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        let store = AudioSettingsStore::default();
        if !app.world().contains_resource::<AudioSettings>() {
            app.insert_resource(AudioSettings::load_from_path(&store.path));
        }
        let loaded = *app.world().resource::<AudioSettings>();
        app.insert_resource(AudioSettingsStore {
            last_saved: loaded,
            ..store
        })
        .init_resource::<BgmDuck>()
        .init_resource::<MusicTracks>()
        .init_resource::<ActiveMusicState>()
        .add_systems(Startup, load_music_tracks_gracefully)
        .add_systems(
            Update,
            (
                update_desired_music_track,
                update_bgm_duck,
                tick_bgm_crossfades,
            )
                .chain(),
        )
        .add_systems(Update, persist_audio_settings_on_change);
    }
}

/// Writes [`AudioSettings`] to disk whenever they differ from what was last saved.
pub fn persist_audio_settings_on_change(
    settings: Res<AudioSettings>,
    mut store: ResMut<AudioSettingsStore>,
) {
    if !settings.is_changed() || *settings == store.last_saved {
        return;
    }
    match settings.save_to_path(&store.path) {
        Ok(()) => store.last_saved = *settings,
        Err(err) => debug!(
            "Could not save audio settings to {}: {err}",
            store.path.display()
        ),
    }
}

/// Ramps [`BgmDuck`] toward [`bgm_duck_target`]. Uses real time so slow-motion and a paused
/// virtual clock never stall the ramp. Comms only count during `Playing` / `Paused`, so a
/// dispatch left frozen on screen when a stage ends cannot keep Victory / Ending music ducked.
pub fn update_bgm_duck(
    real_time: Res<Time<Real>>,
    state: Res<State<AppState>>,
    comms: Option<Res<StoryCommsState>>,
    mut duck: ResMut<BgmDuck>,
) {
    let app_state = *state.get();
    let paused = app_state == AppState::Paused;
    let in_stage = matches!(app_state, AppState::Playing | AppState::Paused);
    // Only briefings and boss intros duck: keepsake, room and lockdown lines play over the
    // music (see `StoryBeat::ducks_music`).
    let (comms_on_screen, boss_intro) = match comms.as_deref() {
        Some(c) if in_stage => (c.ducks_music(), c.is_boss_intro_active()),
        _ => (false, false),
    };
    let target = bgm_duck_target(paused, comms_on_screen, boss_intro);
    let next = step_bgm_duck(duck.gain, target, real_time.delta_secs());
    if next != duck.gain {
        duck.gain = next;
    }
}

fn load_track_if_exists(asset_server: &AssetServer, stem: &str) -> Option<Handle<AudioSource>> {
    for ext in ["ogg", "mp3"] {
        let rel = format!("audio/music/{stem}.{ext}");
        if Path::new("assets").join(&rel).exists() {
            return Some(asset_server.load(rel));
        }
    }
    None
}

fn load_music_tracks_gracefully(asset_server: Res<AssetServer>, mut tracks: ResMut<MusicTracks>) {
    tracks.title = load_track_if_exists(&asset_server, "title_theme");
    tracks.stage1 = load_track_if_exists(&asset_server, "stage1_theme");
    tracks.boss = load_track_if_exists(&asset_server, "boss_theme");
    tracks.stage2 = load_track_if_exists(&asset_server, "stage2_theme");
    tracks.boss_borealis = load_track_if_exists(&asset_server, "boss_borealis");
    tracks.stage3 = load_track_if_exists(&asset_server, "stage3_theme");
    tracks.boss_vex9 = load_track_if_exists(&asset_server, "boss3_theme");
    tracks.stage4 = load_track_if_exists(&asset_server, "stage4_theme");
    tracks.boss_architect = load_track_if_exists(&asset_server, "boss4_theme");
    tracks.boss_architect_climax = load_track_if_exists(&asset_server, "boss4_climax_theme");
    tracks.stage_clear = load_track_if_exists(&asset_server, "stage_clear");
    tracks.ending = load_track_if_exists(&asset_server, "ending_theme");

    if tracks.stage1.is_none() && tracks.boss.is_none() {
        info!(
            "No BGM files found in assets/audio/music/ (stage1_theme.ogg / boss_theme.ogg); running silently. See assets/audio/music/README.md."
        );
    }
}

/// Computes which Stage 1 track should currently be playing (kept for backward compatibility).
pub fn resolve_desired_track(
    app_state: AppState,
    enc_status: &EncounterStatus,
    current_desired: Option<MusicTrackId>,
) -> Option<MusicTrackId> {
    resolve_desired_track_for_stage(
        app_state,
        StageId::Stage1Foundry,
        enc_status,
        current_desired,
    )
}

/// Computes which track should currently be playing based on `AppState`, active [`StageId`],
/// and Boss Encounter state.
pub fn resolve_desired_track_for_stage(
    app_state: AppState,
    stage: StageId,
    enc_status: &EncounterStatus,
    current_desired: Option<MusicTrackId>,
) -> Option<MusicTrackId> {
    let stage_track = match stage {
        StageId::Prologue | StageId::Stage1Foundry => MusicTrackId::Stage1,
        StageId::Stage2Cryo => MusicTrackId::Stage2,
        StageId::Stage3OrbitalSpire => MusicTrackId::Stage3,
        StageId::Stage4AegisPrime => MusicTrackId::Stage4,
    };
    let boss_track = match stage {
        // The Prologue's Gatekeeper is a lockdown, not a boss: the stage theme keeps playing.
        StageId::Prologue => MusicTrackId::Stage1,
        StageId::Stage1Foundry => MusicTrackId::Boss,
        StageId::Stage2Cryo => MusicTrackId::BossBorealis,
        StageId::Stage3OrbitalSpire => MusicTrackId::BossVex9,
        StageId::Stage4AegisPrime => {
            if enc_status.boss_climax_active {
                MusicTrackId::BossArchitectClimax
            } else {
                MusicTrackId::BossArchitect
            }
        }
    };

    match app_state {
        AppState::Title => Some(MusicTrackId::Title),
        AppState::Victory => Some(MusicTrackId::StageClear),
        AppState::Ending => Some(MusicTrackId::Ending),
        AppState::GameOver => None,
        AppState::Paused => current_desired.or(Some(stage_track)),
        AppState::Playing => {
            if enc_status.victory_delay_timer.is_some() {
                // Boss just exploded — fade down Boss theme cleanly right before Stage Clear / Ending!
                None
            } else if enc_status.is_boss && enc_status.active_title.is_some() {
                Some(boss_track)
            } else {
                Some(stage_track)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_desired_music_track(
    mut commands: Commands,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    enc_status: Res<EncounterStatus>,
    tracks: Res<MusicTracks>,
    mut restarts: MessageReader<StageRestartEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    mut active: ResMut<ActiveMusicState>,
    mut channels: Query<&mut BgmChannel>,
) {
    let restarted = restarts.read().next().is_some() || switches.read().next().is_some();
    let desired = resolve_desired_track_for_stage(
        *state.get(),
        campaign.active_stage,
        &enc_status,
        active.desired,
    );

    if desired == active.desired && !restarted {
        return;
    }
    active.desired = desired;

    // Fade out any currently playing channel that does not match the new desired track (or all on restart)
    let mut already_playing_desired = false;
    for mut ch in &mut channels {
        if !restarted && Some(ch.track) == desired {
            ch.fading_out = false;
            already_playing_desired = true;
        } else {
            ch.fading_out = true;
        }
    }

    if let Some(track_id) = desired
        && !already_playing_desired
        && let Some(handle) = tracks.handle_for(track_id)
    {
        let mode = if track_id == MusicTrackId::StageClear {
            PlaybackMode::Despawn
        } else {
            PlaybackMode::Loop
        };
        let initial_fade = if track_id == MusicTrackId::StageClear {
            1.0
        } else {
            0.01
        };
        commands.spawn((
            Name::new(format!("BgmChannel_{track_id:?}")),
            BgmChannel {
                track: track_id,
                fade: initial_fade,
                fading_out: false,
            },
            AudioPlayer::new(handle),
            PlaybackSettings {
                mode,
                volume: Volume::Linear(0.0),
                ..default()
            },
        ));
    }
}

fn tick_bgm_crossfades(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<AudioSettings>,
    duck: Res<BgmDuck>,
    mut channels: Query<(Entity, &mut BgmChannel, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs();
    let fade_rate = 1.0 / BGM_CROSSFADE_SECS;

    for (entity, mut ch, maybe_sink) in &mut channels {
        if ch.fading_out {
            ch.fade = (ch.fade - dt * fade_rate).max(0.0);
            if ch.fade <= 0.001 {
                commands.entity(entity).despawn();
                continue;
            }
        } else {
            ch.fade = (ch.fade + dt * fade_rate).min(1.0);
        }

        if let Some(mut sink) = maybe_sink {
            let linear = bgm_channel_volume(ch.fade, &settings, ch.track, duck.gain);
            sink.set_volume(Volume::Linear(linear));
        }
    }
}
