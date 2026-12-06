//! Audio subsystem: gameplay SFX (Kenney CC0 `.wav` + deterministic pure-Rust PCM fallback)
//! and looping BGM with Stage → Boss crossfading (`music.rs`) + live volume settings.

pub mod music;

use std::collections::HashMap;
use std::path::Path;

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::combat::{BusterShotEvent, CombatHitEvent, CombatVisualEvent};
use crate::enemies::BlastZoneKoEvent;
use crate::physics::{KinematicBody, MovementEvent, MovementFxKind, SnowmobileRider};
use crate::player::Player;
use crate::state::AppState;

pub use music::{AudioSettings, MusicPlugin, MusicTrackId, MusicTracks};

/// Minimum cooldown (`70ms`) between identical combat SFX triggers to eliminate audio spam
/// during multi-hit attacks (e.g. Hurricane Sword Spin / Cyclone hits).
pub const COMBAT_SFX_COOLDOWN_SECS: f32 = 0.070;

/// Maximum overlapping hit sounds allowed within any `120ms` burst window.
pub const MAX_CONCURRENT_HIT_SFX: usize = 3;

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

    /// Deterministic `±8%` playback speed/pitch factor (`0.92..=1.08`) for natural combo feel!
    pub fn next_pitch(&mut self) -> f32 {
        // Golden-ratio Weyl sequence gives well-spread non-repeating pitch offsets cleanly!
        self.pitch_step = self.pitch_step.wrapping_add(1);
        let frac = ((self.pitch_step as f32) * 0.618_034).fract();
        0.92 + frac * 0.16
    }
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
}

/// Marker for the single looping subtle low-rumble Stage 2 Snowmobile engine player.
#[derive(Component, Debug, Default)]
struct SnowmobileEngineLoop;

/// Plugin registering graceful Kenney SFX loading, procedural fallbacks, and looping BGM crossfades.
pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameAudioAssets>()
            .init_resource::<SfxGateState>()
            .add_plugins(MusicPlugin)
            .add_systems(Startup, load_sfx_with_procedural_fallback)
            .add_systems(
                Update,
                (
                    play_combat_and_ko_sfx,
                    play_combat_visual_sfx,
                    play_movement_sfx,
                )
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, sync_snowmobile_engine_audio);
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

    let target_vol = (settings.sfx_volume * if boosting { 0.28 } else { 0.19 }).clamp(0.0, 0.35);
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

fn play_movement_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    mut move_events: MessageReader<MovementEvent>,
) {
    let vol = settings.sfx_volume;
    let now = time.elapsed_secs();
    for ev in move_events.read() {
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
                play_sfx(&mut commands, &sfx.ground_slam, vol * 0.90);
                play_sfx(&mut commands, &sfx.hit_heavy, vol * 0.85);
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
                play_sfx(&mut commands, &sfx.arcane_erupt, vol * 0.95);
                play_sfx(&mut commands, &sfx.ko_blast, vol * 0.55);
            }
            MovementFxKind::SingularityOvercharge => {
                play_sfx(&mut commands, &sfx.collect_relic, vol * 0.95);
                play_sfx(&mut commands, &sfx.counter_boom, vol * 0.72);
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
    mut vis_events: MessageReader<CombatVisualEvent>,
) {
    let vol = settings.sfx_volume;
    let now = time.elapsed_secs();
    for ev in vis_events.read() {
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
                    vol * 1.05,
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
                    vol * 1.05,
                );
            }
            CombatVisualEvent::ShockwaveRing { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn play_combat_and_ko_sfx(
    mut commands: Commands,
    time: Res<Time>,
    sfx: Res<GameAudioAssets>,
    settings: Res<AudioSettings>,
    mut gate: ResMut<SfxGateState>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut shot_events: MessageReader<BusterShotEvent>,
    mut ko_events: MessageReader<BlastZoneKoEvent>,
) {
    let vol = settings.sfx_volume;
    let now = time.elapsed_secs();
    for ev in hit_events.read() {
        if ev.attacker == ev.target {
            play_gated_sfx(
                &mut commands,
                &mut gate,
                now,
                "hazard_hit",
                true,
                true,
                &sfx.hazard_hit,
                vol,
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
                vol,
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
                vol * 0.90,
            );
        }
    }

    for shot in shot_events.read() {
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

    for _ko in ko_events.read() {
        play_sfx(&mut commands, &sfx.ko_blast, vol);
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
