//! Fixes from the third playtest (the 12:49 full-campaign run):
//!
//! - "Blocks the music every time I collect an item": keepsake, room and lockdown comms no
//!   longer duck the BGM. Only an act's opening briefing and boss intros do.
//! - "Didn't see what he was saying, didn't even finish reading it": Jump / Attack / Enter
//!   can't skip a boss-intro line until it has been up [`BOSS_LINE_MIN_READ_SECS`], and a
//!   boss spawned by its lockdown squares up for [`BOSS_ENGAGE_HOLD_SECS`] before attacking.
//! - Best ranks never go down when a later run scores lower.

use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;

use super::{physics_test_app, step_fixed_ticks};
use crate::audio::music::update_bgm_duck;
use crate::audio::{BgmDuck, COMMS_DUCK_GAIN};
use crate::enemies::{
    BOSS_ENGAGE_HOLD_SECS, BossEngageHold, BossState, EncounterPhase, EnemyArchetype,
    LockdownEncounter,
};
use crate::physics::{KinematicBody, SolidRect};
use crate::state::{AppState, CampaignState, GameStateCommand, StageId};
use crate::story::{BOSS_LINE_MIN_READ_SECS, StoryBeat, StoryCommsState};
use crate::CoreLogicPlugin;

const EPS: f32 = 1e-4;

fn step_frames(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

#[test]
fn test_only_briefings_and_boss_intros_duck_the_music() {
    // Every act's opening briefing ducks, as before.
    for zone in crate::stage_def::ZONES.iter() {
        for act in &zone.acts {
            assert!(act.intro_beat.ducks_music(), "{} intro", act.id);
        }
    }
    for beat in [
        StoryBeat::BossVulcanusIntro,
        StoryBeat::BossBorealisIntro,
        StoryBeat::BossVex9Intro,
        StoryBeat::BossArchitectIntro,
    ] {
        assert!(beat.ducks_music(), "{beat:?}");
    }
    // Keepsakes, room lines, lockdown chatter and clears play over the music.
    for beat in [
        StoryBeat::Relic1Compass,
        StoryBeat::Stage2Relic3Toy,
        StoryBeat::Foundry1Relic1Whistle,
        StoryBeat::Foundry1Overlook,
        StoryBeat::Foundry1ForemanDoor,
        StoryBeat::Foundry1Lockdown,
        StoryBeat::Foundry1Cleared,
        StoryBeat::Stage2SnowmobileMount,
        StoryBeat::PrologueMinaRoof,
        StoryBeat::BossBorealisDefeated,
    ] {
        assert!(!beat.ducks_music(), "{beat:?} must not duck the music");
    }

    let mut comms = StoryCommsState::default();
    assert!(!comms.ducks_music(), "nothing on screen");
    comms.trigger(StoryBeat::Foundry1Relic2Letter);
    assert!(comms.current.is_some());
    assert!(!comms.ducks_music(), "a keepsake line on screen");
    comms.skip_all();
    comms.trigger(StoryBeat::Foundry1Intro);
    assert!(comms.ducks_music(), "the act briefing");
}

#[test]
fn test_keepsake_pickup_comms_leave_the_bgm_at_full_level() {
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

    // The stage briefing still ducks.
    app.world_mut().write_message(GameStateCommand::StartGame);
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Playing
    );
    step_frames(&mut app, 30);
    let gain = app.world().resource::<BgmDuck>().gain;
    assert!((gain - COMMS_DUCK_GAIN).abs() < EPS, "briefing duck {gain}");

    // Briefing over: music back to full.
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    step_frames(&mut app, 60);
    assert_eq!(app.world().resource::<BgmDuck>().gain, 1.0);

    // Levy grabs a keepsake: its comms come up, the music does not move.
    let triggered = app
        .world_mut()
        .resource_mut::<StoryCommsState>()
        .trigger(StoryBeat::Foundry1Relic1Whistle);
    assert!(triggered);
    for _ in 0..90 {
        app.update();
        assert!(
            app.world().resource::<StoryCommsState>().current.is_some(),
            "keepsake comms stay up for the whole check"
        );
        assert_eq!(
            app.world().resource::<BgmDuck>().gain,
            1.0,
            "keepsake comms must not duck the BGM"
        );
    }
}

#[test]
fn test_boss_intro_lines_cannot_be_mashed_past() {
    let mut comms = StoryCommsState::default();
    comms.trigger(StoryBeat::BossBorealisIntro);
    assert!(comms.is_boss_intro_active());
    assert!(
        !comms.gameplay_advance_allowed(),
        "a boss line that just appeared can't be skipped by Jump / Attack / Enter"
    );
    comms.elapsed_in_line = BOSS_LINE_MIN_READ_SECS - 0.05;
    assert!(!comms.gameplay_advance_allowed());
    comms.elapsed_in_line = BOSS_LINE_MIN_READ_SECS;
    assert!(comms.gameplay_advance_allowed(), "once read, it can advance");
    const { assert!(BOSS_LINE_MIN_READ_SECS >= 1.2, "long enough to read a short line") };

    // Ordinary dispatches keep their instant Enter skip.
    let mut comms = StoryCommsState::default();
    comms.trigger(StoryBeat::Foundry1Overlook);
    assert!(comms.gameplay_advance_allowed());
}

/// A Vulcanus lockdown like the Citadel's: flat floor, left gate only.
fn vulcanus_lockdown(app: &mut App) {
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(2800.0, 196.0),
        Vec2::new(3500.0, 220.0),
    ));
    app.world_mut().spawn(LockdownEncounter {
        id: 3,
        title: "IRON TITAN: VULCANUS".to_string(),
        is_boss: true,
        trigger_x: 2900.0,
        min_x: 2820.0,
        max_x: 3460.0,
        floor_y: 220.0,
        arena_center: Vec2::new(3140.0, 312.0),
        spawn_right_gate: false,
        waves: vec![vec![(EnemyArchetype::FoundryBoss, Vec2::new(3300.0, 254.0))]],
        current_wave: 0,
        phase: EncounterPhase::Idle,
        active_enemies: Vec::new(),
        gate_entities: Vec::new(),
    });
}

#[test]
fn test_lockdown_boss_squares_up_before_its_first_attack() {
    let (mut app, _player) = physics_test_app(Vec2::new(2940.0, 240.0));
    // No briefing on screen: the hold alone must keep the boss still.
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    vulcanus_lockdown(&mut app);

    step_fixed_ticks(&mut app, 2);
    let boss = app
        .world_mut()
        .query_filtered::<Entity, With<BossState>>()
        .single(app.world())
        .expect("the lockdown spawns Vulcanus");
    let hold = *app
        .world()
        .get::<BossEngageHold>(boss)
        .expect("a lockdown boss starts squared up");
    assert!(hold.remaining > BOSS_ENGAGE_HOLD_SECS - 0.1);
    const { assert!(BOSS_ENGAGE_HOLD_SECS >= 1.2) };

    // Let it land, then it must hold its ground for the rest of the beat. (The lockdown's own
    // intro beat is skipped every tick: the hold is what's under test.)
    for _ in 0..20 {
        app.world_mut().resource_mut::<StoryCommsState>().skip_all();
        step_fixed_ticks(&mut app, 1);
    }
    let start_x = app.world().get::<KinematicBody>(boss).unwrap().position.x;
    let held_ticks = (BOSS_ENGAGE_HOLD_SECS * 60.0) as usize - 26;
    for _ in 0..held_ticks {
        app.world_mut().resource_mut::<StoryCommsState>().skip_all();
        step_fixed_ticks(&mut app, 1);
        let x = app.world().get::<KinematicBody>(boss).unwrap().position.x;
        assert!(
            (x - start_x).abs() < 0.5,
            "Vulcanus moved during his engage hold ({start_x} -> {x})"
        );
    }

    // Then the hold ends and the fight starts.
    for _ in 0..12 {
        app.world_mut().resource_mut::<StoryCommsState>().skip_all();
        step_fixed_ticks(&mut app, 1);
    }
    assert!(
        app.world().get::<BossEngageHold>(boss).is_none(),
        "the hold must run out"
    );
    let mut moved = false;
    for _ in 0..180 {
        app.world_mut().resource_mut::<StoryCommsState>().skip_all();
        step_fixed_ticks(&mut app, 1);
        let x = app.world().get::<KinematicBody>(boss).unwrap().position.x;
        if (x - start_x).abs() > 4.0 {
            moved = true;
            break;
        }
    }
    assert!(moved, "Vulcanus never engaged after the hold");
}

#[test]
fn test_boss_engage_hold_waits_for_the_intro_monologue() {
    let (mut app, _player) = physics_test_app(Vec2::new(2940.0, 240.0));
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    vulcanus_lockdown(&mut app);
    step_fixed_ticks(&mut app, 2);
    let boss = app
        .world_mut()
        .query_filtered::<Entity, With<BossState>>()
        .single(app.world())
        .unwrap();

    // The monologue plays: the hold must not tick down underneath it.
    {
        let mut comms = app.world_mut().resource_mut::<StoryCommsState>();
        comms.skip_all();
        comms.triggered.clear();
        comms.trigger(StoryBeat::BossVulcanusIntro);
    }
    step_fixed_ticks(&mut app, 120);
    assert!(
        app.world()
            .resource::<StoryCommsState>()
            .is_boss_intro_active(),
        "monologue still up"
    );
    let hold = app.world().get::<BossEngageHold>(boss).copied();
    assert!(
        hold.is_some_and(|h| h.remaining > BOSS_ENGAGE_HOLD_SECS - 0.1),
        "the hold starts after the speech, not under it ({hold:?})"
    );
}

#[test]
fn test_best_rank_never_drops_after_a_worse_run() {
    let mut campaign = CampaignState::default();
    campaign.record_stage_stats(StageId::Stage2Cryo, "A", 120.0, [true, false, false]);
    campaign.record_stage_stats(StageId::Stage2Cryo, "B", 130.0, [false, true, false]);
    assert_eq!(
        campaign.stage_best_ranks[StageId::Stage2Cryo.index()].as_deref(),
        Some("A"),
        "a Rank B run must not overwrite a saved A"
    );
    assert_eq!(
        campaign.found_keepsakes[StageId::Stage2Cryo.index()],
        [true, true, false],
        "keepsakes from both runs are kept"
    );
    campaign.record_stage_stats(StageId::Stage2Cryo, "S", 100.0, [false; 3]);
    assert_eq!(
        campaign.stage_best_ranks[StageId::Stage2Cryo.index()].as_deref(),
        Some("S")
    );

    campaign.record_act_clear("foundry_act1", "S", 300.0, [true; 3]);
    campaign.record_act_clear("foundry_act1", "C", 400.0, [false; 3]);
    assert_eq!(
        campaign.act_records["foundry_act1"].best_rank.as_deref(),
        Some("S")
    );
}
