//! Audio subsystem: gameplay SFX (Kenney CC0 `.wav` + deterministic pure-Rust PCM fallback)
//! and looping BGM with Stage → Boss crossfading (`music.rs`) + live volume settings.

pub mod music;

use std::collections::HashMap;
use std::path::Path;

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::combat::{BusterShotEvent, CombatHitEvent, CombatVisualEvent};
use crate::enemies::{ArmorStrainBand, BlastZoneKoEvent, BossArmorStrainEvent};
use crate::physics::{KinematicBody, MovementEvent, MovementFxKind, SnowmobileRider};
use crate::player::Player;
use crate::state::AppState;
use crate::story::{StoryBeat, StoryCommsState};

pub use music::{
    AUDIO_SETTINGS_PATH, AudioSettings, AudioSettingsStore, BgmDuck, COMMS_DUCK_GAIN,
    MusicPlugin, MusicTrackId, MusicTracks, PAUSE_DUCK_GAIN, bgm_channel_volume, bgm_duck_target,
    step_bgm_duck,
};

/// Optional authored comms chime; when absent a two-tone chime is synthesized at startup.
pub const COMMS_CHIME_PATH: &str = "audio/sfx/comms_chime.wav";

/// Comms chime level relative to the (master-scaled) SFX bus. Kept high so the cue reads
/// over combat: it is a UI prompt, not a gameplay sound.
pub const COMMS_CHIME_GAIN: f32 = 0.90;

/// Half the visible world, in px (the 640x360 pixel canvas).
pub const SFX_VIEW_HALF: Vec2 = Vec2::new(320.0, 180.0);
/// World sounds play at full level out to this fraction of the half-view...
pub const SFX_FULL_UNTIL: f32 = 0.95;
/// ...fade out past the screen edge, and are silent beyond this fraction (1.15x half-view).
pub const SFX_SILENT_BEYOND: f32 = 1.15;

/// Where the player is hearing from: the world camera's centre, refreshed every frame.
/// `None` (no camera, e.g. headless tests) plays everything at full level.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SfxListener {
    pub center: Option<Vec2>,
}

/// Level for a world sound at `pos`: 1 on screen, fading near the edges, 0 once it is more than
/// 15% of a half-screen past the edge, so enemies and hazards off screen stay silent.
pub fn spatial_sfx_gain(listener: Option<Vec2>, pos: Vec2) -> f32 {
    let Some(center) = listener else {
        return 1.0;
    };
    let d = (pos - center).abs() / SFX_VIEW_HALF;
    let reach = d.x.max(d.y);
    if reach <= SFX_FULL_UNTIL {
        1.0
    } else if reach >= SFX_SILENT_BEYOND {
        0.0
    } else {
        1.0 - (reach - SFX_FULL_UNTIL) / (SFX_SILENT_BEYOND - SFX_FULL_UNTIL)
    }
}

/// Where a combat visual happens, for spatial culling. `None` for screen-wide cues.
pub fn combat_visual_pos(ev: &CombatVisualEvent) -> Option<Vec2> {
    match *ev {
        CombatVisualEvent::SlashArc { pos, .. }
        | CombatVisualEvent::ShockwaveRing { pos, .. }
        | CombatVisualEvent::CounterTrigger { pos }
        | CombatVisualEvent::GroundSlam { pos }
        | CombatVisualEvent::SideBlitz { pos, .. }
        | CombatVisualEvent::CycloneSpin { pos, .. }
        | CombatVisualEvent::SmashChargeRelease { pos, .. }
        | CombatVisualEvent::ArcanePillarTelegraph { pos, .. }
        | CombatVisualEvent::ArcanePillarErupt { pos }
        | CombatVisualEvent::SingularityNovaDetonate { pos }
        | CombatVisualEvent::KillSpark { pos, .. }
        | CombatVisualEvent::FrostShatter { pos }
        | CombatVisualEvent::BreakerArtStart { pos, .. }
        | CombatVisualEvent::BreakerArtFinish { pos, .. } => Some(pos),
        CombatVisualEvent::EnemyBlink { to, .. }
        | CombatVisualEvent::ChainLightningArc { to, .. }
        | CombatVisualEvent::BreakerArtStrike { to, .. } => Some(to),
        CombatVisualEvent::BossLaserTelegraph { origin, .. } => Some(origin),
        CombatVisualEvent::BlinkReticle { target, .. } => Some(target),
        CombatVisualEvent::GravityFlipWave { .. } => None,
    }
}

fn update_sfx_listener(
    mut listener: ResMut<SfxListener>,
    cameras: Query<&Transform, With<crate::rendering::PixelWorldCamera>>,
) {
    listener.center = cameras.single().ok().map(|t| t.translation.truncate());
}

/// Minimum cooldown (`70ms`) between identical combat SFX triggers to eliminate audio spam
/// during multi-hit attacks (e.g. Hurricane Sword Spin / Cyclone hits).
pub const COMBAT_SFX_COOLDOWN_SECS: f32 = 0.070;

/// Maximum overlapping hit sounds allowed within any `120ms` burst window.
pub const MAX_CONCURRENT_HIT_SFX: usize = 3;

/// Per-hit gains on the SFX bus (light hits fire on every multi-hit tick).
pub const HIT_LIGHT_GAIN: f32 = 0.60;
pub const HIT_HEAVY_GAIN: f32 = 0.78;
pub const HAZARD_HIT_GAIN: f32 = 0.80;

/// Per-key combat SFX cooldown gate, concurrent hit polyphony limiter, and deterministic
/// `±8%` pitch-variation generator so combos sound crisp, weighty, and natural!
#[derive(Resource, Debug, Default)]
pub struct SfxGateState {
    last_played: HashMap<&'static str, f32>,
    recent_hit_times: Vec<f32>,
    pitch_step: u32,
}

impl SfxGateState {
    /// Returns `true` if `key` passed its `70ms` cooldown (and concurrent hit cap if `is_hit`).
    pub fn try_acquire(&mut self, key: &'static str, now_secs: f32, is_hit: bool) -> bool {
        if let Some(&prev) = self.last_played.get(key)
            && now_secs - prev < COMBAT_SFX_COOLDOWN_SECS
        {
            return false;
        }
        if is_hit {
            self.recent_hit_times.retain(|&t| now_secs - t < 0.12);
            if self.recent_hit_times.len() >= MAX_CONCURRENT_HIT_SFX {
                return false;
            }
            self.recent_hit_times.push(now_secs);
        }
        self.last_played.insert(key, now_secs);
        true
    }

    /// Like [`Self::try_acquire`] for a one-shot cue that needs a longer per-key cooldown:
    /// `true` only if `key` hasn't played within `min_gap_secs` (never less than `70ms`).
    pub fn try_acquire_spaced(
        &mut self,
        key: &'static str,
        now_secs: f32,
        min_gap_secs: f32,
    ) -> bool {
        if let Some(&prev) = self.last_played.get(key)
            && now_secs - prev < min_gap_secs.max(COMBAT_SFX_COOLDOWN_SECS)
        {
            return false;
        }
        self.last_played.insert(key, now_secs);
        true
    }

    /// Deterministic `±8%` playback speed/pitch factor (`0.92..=1.08`) for natural combo feel!
    pub fn next_pitch(&mut self) -> f32 {
        // Golden-ratio Weyl sequence gives well-spread non-repeating pitch offsets cleanly!
        self.pitch_step = self.pitch_step.wrapping_add(1);
        let frac = ((self.pitch_step as f32) * 0.618_034).fract();
        0.92 + frac * 0.16
    }
}

/// Boss armor-strain critical tick level on the SFX bus: a warning cue, kept under the hits.
pub const ARMOR_STRAIN_TICK_GAIN: f32 = 0.42;
/// The tick is the boss laser charge sped up to the playback cap, so it is short and higher
/// than the laser telegraph it is borrowed from.
pub const ARMOR_STRAIN_TICK_SPEED: f32 = 1.35;
/// Minimum spacing between two armor-strain ticks (s), on top of the once-per-combo-window
/// edge trigger.
pub const ARMOR_STRAIN_TICK_MIN_GAP_SECS: f32 = 0.6;

/// Level of the armor-strain tick for a boss strain event in `band`, given the event's
/// (master- and spatially-scaled) SFX level `vol`: only the step into
/// [`ArmorStrainBand::Critical`] ticks.
pub fn armor_strain_tick_volume(band: ArmorStrainBand, vol: f32) -> Option<f32> {
    (band == ArmorStrainBand::Critical).then_some(vol * ARMOR_STRAIN_TICK_GAIN)
}

/// Loaded (or procedurally synthesized) gameplay SFX handles.
#[derive(Resource, Default)]
pub struct GameAudioAssets {
    pub hit_light: Option<Handle<AudioSource>>,
    pub hit_heavy: Option<Handle<AudioSource>>,
    pub buster_pellet: Option<Handle<AudioSource>>,
    pub buster_charged: Option<Handle<AudioSource>>,
    pub ko_blast: Option<Handle<AudioSource>>,
    pub hazard_hit: Option<Handle<AudioSource>>,
    pub jump: Option<Handle<AudioSource>>,
    pub boost_pad: Option<Handle<AudioSource>>,
    pub land: Option<Handle<AudioSource>>,
    pub spin_rev: Option<Handle<AudioSource>>,
    pub shield_block: Option<Handle<AudioSource>>,
    pub air_dodge: Option<Handle<AudioSource>>,
    pub slash_light: Option<Handle<AudioSource>>,
    pub slash_heavy: Option<Handle<AudioSource>>,
    pub counter_boom: Option<Handle<AudioSource>>,
    pub ground_slam: Option<Handle<AudioSource>>,
    pub side_blitz: Option<Handle<AudioSource>>,
    pub enemy_blink: Option<Handle<AudioSource>>,
    pub boss_laser_charge: Option<Handle<AudioSource>>,
    pub cyclone_spin: Option<Handle<AudioSource>>,
    pub smash_release: Option<Handle<AudioSource>>,
    pub fast_fall: Option<Handle<AudioSource>>,
    pub arcane_erupt: Option<Handle<AudioSource>>,
    pub jump_pad: Option<Handle<AudioSource>>,
    pub checkpoint: Option<Handle<AudioSource>>,
    pub collect_core: Option<Handle<AudioSource>>,
    pub collect_relic: Option<Handle<AudioSource>>,
    pub wall_break: Option<Handle<AudioSource>>,
    pub snowmobile_engine: Option<Handle<AudioSource>>,
    pub comms_chime: Option<Handle<AudioSource>>,
}

/// Marker for the single looping subtle low-rumble Stage 2 Snowmobile engine player.
#[derive(Component, Debug, Default)]
struct SnowmobileEngineLoop;

/// What the comms chime system saw last frame (dispatch visible + which beat).
#[derive(Debug, Default, Clone, Copy)]
struct CommsChimeTracker {
    visible: bool,
    beat: Option<StoryBeat>,
}

/// `true` when a comms dispatch has just opened: it became visible, or a different beat took
/// over the banner (e.g. a boss intro pre-empting stage chatter).
pub fn should_play_comms_chime(
    prev_visible: bool,
    prev_beat: Option<StoryBeat>,
    now_visible: bool,
    now_beat: Option<StoryBeat>,
) -> bool {
    now_visible && (!prev_visible || now_beat != prev_beat)
}

/// Snowmobile engine loop level: a quiet bed under the SFX bus, louder while boosting.
pub fn snowmobile_engine_volume(settings: &AudioSettings, boosting: bool) -> f32 {
    (settings.effective_sfx() * if boosting { 0.28 } else { 0.19 }).clamp(0.0, 0.35)
}

/// Plugin registering graceful Kenney SFX loading, procedural fallbacks, and looping BGM crossfades.
pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameAudioAssets>()
            .init_resource::<SfxGateState>()
            .init_resource::<SfxListener>()
            // Sent by the enemies plugin; registered here too (idempotent) since audio reads it.
            .add_message::<BossArmorStrainEvent>()
            .add_plugins(MusicPlugin)
            .add_systems(Startup, load_sfx_with_procedural_fallback)
            .add_systems(
                Update,
                (
                    update_sfx_listener,
                    (
                        play_combat_and_ko_sfx,
                        play_combat_visual_sfx,
                        play_movement_sfx,
                        play_boss_armor_strain_sfx,
                    ),
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, (sync_snowmobile_engine_audio, play_comms_chime));
    }
}

fn load_or_synthesize(
    rel_path: &str,
    asset_server: &AssetServer,
    audio_assets: &mut Assets<AudioSource>,
    freq_start: f32,
    freq_end: f32,
    duration_secs: f32,
    square_wave: bool,
) -> Handle<AudioSource> {
    if Path::new("assets").join(rel_path).exists() {
        asset_server.load(rel_path.to_string())
    } else {
        warn!(
            "Optional SFX missing at assets/{}; using procedural fallback tone.",
            rel_path
        );
        let bytes = synthesize_pcm_wav(freq_start, freq_end, duration_secs, square_wave);
        audio_assets.add(AudioSource {
            bytes: bytes.into(),
        })
    }
}

fn load_or_synthesize_rising(
    rel_path: &str,
    asset_server: &AssetServer,
    audio_assets: &mut Assets<AudioSource>,
    freq_start: f32,
    freq_end: f32,
    duration_secs: f32,
) -> Handle<AudioSource> {
    if Path::new("assets").join(rel_path).exists() {
        asset_server.load(rel_path.to_string())
    } else {
        let bytes = synthesize_rising_charge_wav(freq_start, freq_end, duration_secs);
        audio_assets.add(AudioSource {
            bytes: bytes.into(),
        })
    }
}

fn load_sfx_with_procedural_fallback(
    asset_server: Res<AssetServer>,
    mut audio_assets: ResMut<Assets<AudioSource>>,
    mut sfx: ResMut<GameAudioAssets>,
) {
    sfx.hit_light = Some(load_or_synthesize(
        "audio/sfx/hit_light.wav",
        &asset_server,
        &mut audio_assets,
        175.0,
        62.0,
        0.095,
        false,
    ));
    sfx.hit_heavy = Some(load_or_synthesize(
        "audio/sfx/hit_heavy.wav",
        &asset_server,
        &mut audio_assets,
        130.0,
        38.0,
        0.22,
        false,
    ));
    sfx.buster_pellet = Some(load_or_synthesize(
        "audio/sfx/buster_pellet.wav",
        &asset_server,
        &mut audio_assets,
        780.0,
        420.0,
        0.08,
        true,
    ));
    sfx.buster_charged = Some(load_or_synthesize(
        "audio/sfx/buster_charged.wav",
        &asset_server,
        &mut audio_assets,
        520.0,
        140.0,
        0.24,
        true,
    ));
    sfx.ko_blast = Some(load_or_synthesize(
        "audio/sfx/ko_blast.wav",
        &asset_server,
        &mut audio_assets,
        360.0,
        70.0,
        0.42,
        false,
    ));
    sfx.hazard_hit = Some(load_or_synthesize(
        "audio/sfx/hazard_hit.wav",
        &asset_server,
        &mut audio_assets,
        300.0,
        90.0,
        0.15,
        true,
    ));
    sfx.jump = Some(load_or_synthesize(
        "audio/sfx/jump.wav",
        &asset_server,
        &mut audio_assets,
        310.0,
        620.0,
        0.09,
        true,
    ));
    sfx.boost_pad = Some(load_or_synthesize(
        "audio/sfx/boost_pad.wav",
        &asset_server,
        &mut audio_assets,
        240.0,
        920.0,
        0.22,
        false,
    ));
    sfx.land = Some(load_or_synthesize(
        "audio/sfx/land.wav",
        &asset_server,
        &mut audio_assets,
        135.0,
        62.0,
        0.06,
        false,
    ));
    sfx.spin_rev = Some(load_or_synthesize(
        "audio/sfx/spin_rev.wav",
        &asset_server,
        &mut audio_assets,
        220.0,
        560.0,
        0.08,
        true,
    ));
    sfx.shield_block = Some(load_or_synthesize(
        "audio/sfx/shield_block.wav",
        &asset_server,
        &mut audio_assets,
        940.0,
        520.0,
        0.11,
        false,
    ));
    sfx.air_dodge = Some(load_or_synthesize(
        "audio/sfx/air_dodge.wav",
        &asset_server,
        &mut audio_assets,
        680.0,
        290.0,
        0.10,
        false,
    ));
    sfx.slash_light = Some(load_or_synthesize(
        "audio/sfx/slash_light.wav",
        &asset_server,
        &mut audio_assets,
        520.0,
        210.0,
        0.065,
        false,
    ));
    sfx.slash_heavy = Some(load_or_synthesize(
        "audio/sfx/slash_heavy.wav",
        &asset_server,
        &mut audio_assets,
        360.0,
        115.0,
        0.13,
        true,
    ));
    sfx.counter_boom = Some(load_or_synthesize(
        "audio/sfx/counter_boom.wav",
        &asset_server,
        &mut audio_assets,
        1040.0,
        180.0,
        0.24,
        true,
    ));
    sfx.ground_slam = Some(load_or_synthesize(
        "audio/sfx/ground_slam.wav",
        &asset_server,
        &mut audio_assets,
        165.0,
        48.0,
        0.22,
        true,
    ));
    sfx.side_blitz = Some(load_or_synthesize(
        "audio/sfx/side_blitz.wav",
        &asset_server,
        &mut audio_assets,
        440.0,
        980.0,
        0.14,
        true,
    ));
    sfx.enemy_blink = Some(load_or_synthesize(
        "audio/sfx/enemy_blink.wav",
        &asset_server,
        &mut audio_assets,
        880.0,
        340.0,
        0.12,
        false,
    ));
    sfx.boss_laser_charge = Some(load_or_synthesize_rising(
        "audio/sfx/boss_laser_charge.wav",
        &asset_server,
        &mut audio_assets,
        240.0,
        1280.0,
        0.42,
    ));
    sfx.cyclone_spin = Some(load_or_synthesize_rising(
        "audio/sfx/cyclone_spin.wav",
        &asset_server,
        &mut audio_assets,
        320.0,
        880.0,
        0.24,
    ));
    sfx.smash_release = Some(load_or_synthesize(
        "audio/sfx/smash_release.wav",
        &asset_server,
        &mut audio_assets,
        640.0,
        130.0,
        0.20,
        true,
    ));
    sfx.fast_fall = Some(load_or_synthesize(
        "audio/sfx/fast_fall.wav",
        &asset_server,
        &mut audio_assets,
        820.0,
        380.0,
        0.06,
        false,
    ));
    sfx.arcane_erupt = Some(load_or_synthesize(
        "audio/sfx/arcane_erupt.wav",
        &asset_server,
        &mut audio_assets,
        280.0,
        960.0,
        0.22,
        true,
    ));
    sfx.jump_pad = Some(load_or_synthesize_rising(
        "audio/sfx/jump_pad.wav",
        &asset_server,
        &mut audio_assets,
        220.0,
        960.0,
        0.18,
    ));
    sfx.checkpoint = Some(load_or_synthesize_rising(
        "audio/sfx/checkpoint.wav",
        &asset_server,
        &mut audio_assets,
        440.0,
        1180.0,
        0.28,
    ));
    sfx.collect_core = Some(load_or_synthesize(
        "audio/sfx/collect_core.wav",
        &asset_server,
        &mut audio_assets,
        740.0,
        1240.0,
        0.08,
        false,
    ));
    sfx.collect_relic = Some(load_or_synthesize_rising(
        "audio/sfx/collect_relic.wav",
        &asset_server,
        &mut audio_assets,
        520.0,
        1560.0,
        0.36,
    ));
    sfx.wall_break = Some(load_or_synthesize(
        "audio/sfx/wall_break.wav",
        &asset_server,
        &mut audio_assets,
        180.0,
        42.0,
        0.26,
        true,
    ));
    let engine_wav = synthesize_snowmobile_rumble_wav(1.0);
    sfx.snowmobile_engine = Some(audio_assets.add(AudioSource {
        bytes: engine_wav.into(),
    }));
    sfx.comms_chime = Some(if Path::new("assets").join(COMMS_CHIME_PATH).exists() {
        asset_server.load(COMMS_CHIME_PATH)
    } else {
        // Expected path: the chime is procedural unless someone drops in an authored file.
        audio_assets.add(AudioSource {
            bytes: synthesize_comms_chime_wav().into(),
        })
    });
}

/// Plays the radio chime once each time a comms dispatch opens during a stage. Skips while
/// paused (so resuming never re-chimes) and resets outside `Playing` (Title clears comms).
fn play_comms_chime(
    mut commands: Commands,
    state: Res<State<AppState>>,
    comms: Option<Res<StoryCommsState>>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut tracker: Local<CommsChimeTracker>,
) {
    let app_state = *state.get();
    if app_state == AppState::Paused {
        return;
    }
    let (visible, beat) = match comms.as_deref() {
        Some(c) if app_state == AppState::Playing => (c.current.is_some(), c.active_beat),
        _ => (false, None),
    };
    if should_play_comms_chime(tracker.visible, tracker.beat, visible, beat) {
        play_sfx(
            &mut commands,
            &sfx.comms_chime,
            settings.effective_sfx() * COMMS_CHIME_GAIN,
        );
    }
    tracker.visible = visible;
    tracker.beat = beat;
}

/// Writes a 16-bit mono PCM RIFF WAV around `samples`.
fn pcm16_mono_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Synthesizes the short two-tone "incoming transmission" radio chime (16-bit mono 22050 Hz):
/// a soft squelch tick, then 880 Hz followed by 1320 Hz (a rising fifth), each a bright
/// sine + 2nd harmonic with a fast attack and an exponential tail. About `0.26s` long.
pub fn synthesize_comms_chime_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 22_050;
    const TOTAL_SECS: f32 = 0.26;
    // (start, end, frequency) of the two tones.
    const TONES: [(f32, f32, f32); 2] = [(0.020, 0.105, 880.0), (0.115, 0.260, 1320.0)];
    const SQUELCH_SECS: f32 = 0.018;
    const PEAK: f32 = 0.50;

    let total = (TOTAL_SECS * SAMPLE_RATE as f32) as usize;
    let mut noise_state: u32 = 0x1234_5678;
    let mut samples = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let mut value = 0.0_f32;

        if t < SQUELCH_SECS {
            // Deterministic LCG noise burst for the radio "key-up" click.
            noise_state = noise_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (noise_state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            value += noise * 0.10 * (1.0 - t / SQUELCH_SECS);
        }

        for (start, end, freq) in TONES {
            if t >= start && t < end {
                let local = t - start;
                let attack = (local / 0.004).min(1.0);
                let release = ((end - t) / 0.012).min(1.0);
                let decay = (-local * 14.0).exp();
                let phase = std::f32::consts::TAU * freq * local;
                let tone = 0.78 * phase.sin() + 0.22 * (2.0 * phase).sin();
                value += tone * attack * release * decay * PEAK;
            }
        }

        samples.push((value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
    }
    pcm16_mono_wav(SAMPLE_RATE, &samples)
}

/// Synthesizes a clean, warm, seamless-loop subtle low-rumble Snowmobile engine loop (`64 Hz + 128 Hz`).
fn synthesize_snowmobile_rumble_wav(duration_secs: f32) -> Vec<u8> {
    let sample_rate: u32 = 22_050;
    let total_samples = (duration_secs * sample_rate as f32).round().max(1.0) as usize;
    let mut pcm: Vec<i16> = Vec::with_capacity(total_samples);
    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        // Exact integer cycle harmonics over 1.0s guarantee zero loop click!
        let base = (t * std::f32::consts::TAU * 62.0).sin() * 0.42;
        let harm2 = (t * std::f32::consts::TAU * 124.0).sin() * 0.24;
        let purr = (t * std::f32::consts::TAU * 186.0).sin() * 0.10;
        let flutter = 0.82 + 0.18 * (t * std::f32::consts::TAU * 16.0).sin();
        let sample = ((base + harm2 + purr) * flutter * 0.28).clamp(-1.0, 1.0);
        pcm.push((sample * i16::MAX as f32) as i16);
    }
    let data_bytes = (pcm.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in pcm {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Keeps a subtle low-rumble Snowmobile engine loop cleanly mixed beneath BGM while mounted.
#[allow(clippy::type_complexity)]
fn sync_snowmobile_engine_audio(
    mut commands: Commands,
    state: Res<State<AppState>>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    players: Query<(&KinematicBody, &SnowmobileRider), With<Player>>,
    mut loops: Query<(Entity, Option<&mut AudioSink>), With<SnowmobileEngineLoop>>,
) {
    let active_mount = if *state.get() == AppState::Playing {
        players
            .single()
            .ok()
            .filter(|(_, r)| r.mounted)
            .map(|(b, r)| (b.speed(), r.is_boosting()))
    } else {
        None
    };

    let Some((speed, boosting)) = active_mount else {
        for (e, _) in &loops {
            commands.entity(e).despawn();
        }
        return;
    };

    let target_vol = snowmobile_engine_volume(&settings, boosting);
    let target_speed = if boosting {
        1.26
    } else {
        (0.84 + (speed / 500.0) * 0.32).clamp(0.82, 1.24)
    };

    if let Some((_, maybe_sink)) = loops.iter_mut().next() {
        if let Some(mut sink) = maybe_sink {
            sink.set_volume(Volume::Linear(target_vol));
            sink.set_speed(target_speed);
        }
    } else if let Some(ref handle) = sfx.snowmobile_engine
        && target_vol > 0.005
    {
        commands.spawn((
            Name::new("SnowmobileEngineLoop"),
            SnowmobileEngineLoop,
            AudioPlayer::new(handle.clone()),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(target_vol))
                .with_speed(target_speed),
        ));
    }
}

fn play_sfx(commands: &mut Commands, handle: &Option<Handle<AudioSource>>, volume: f32) {
    play_sfx_with_speed(commands, handle, volume, 1.0);
}

fn play_sfx_with_speed(
    commands: &mut Commands,
    handle: &Option<Handle<AudioSource>>,
    volume: f32,
    speed: f32,
) {
    if volume <= 0.005 {
        return;
    }
    if let Some(source) = handle {
        commands.spawn((
            AudioPlayer::new(source.clone()),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(volume.clamp(0.0, 1.0)))
                .with_speed(speed.clamp(0.75, 1.35)),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn play_gated_sfx(
    commands: &mut Commands,
    gate: &mut SfxGateState,
    now_secs: f32,
    key: &'static str,
    is_hit: bool,
    vary_pitch: bool,
    handle: &Option<Handle<AudioSource>>,
    volume: f32,
) {
    if !gate.try_acquire(key, now_secs, is_hit) {
        return;
    }
    let speed = if vary_pitch { gate.next_pitch() } else { 1.0 };
    play_sfx_with_speed(commands, handle, volume, speed);
}

#[allow(clippy::too_many_arguments)]
fn play_movement_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    listener: Res<SfxListener>,
    players: Query<Entity, With<Player>>,
    mut move_events: MessageReader<MovementEvent>,
) {
    let base_vol = settings.effective_sfx();
    let now = time.elapsed_secs();
    for ev in move_events.read() {
        // Levy is always on screen; anything else is heard only near the camera.
        let gain = if players.contains(ev.entity) {
            1.0
        } else {
            spatial_sfx_gain(listener.center, ev.pos)
        };
        let vol = base_vol * gain;
        if vol <= 0.005 {
            continue;
        }
        match ev.kind {
            MovementFxKind::Jump | MovementFxKind::WallJump => {
                // Subtle cloth/air whoosh at -6 dB with natural pitch variation (zero fatiguing chirp!)
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "jump",
                    false,
                    true,
                    &sfx.jump,
                    vol * 0.50,
                );
            }
            MovementFxKind::WallBounce => {
                // Two of the densest files in the set (-11.5 / -9.7 dB RMS) fire together here.
                play_sfx(&mut commands, &sfx.ground_slam, vol * 0.70);
                play_sfx(&mut commands, &sfx.hit_heavy, vol * 0.60);
            }
            MovementFxKind::Land => {
                play_sfx(&mut commands, &sfx.land, vol * 0.55);
            }
            MovementFxKind::BoostPad
            | MovementFxKind::SpinDashRelease
            | MovementFxKind::MagRail => {
                play_sfx(&mut commands, &sfx.boost_pad, vol * 0.72);
            }
            MovementFxKind::VoltBlink => {
                play_sfx(&mut commands, &sfx.side_blitz, vol * 0.55);
            }
            MovementFxKind::JumpPad => {
                play_sfx(&mut commands, &sfx.jump_pad, vol * 0.75);
            }
            MovementFxKind::Checkpoint => {
                play_sfx(&mut commands, &sfx.checkpoint, vol * 0.85);
            }
            MovementFxKind::CollectCore => {
                play_sfx(&mut commands, &sfx.collect_core, vol * 0.72);
            }
            MovementFxKind::CollectRelic | MovementFxKind::CollectHeal => {
                play_sfx(&mut commands, &sfx.collect_relic, vol * 0.85);
            }
            MovementFxKind::WallBreak => {
                play_sfx(&mut commands, &sfx.wall_break, vol * 0.88);
            }
            MovementFxKind::SpinDashRev => {
                play_sfx(&mut commands, &sfx.spin_rev, vol * 0.55);
            }
            MovementFxKind::ShieldBlock => {
                play_sfx(&mut commands, &sfx.shield_block, vol * 0.80);
            }
            MovementFxKind::AirDodge | MovementFxKind::RollDodge | MovementFxKind::SpotDodge => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "dodge",
                    false,
                    true,
                    &sfx.air_dodge,
                    vol * 0.48,
                );
            }
            MovementFxKind::FastFall => {
                play_sfx(&mut commands, &sfx.fast_fall, vol * 0.45);
            }
            MovementFxKind::Taunt => {
                play_sfx(&mut commands, &sfx.boost_pad, vol * 0.7);
            }
            MovementFxKind::DiamondSwitch => {
                play_sfx(&mut commands, &sfx.checkpoint, vol * 0.85);
            }
            MovementFxKind::EraShift => {
                play_sfx(&mut commands, &sfx.collect_relic, vol * 0.90);
            }
            MovementFxKind::GravityFlip => {
                play_sfx(&mut commands, &sfx.enemy_blink, vol * 0.95);
            }
            MovementFxKind::SingularityPulse => {
                play_sfx(&mut commands, &sfx.arcane_erupt, vol * 0.90);
            }
            MovementFxKind::SnowmobileMount => {
                play_sfx(&mut commands, &sfx.spin_rev, vol * 0.90);
                play_sfx(&mut commands, &sfx.checkpoint, vol * 0.65);
            }
            MovementFxKind::SnowmobileBoost => {
                play_sfx(&mut commands, &sfx.boost_pad, vol * 0.90);
                play_sfx(&mut commands, &sfx.spin_rev, vol * 0.65);
            }
            MovementFxKind::SnowmobileDismount => {
                play_sfx(&mut commands, &sfx.jump_pad, vol);
            }
            MovementFxKind::LightningStrike => {
                play_sfx(&mut commands, &sfx.arcane_erupt, vol * 0.80);
                play_sfx(&mut commands, &sfx.ko_blast, vol * 0.50);
            }
            MovementFxKind::SingularityOvercharge => {
                play_sfx(&mut commands, &sfx.collect_relic, vol * 0.95);
                play_sfx(&mut commands, &sfx.counter_boom, vol * 0.72);
            }
            MovementFxKind::RiftEnter => {
                // Rift Gate swallows Levy: a low, slowed blink "whomp".
                play_sfx_with_speed(&mut commands, &sfx.enemy_blink, vol * 0.70, 0.80);
            }
            MovementFxKind::RiftExit => {
                // ...and spits him out of the partner gate with a bright dash crack.
                play_sfx_with_speed(&mut commands, &sfx.side_blitz, vol * 0.75, 1.12);
                play_sfx_with_speed(&mut commands, &sfx.enemy_blink, vol * 0.45, 1.25);
            }
        }
    }
}

fn play_combat_visual_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    listener: Res<SfxListener>,
    mut vis_events: MessageReader<CombatVisualEvent>,
) {
    let base_vol = settings.effective_sfx();
    let now = time.elapsed_secs();
    for ev in vis_events.read() {
        let vol = base_vol
            * combat_visual_pos(ev).map_or(1.0, |p| spatial_sfx_gain(listener.center, p));
        if vol <= 0.005 {
            continue;
        }
        match ev {
            CombatVisualEvent::SlashArc { heavy, .. } => {
                if *heavy {
                    play_gated_sfx(
                        &mut commands,
                        &mut gate,
                        now,
                        "slash_heavy",
                        false,
                        true,
                        &sfx.slash_heavy,
                        vol * 0.56,
                    );
                } else {
                    play_gated_sfx(
                        &mut commands,
                        &mut gate,
                        now,
                        "slash_light",
                        false,
                        true,
                        &sfx.slash_light,
                        vol * 0.46,
                    );
                }
            }
            CombatVisualEvent::CounterTrigger { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "counter_boom",
                    false,
                    false,
                    &sfx.counter_boom,
                    vol,
                );
            }
            CombatVisualEvent::GroundSlam { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "ground_slam",
                    false,
                    true,
                    &sfx.ground_slam,
                    vol,
                );
            }
            CombatVisualEvent::SideBlitz { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "side_blitz",
                    false,
                    true,
                    &sfx.side_blitz,
                    vol * 0.52,
                );
            }
            CombatVisualEvent::EnemyBlink { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "enemy_blink",
                    false,
                    true,
                    &sfx.enemy_blink,
                    vol * 0.85,
                );
            }
            CombatVisualEvent::BossLaserTelegraph { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "boss_laser_charge",
                    false,
                    false,
                    &sfx.boss_laser_charge,
                    vol * 0.90,
                );
            }
            CombatVisualEvent::CycloneSpin { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "cyclone_spin",
                    false,
                    true,
                    &sfx.cyclone_spin,
                    vol * 0.85,
                );
            }
            CombatVisualEvent::SmashChargeRelease { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "smash_release",
                    false,
                    true,
                    &sfx.smash_release,
                    vol,
                );
            }
            CombatVisualEvent::ArcanePillarTelegraph { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "arcane_tele",
                    false,
                    true,
                    &sfx.enemy_blink,
                    vol * 0.72,
                );
            }
            CombatVisualEvent::ArcanePillarErupt { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "arcane_erupt",
                    false,
                    true,
                    &sfx.arcane_erupt,
                    vol * 0.95,
                );
            }
            CombatVisualEvent::ChainLightningArc { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "chain_volt",
                    false,
                    true,
                    &sfx.side_blitz,
                    vol * 0.80,
                );
            }
            CombatVisualEvent::SingularityNovaDetonate { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "nova_detonate",
                    false,
                    false,
                    &sfx.counter_boom,
                    vol,
                );
            }
            CombatVisualEvent::GravityFlipWave { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "grav_flip_wave",
                    false,
                    false,
                    &sfx.boss_laser_charge,
                    vol * 0.85,
                );
            }
            CombatVisualEvent::KillSpark { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "kill_spark",
                    true,
                    false,
                    &sfx.counter_boom,
                    vol * 0.80,
                );
            }
            CombatVisualEvent::BlinkReticle { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "blink_reticle",
                    false,
                    true,
                    &sfx.enemy_blink,
                    vol * 0.45,
                );
            }
            CombatVisualEvent::FrostShatter { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "frost_shatter",
                    false,
                    true,
                    &sfx.wall_break,
                    vol * 0.72,
                );
            }
            CombatVisualEvent::BreakerArtStart { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "breaker_art_start",
                    true,
                    false,
                    &sfx.counter_boom,
                    vol * 0.95,
                );
            }
            CombatVisualEvent::BreakerArtStrike { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "breaker_art_strike",
                    false,
                    true,
                    &sfx.slash_heavy,
                    vol * 0.60,
                );
            }
            CombatVisualEvent::BreakerArtFinish { .. } => {
                play_gated_sfx(
                    &mut commands,
                    &mut gate,
                    now,
                    "breaker_art_finish",
                    true,
                    false,
                    &sfx.ko_blast,
                    vol * 0.90,
                );
            }
            CombatVisualEvent::ShockwaveRing { .. } => {}
        }
    }
}

/// Short rising tick when a boss's armor strains into the critical band (one more solid hit
/// breaks it out of the combo).
fn play_boss_armor_strain_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    listener: Res<SfxListener>,
    mut strain_events: MessageReader<BossArmorStrainEvent>,
) {
    let base_vol = settings.effective_sfx();
    let now = time.elapsed_secs();
    for ev in strain_events.read() {
        let vol = base_vol * spatial_sfx_gain(listener.center, ev.pos);
        let Some(vol) = armor_strain_tick_volume(ev.band, vol) else {
            continue;
        };
        if vol <= 0.005
            || !gate.try_acquire_spaced("boss_armor_strain", now, ARMOR_STRAIN_TICK_MIN_GAP_SECS)
        {
            continue;
        }
        play_sfx_with_speed(
            &mut commands,
            &sfx.boss_laser_charge,
            vol,
            ARMOR_STRAIN_TICK_SPEED,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn play_combat_and_ko_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    listener: Res<SfxListener>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut shot_events: MessageReader<BusterShotEvent>,
    mut ko_events: MessageReader<BlastZoneKoEvent>,
) {
    let base_vol = settings.effective_sfx();
    let now = time.elapsed_secs();
    for ev in hit_events.read() {
        let vol = base_vol * spatial_sfx_gain(listener.center, ev.hit_pos);
        if vol <= 0.005 {
            continue;
        }
        // Hit files are the densest in the set (hit_heavy -9.7 dB RMS, hit_light -12.8 dB vs
        // slash_light -31 dB) and fire on every multi-hit tick, so they sit well under unity.
        if ev.attacker == ev.target {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "hazard_hit",
                true,
                true,
                &sfx.hazard_hit,
                vol * HAZARD_HIT_GAIN,
            );
        } else if ev.is_charged || ev.knockback_mag >= 300.0 {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "hit_heavy",
                true,
                true,
                &sfx.hit_heavy,
                vol * HIT_HEAVY_GAIN,
            );
        } else {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "hit_light",
                true,
                true,
                &sfx.hit_light,
                vol * HIT_LIGHT_GAIN,
            );
        }
    }

    for shot in shot_events.read() {
        let vol = base_vol * spatial_sfx_gain(listener.center, shot.origin);
        if vol <= 0.005 {
            continue;
        }
        if shot.charged {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "buster_charged",
                false,
                true,
                &sfx.buster_charged,
                vol * 0.95,
            );
        } else {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "buster_pellet",
                false,
                true,
                &sfx.buster_pellet,
                vol * 0.80,
            );
        }
    }

    // KOs happen past the screen edge by definition, so the blast is never culled.
    let vol = base_vol;
    for _ko in ko_events.read() {
        // Gated so a multi-KO (e.g. BREAKER ART) doesn't stack several 1.5s blasts at once.
        play_gated_sfx(
            &mut commands,
            &mut gate,
            now,
            "ko_blast",
            false,
            false,
            &sfx.ko_blast,
            vol,
        );
    }
}

/// Synthesizes a valid 16-bit mono 22050 Hz RIFF WAV sweep buffer in pure Rust.
pub fn synthesize_pcm_wav(
    freq_start: f32,
    freq_end: f32,
    duration_secs: f32,
    square_wave: bool,
) -> Vec<u8> {
    let sample_rate: u32 = 22_050;
    let num_samples = ((sample_rate as f32) * duration_secs.max(0.02)) as usize;
    let data_bytes = (num_samples * 2) as u32;
    let file_size = 36 + data_bytes;

    let mut buf = Vec::with_capacity((44 + data_bytes) as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    let mut phase = 0.0_f32;
    for i in 0..num_samples {
        let t = i as f32 / num_samples as f32;
        let freq = freq_start + (freq_end - freq_start) * t;
        phase += std::f32::consts::TAU * freq / sample_rate as f32;
        let wave = if square_wave {
            if phase.sin() >= 0.0 { 1.0 } else { -1.0 }
        } else {
            phase.sin()
        };
        let env = (1.0 - t) * (1.0 - t);
        let sample = (wave * env * 0.35 * i16::MAX as f32) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
    }

    buf
}

/// Synthesizes a rising-envelope high-tension charge-up sweep for Vulcanus's Phase 2 laser telegraph!
fn synthesize_rising_charge_wav(freq_start: f32, freq_end: f32, duration_secs: f32) -> Vec<u8> {
    let sample_rate: u32 = 22_050;
    let num_samples = ((sample_rate as f32) * duration_secs.max(0.05)) as usize;
    let data_bytes = (num_samples * 2) as u32;
    let file_size = 36 + data_bytes;

    let mut buf = Vec::with_capacity((44 + data_bytes) as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    let mut phase = 0.0_f32;
    for i in 0..num_samples {
        let t = i as f32 / num_samples as f32;
        let freq = freq_start + (freq_end - freq_start) * t * t;
        phase += std::f32::consts::TAU * freq / sample_rate as f32;
        let harmonic = 0.65 * phase.sin() + 0.35 * (phase * 2.0).sin();
        let tremolo = 0.78 + 0.22 * (t * 28.0 * std::f32::consts::TAU).sin();
        // Swells smoothly up until right before firing, then crisp release tail
        let env = if t < 0.88 {
            (t / 0.88).sqrt()
        } else {
            ((1.0 - t) / 0.12).max(0.0)
        };
        let sample = (harmonic * tremolo * env * 0.40 * i16::MAX as f32) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
    }

    buf
}
