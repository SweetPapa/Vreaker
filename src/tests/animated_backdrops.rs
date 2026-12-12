//! Headless tests for data-driven animated parallax backdrops (`src/backdrop_manifest.rs`
//! and `src/rendering/animated_backdrop.rs`).

use std::path::Path;
use std::time::Duration;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;

use crate::backdrop_manifest::{
    AnimatedBackdropManifest, BackdropPlayback, MAX_BACKDROP_ATLAS_DIM,
};
use crate::rendering::animated_backdrop::{AnimatedBackdropSprite, tick_animated_backdrops};
use crate::state::{AppState, CAMPAIGN_ORDER, CampaignState, StageId};

fn sample_manifest(playback: BackdropPlayback) -> AnimatedBackdropManifest {
    AnimatedBackdropManifest {
        atlas_path: "textures/backdrops/test/bg_far_anim.png".to_string(),
        frame_size: (320, 180),
        columns: 4,
        rows: 2,
        frame_count: 6,
        fps: 10.0,
        playback,
        parallax_x: Some(0.18),
        parallax_y: Some(0.08),
        tint: Some((0.8, 0.85, 0.95, 1.0)),
    }
}

#[test]
fn test_backdrop_manifest_validation_and_frame_rects() {
    let m = sample_manifest(BackdropPlayback::Loop);
    m.validate().expect("sample manifest is valid");
    assert_eq!(m.capacity(), 8);
    assert_eq!(m.atlas_dimensions(), (1280, 360));
    assert!((m.cycle_secs() - 0.6).abs() < 1e-4);

    // Row 0, col 0 -> (0,0)..(320,180)
    assert_eq!(m.frame_rect(0), Rect::new(0.0, 0.0, 320.0, 180.0));
    // Row 0, col 3 -> (960,0)..(1280,180)
    assert_eq!(m.frame_rect(3), Rect::new(960.0, 0.0, 1280.0, 180.0));
    // Row 1, col 1 -> (320,180)..(640,360)
    assert_eq!(m.frame_rect(5), Rect::new(320.0, 180.0, 640.0, 360.0));
    // Out-of-range frame clamps cleanly to last valid frame (5).
    assert_eq!(m.frame_rect(99), m.frame_rect(5));

    // Reject oversized atlases exceeding portable GPU texture limit.
    let mut huge = m.clone();
    huge.frame_size = (640, 360);
    huge.columns = (MAX_BACKDROP_ATLAS_DIM / 640) + 2;
    assert!(huge.validate().is_err());

    // Reject frame_count > columns * rows.
    let mut overflow = m.clone();
    overflow.frame_count = 9;
    assert!(overflow.validate().is_err());

    // Reject non-positive fps.
    let mut bad_fps = m.clone();
    bad_fps.fps = 0.0;
    assert!(bad_fps.validate().is_err());
}

#[test]
fn test_backdrop_playback_loop_and_ping_pong() {
    let loop_m = sample_manifest(BackdropPlayback::Loop);
    let seq: Vec<u32> = (0..10)
        .map(|i| loop_m.frame_at_time(i as f32 * 0.1 + 0.001))
        .collect();
    assert_eq!(seq, vec![0, 1, 2, 3, 4, 5, 0, 1, 2, 3]);

    let pp_m = sample_manifest(BackdropPlayback::PingPong);
    assert!((pp_m.cycle_secs() - 1.0).abs() < 1e-4);
    let pp_seq: Vec<u32> = (0..12)
        .map(|i| pp_m.frame_at_time(i as f32 * 0.1 + 0.001))
        .collect();
    assert_eq!(pp_seq, vec![0, 1, 2, 3, 4, 5, 4, 3, 2, 1, 0, 1]);
}

#[test]
fn test_animated_backdrop_system_advances_and_freezes_when_paused() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
        .init_state::<AppState>()
        .add_systems(Update, tick_animated_backdrops);

    let m = sample_manifest(BackdropPlayback::Loop);
    let entity = app
        .world_mut()
        .spawn((
            AnimatedBackdropSprite::new(m.clone()),
            Sprite {
                rect: Some(m.frame_rect(0)),
                ..default()
            },
        ))
        .id();

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();

    // Advance by 0.25s at 10 fps -> frame 2.
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(250)));
    app.update();
    assert_eq!(
        app.world().get::<AnimatedBackdropSprite>(entity).unwrap().current_frame,
        2
    );
    assert_eq!(
        app.world().get::<Sprite>(entity).unwrap().rect,
        Some(m.frame_rect(2))
    );

    // Pause and advance time: backdrop frame MUST stay frozen!
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Paused);
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.update();
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)));
    app.update();
    assert_eq!(
        app.world().get::<AnimatedBackdropSprite>(entity).unwrap().current_frame,
        2,
        "animated backdrop must freeze while AppState::Paused"
    );
}

#[test]
fn test_campaign_backdrop_ids_cover_every_stage() {
    let mut campaign = CampaignState::default();

    campaign.select_stage(StageId::Prologue);
    assert_eq!(campaign.active_backdrop_id(), "prologue");

    campaign.select_stage_act(StageId::Stage1Foundry, 0);
    assert_eq!(campaign.active_backdrop_id(), "foundry");
    campaign.select_stage_act(StageId::Stage1Foundry, 1);
    assert_eq!(campaign.active_backdrop_id(), "foundry");

    campaign.select_stage(StageId::Stage2Cryo);
    assert_eq!(campaign.active_backdrop_id(), "cryo");

    campaign.select_stage(StageId::Stage3OrbitalSpire);
    assert_eq!(campaign.active_backdrop_id(), "spire");

    campaign.select_stage(StageId::Stage4AegisPrime);
    assert_eq!(campaign.active_backdrop_id(), "aegis");
}

#[test]
fn test_shipped_animated_backdrop_manifests_are_valid() {
    let root = Path::new("assets/textures/backdrops");
    if !root.exists() {
        return;
    }
    let mut checked = 0usize;
    for stage in CAMPAIGN_ORDER {
        let mut campaign = CampaignState::default();
        for act_idx in 0..stage.acts().len() {
            campaign.select_stage_act(stage, act_idx);
            let id = campaign.active_backdrop_id();
            for slot in ["far", "mid", "near"] {
                let rel = AnimatedBackdropManifest::manifest_rel_path(id, slot);
                let disk = Path::new("assets").join(&rel);
                if disk.exists() {
                    let manifest = AnimatedBackdropManifest::load_from_file(&disk)
                        .unwrap_or_else(|e| panic!("invalid backdrop manifest {}: {e}", disk.display()));
                    let atlas = Path::new("assets").join(&manifest.atlas_path);
                    assert!(
                        atlas.exists(),
                        "manifest {} references missing atlas {}",
                        disk.display(),
                        atlas.display()
                    );
                    // Read PNG IHDR width/height directly (bytes 16..24) to confirm exact atlas dimensions.
                    let header = std::fs::read(&atlas)
                        .unwrap_or_else(|e| panic!("failed reading {}: {e}", atlas.display()));
                    assert!(header.len() >= 24 && &header[0..8] == b"\x89PNG\r\n\x1a\n");
                    let png_w = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
                    let png_h = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
                    assert_eq!(
                        (png_w, png_h),
                        manifest.atlas_dimensions(),
                        "atlas {} pixel dimensions mismatch manifest {}",
                        atlas.display(),
                        disk.display()
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(
        checked >= 5,
        "expected animated backdrops for all 5 campaign zones, found {checked}"
    );
}
