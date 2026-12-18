//! Headless tests for the audio mixer: the master fader, persisted settings (RON round-trip
//! through a temp file, never the real config), the comms/pause BGM duck, and the comms chime.

use std::path::PathBuf;
use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;

use crate::CoreLogicPlugin;
use crate::audio::music::{DUCK_ATTACK_SECS, DUCK_RELEASE_SECS, update_bgm_duck};
use crate::audio::{
    AudioSettings, BgmDuck, COMMS_DUCK_GAIN, MusicTrackId, PAUSE_DUCK_GAIN, bgm_channel_volume,
    bgm_duck_target, should_play_comms_chime, snowmobile_engine_volume, step_bgm_duck,
    synthesize_comms_chime_wav,
};
use crate::state::{AppState, GameStateCommand};
use crate::story::{StoryBeat, StoryCommsState};

const EPS: f32 = 1e-5;

/// Unique scratch path under the OS temp dir so tests never touch `assets/config/`.
fn temp_settings_path(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir()
        .join(format!("vb_audio_mix_{}_{tag}_{nanos}", std::process::id()))
        .join("audio_settings.ron")
}

fn remove_temp(path: &std::path::Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn test_master_volume_defaults_steps_and_clamps() {
    let mut s = AudioSettings::default();
    assert_eq!(s.master_volume, 1.0, "master defaults to unity");
    assert!(
        s.sfx_volume < s.music_volume,
        "default SFX gain must stay below BGM"
    );

    // Same 5% snapping and 0..=1 clamping as the music/SFX faders.
    s.adjust_master(-0.10);
    assert!((s.master_volume - 0.90).abs() < EPS);
    s.adjust_master(-0.33);
    assert!((s.master_volume - 0.55).abs() < EPS, "snaps to 5%: {}", s.master_volume);
    s.adjust_master(5.0);
    assert_eq!(s.master_volume, 1.0);
    s.adjust_master(-5.0);
    assert_eq!(s.master_volume, 0.0);
}

#[test]
fn test_master_volume_scales_every_bus() {
    let full = AudioSettings::default();
    assert!((full.effective_music() - full.music_volume).abs() < EPS);
    assert!((full.effective_sfx() - full.sfx_volume).abs() < EPS);

    let half = AudioSettings {
        master_volume: 0.5,
        ..AudioSettings::default()
    };
    // Music bus.
    assert!((half.effective_music() - 0.375).abs() < EPS);
    let music_full = bgm_channel_volume(1.0, &full, MusicTrackId::Stage1, 1.0);
    let music_half = bgm_channel_volume(1.0, &half, MusicTrackId::Stage1, 1.0);
    assert!((music_full - 0.75).abs() < EPS);
    assert!((music_half - music_full * 0.5).abs() < EPS);
    // Gameplay + UI SFX bus.
    assert!((half.effective_sfx() - 0.225).abs() < EPS);
    // Snowmobile engine loop.
    for boosting in [false, true] {
        let engine_full = snowmobile_engine_volume(&full, boosting);
        let engine_half = snowmobile_engine_volume(&half, boosting);
        assert!(engine_full > 0.0);
        assert!((engine_half - engine_full * 0.5).abs() < EPS);
    }

    // Master at zero silences everything.
    let muted = AudioSettings {
        master_volume: 0.0,
        ..AudioSettings::default()
    };
    assert_eq!(muted.effective_music(), 0.0);
    assert_eq!(muted.effective_sfx(), 0.0);
    assert_eq!(bgm_channel_volume(1.0, &muted, MusicTrackId::Boss, 1.0), 0.0);
    assert_eq!(snowmobile_engine_volume(&muted, true), 0.0);

    // The duck and the crossfade fade multiply on top of the master-scaled level.
    let ducked = bgm_channel_volume(0.5, &full, MusicTrackId::Stage1, COMMS_DUCK_GAIN);
    assert!((ducked - 0.5 * 0.75 * COMMS_DUCK_GAIN).abs() < EPS);
    // Hot masters are trimmed, never boosted.
    for track in [
        MusicTrackId::Stage2,
        MusicTrackId::BossBorealis,
        MusicTrackId::StageClear,
    ] {
        assert!(track.loudness_trim() < 1.0);
    }
    assert_eq!(MusicTrackId::Stage1.loudness_trim(), 1.0);
}

#[test]
fn test_audio_settings_ron_round_trip_and_fallbacks() {
    let path = temp_settings_path("roundtrip");
    assert!(!path.exists());

    // Missing file -> defaults.
    assert_eq!(AudioSettings::load_from_path(&path), AudioSettings::default());

    // Save (creates the folder) and load back.
    let custom = AudioSettings {
        master_volume: 0.65,
        music_volume: 0.40,
        sfx_volume: 0.85,
    };
    custom.save_to_path(&path).expect("save to temp path");
    assert!(path.exists());
    assert_eq!(AudioSettings::load_from_path(&path), custom);

    // Corrupt file -> defaults, silently.
    std::fs::write(&path, "this is not ron {{{").unwrap();
    assert_eq!(AudioSettings::load_from_path(&path), AudioSettings::default());

    // An older file without `master_volume` keeps its levels and gets master = 1.0.
    std::fs::write(&path, "(music_volume: 0.3, sfx_volume: 0.2)").unwrap();
    let old = AudioSettings::load_from_path(&path);
    assert_eq!(old.master_volume, 1.0);
    assert!((old.music_volume - 0.3).abs() < EPS);
    assert!((old.sfx_volume - 0.2).abs() < EPS);

    // Out-of-range values are clamped on load.
    std::fs::write(
        &path,
        "(master_volume: 3.0, music_volume: -1.0, sfx_volume: 0.5)",
    )
    .unwrap();
    let clamped = AudioSettings::load_from_path(&path);
    assert_eq!(clamped.master_volume, 1.0);
    assert_eq!(clamped.music_volume, 0.0);
    assert!((clamped.sfx_volume - 0.5).abs() < EPS);

    remove_temp(&path);
}

#[test]
fn test_bgm_duck_target_pure_function() {
    // Nothing on screen, not paused -> no duck.
    assert_eq!(bgm_duck_target(false, false, false), 1.0);
    // Dispatch on screen -> ducked.
    assert!((bgm_duck_target(false, true, false) - COMMS_DUCK_GAIN).abs() < EPS);
    assert!((COMMS_DUCK_GAIN - 0.55).abs() < EPS);
    // Boss intro beat -> ducked the same amount.
    assert!((bgm_duck_target(false, true, true) - COMMS_DUCK_GAIN).abs() < EPS);
    assert!((bgm_duck_target(false, false, true) - COMMS_DUCK_GAIN).abs() < EPS);
    // Pause alone keeps the existing 52% duck.
    assert!((bgm_duck_target(true, false, false) - PAUSE_DUCK_GAIN).abs() < EPS);
    // Pause + dispatch multiply.
    assert!(
        (bgm_duck_target(true, true, false) - PAUSE_DUCK_GAIN * COMMS_DUCK_GAIN).abs() < EPS
    );
}

#[test]
fn test_bgm_duck_ramps_down_fast_and_up_slow() {
    let dt = 1.0 / 60.0;
    let ducked = bgm_duck_target(false, true, false);

    // Ramp down: not there after 0.1s, there by ~0.25s.
    // The step clamps at the target, so these loops end on exact equality.
    let mut gain = 1.0;
    let mut frames_down = 0;
    while gain != ducked {
        gain = step_bgm_duck(gain, ducked, dt);
        assert!(gain >= ducked, "never undershoots");
        frames_down += 1;
        assert!(frames_down < 600, "duck never reached target");
    }
    let secs_down = frames_down as f32 * dt;
    assert!(
        (secs_down - DUCK_ATTACK_SECS).abs() <= dt + EPS,
        "duck-down took {secs_down}s"
    );

    // Ramp up: ~0.6s back to unity, never overshooting.
    let mut frames_up = 0;
    while gain != 1.0 {
        gain = step_bgm_duck(gain, 1.0, dt);
        assert!(gain <= 1.0, "never overshoots");
        frames_up += 1;
        assert!(frames_up < 600, "release never reached unity");
    }
    let secs_up = frames_up as f32 * dt;
    assert!(
        (secs_up - DUCK_RELEASE_SECS).abs() <= dt + EPS,
        "release took {secs_up}s"
    );
    assert_eq!(gain, 1.0);
    assert!(secs_up > secs_down, "release must be slower than attack");

    // Zero / negative dt holds the current level.
    assert_eq!(step_bgm_duck(0.8, 0.55, 0.0), 0.8);
    assert_eq!(step_bgm_duck(0.8, 1.0, -1.0), 0.8);
}

/// Steps the headless app at a fixed 60 FPS wall clock.
fn step_frames(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

#[test]
fn test_bgm_duck_follows_comms_dispatch_headless() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin, CoreLogicPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .init_resource::<BgmDuck>()
        .add_systems(Update, update_bgm_duck);
    app.finish();
    app.cleanup();
    app.update();

    // Title: no dispatch, no duck.
    step_frames(&mut app, 5);
    assert_eq!(app.world().resource::<BgmDuck>().gain, 1.0);

    // Entering a stage opens the intro dispatch -> BGM ducks within ~0.25s.
    app.world_mut().write_message(GameStateCommand::StartGame);
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Playing
    );
    assert!(app.world().resource::<StoryCommsState>().current.is_some());
    step_frames(&mut app, 30);
    let gain = app.world().resource::<BgmDuck>().gain;
    assert!((gain - COMMS_DUCK_GAIN).abs() < EPS, "ducked gain {gain}");

    // Pausing mid-dispatch stacks the pause duck on top.
    app.world_mut().write_message(GameStateCommand::TogglePause);
    app.update();
    step_frames(&mut app, 30);
    let gain = app.world().resource::<BgmDuck>().gain;
    assert!(
        (gain - PAUSE_DUCK_GAIN * COMMS_DUCK_GAIN).abs() < EPS,
        "pause + comms gain {gain}"
    );

    // Resume, then the dispatch closes -> music comes back up to full within ~0.6s.
    app.world_mut().write_message(GameStateCommand::ResumeGame);
    app.update();
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    step_frames(&mut app, 12);
    let mid = app.world().resource::<BgmDuck>().gain;
    assert!(mid < 1.0, "release is gradual, not a jump (gain {mid})");
    step_frames(&mut app, 60);
    assert_eq!(app.world().resource::<BgmDuck>().gain, 1.0);
}

#[test]
fn test_comms_chime_edges_and_waveform() {
    let intro = Some(StoryBeat::Stage1Intro);
    let boss = Some(StoryBeat::BossVulcanusIntro);
    // Opens -> chime.
    assert!(should_play_comms_chime(false, None, true, intro));
    // Still the same dispatch -> no repeat.
    assert!(!should_play_comms_chime(true, intro, true, intro));
    // Boss intro pre-empts chatter -> chime again.
    assert!(should_play_comms_chime(true, intro, true, boss));
    // Closing never chimes.
    assert!(!should_play_comms_chime(true, intro, false, None));
    assert!(!should_play_comms_chime(false, None, false, None));

    let wav = synthesize_comms_chime_wav();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
    assert_eq!(wav.len(), 44 + data_len);
    let samples: Vec<f32> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / i16::MAX as f32)
        .collect();
    let secs = samples.len() as f32 / 22_050.0;
    assert!((0.15..=0.40).contains(&secs), "chime is short: {secs}s");
    let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.2 && peak < 0.9, "audible but never clipping: {peak}");
    // Both tones are present: energy in the first-tone window and the second-tone window.
    let rms = |from: f32, to: f32| {
        let a = (from * 22_050.0) as usize;
        let b = ((to * 22_050.0) as usize).min(samples.len());
        (samples[a..b].iter().map(|s| s * s).sum::<f32>() / (b - a) as f32).sqrt()
    };
    assert!(rms(0.025, 0.095) > 0.05, "first tone missing");
    assert!(rms(0.120, 0.200) > 0.05, "second tone missing");
    // Ends at silence (no click at the tail).
    assert!(samples.last().unwrap().abs() < 0.01);
}
