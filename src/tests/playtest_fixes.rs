//! Regression tests for the issues found in the 2026-12-06 full-campaign playtest.

use bevy::prelude::*;

/// Boots the real state, input, audio and UI plugins headlessly, as `cargo run` would.
fn ui_boot_app() -> App {
    use bevy::asset::AssetPlugin;
    use bevy::state::app::StatesPlugin;
    use crate::audio::GameAudioPlugin;
    use crate::input::GameInputPlugin;
    use crate::state::GameStatePlugin;
    use crate::ui::GameUiPlugin;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        StatesPlugin,
        GameStatePlugin,
        GameInputPlugin,
        GameAudioPlugin,
        GameUiPlugin,
    ));
    app.init_asset::<Image>()
        .init_asset::<AudioSource>()
        .add_message::<bevy::window::WindowResized>();
    app
}

fn descendants(world: &World, root: Entity, out: &mut Vec<Entity>) {
    if let Some(children) = world.get::<Children>(root) {
        for child in children.iter() {
            out.push(child);
            descendants(world, child, out);
        }
    }
}

/// Playtest 00:00 vs 10:58: the key art was missing on a cold boot and only appeared after
/// returning to the title. The first Title screen is built before any Startup system runs.
#[test]
fn test_title_key_art_shows_on_cold_boot() {
    let mut app = ui_boot_app();
    app.finish();
    app.cleanup();
    // On a cold boot Bevy runs `StateTransition` (and so `OnEnter(Title)`) before PreStartup
    // and Startup. Run exactly that schedule to reproduce the first frame.
    app.world_mut().run_schedule(bevy::state::state::StateTransition);

    let world = app.world_mut();
    let root = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == "TitleScreenRoot")
        .map(|(e, _)| e)
        .expect("the title screen is spawned on the first frame");

    let mut nodes = Vec::new();
    descendants(world, root, &mut nodes);
    let asset_server = world.resource::<AssetServer>().clone();
    let has_key_art = nodes.iter().any(|&e| {
        world.get::<ImageNode>(e).is_some_and(|img| {
            asset_server
                .get_path(img.image.id())
                .is_some_and(|p| p.path().ends_with("title_key_art.png"))
        })
    });
    assert!(has_key_art, "the cold-boot title screen must show ui/title_key_art.png");
}

// ---------------------------------------------------------------------------------------------
// Screen KO and stunlock limits (playtest 02:52: Levy survived to 328%, and Singularity Nova
// into Plasma Blitz could hold a wave in hitstun indefinitely).
// ---------------------------------------------------------------------------------------------

use std::collections::HashSet;

use super::{physics_test_app, step_fixed_ticks};
use crate::combat::{DamagePercent, Hitbox, Hitstun, LaunchTrail, StunImmunity, Team};
use crate::enemies::{
    BlastEdge, BlastZoneKoEvent, EnemyArchetype, STUNLOCK_BREAK_SECS, STUNLOCK_CHAIN_GRACE_SECS,
    StunChain, spawn_stage_enemy,
};
use crate::physics::{KinematicBody, SolidRect};
use crate::state::PlayerStocks;

/// A wide open floor with no blast zone nearby, like the middle of a long stage.
fn open_stage(player_at: Vec2) -> (App, Entity) {
    let (mut app, player) = physics_test_app(player_at);
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-1200.0, -32.0),
        Vec2::new(4000.0, 0.0),
    ));
    step_fixed_ticks(&mut app, 2);
    (app, player)
}

fn spawn_light(app: &mut App, at: Vec2) -> Entity {
    let enemy = {
        let mut commands = app.world_mut().commands();
        spawn_stage_enemy(&mut commands, EnemyArchetype::LightStriker, at, false, None)
    };
    app.world_mut().flush();
    enemy
}

/// A one-off hitbox on top of `target`, as an attack's active frame would be.
#[allow(clippy::too_many_arguments)]
fn strike(app: &mut App, owner: Entity, team: Team, target: Entity, base_kb: f32, kb_scale: f32, angle_deg: f32) {
    let at = app.world().get::<KinematicBody>(target).unwrap().position;
    app.world_mut().spawn((
        Hitbox {
            owner,
            team,
            offset: Vec2::ZERO,
            radius: 24.0,
            damage: 1.0,
            base_kb,
            kb_scale,
            momentum_mult: 0.0,
            angle_deg,
            attacker_speed: 0.0,
            facing: 1.0,
            lifetime: Timer::from_seconds(0.05, TimerMode::Once),
            piercing: false,
            despawn_on_expire: true,
            recoil_bounce_vy: None,
            hit_entities: HashSet::new(),
            is_charged: false,
            min_hitstop_frames: 0,
        },
        Transform::from_translation(at.extend(0.0)),
    ));
}

fn ko_events(app: &App) -> Vec<BlastZoneKoEvent> {
    let messages = app.world().resource::<Messages<BlastZoneKoEvent>>();
    messages.get_cursor().read(messages).copied().collect()
}

#[test]
fn test_hard_launch_in_an_open_stage_is_a_screen_ko() {
    for (percent, expect_ko) in [(20.0, false), (170.0, true)] {
        let (mut app, player) = open_stage(Vec2::new(-300.0, 18.0));
        let enemy = spawn_light(&mut app, Vec2::new(0.0, 22.0));
        step_fixed_ticks(&mut app, 2);
        app.world_mut().get_mut::<DamagePercent>(enemy).unwrap().0 = percent;

        strike(&mut app, player, Team::Player, enemy, 240.0, 2.6, 38.0);
        step_fixed_ticks(&mut app, 2);
        assert_eq!(
            app.world().get::<LaunchTrail>(enemy).is_some(),
            expect_ko,
            "only a strong launch leaves a trail (at {percent}%)"
        );
        step_fixed_ticks(&mut app, 118);

        let kos = ko_events(&app);
        if expect_ko {
            assert!(app.world().get_entity(enemy).is_err(), "launched a screen away at {percent}% is a KO");
            assert!(
                kos.iter().any(|k| !k.is_player && k.edge == BlastEdge::Right),
                "the KO is reported on the edge it flew toward: {kos:?}"
            );
        } else {
            assert!(app.world().get_entity(enemy).is_ok(), "a {percent}% hit is not a KO");
            assert!(kos.is_empty(), "no KO at {percent}%: {kos:?}");
        }
    }
}

#[test]
fn test_levy_is_screen_kod_at_high_percent_but_not_at_low_percent() {
    for (percent, expect_ko) in [(60.0, false), (210.0, true)] {
        let (mut app, player) = open_stage(Vec2::new(0.0, 18.0));
        let attacker = app.world_mut().spawn_empty().id();
        app.world_mut().get_mut::<DamagePercent>(player).unwrap().0 = percent;
        app.world_mut().entity_mut(player).remove::<StunImmunity>();
        let stocks_before = app.world().resource::<PlayerStocks>().remaining;

        // A typical enemy finisher: base 210, scale 2.3, launching low at 20 degrees.
        strike(&mut app, attacker, Team::Enemy, player, 210.0, 2.3, 20.0);
        step_fixed_ticks(&mut app, 120);

        let stocks_after = app.world().resource::<PlayerStocks>().remaining;
        let player_kos = ko_events(&app).into_iter().filter(|k| k.is_player).count();
        if expect_ko {
            assert_eq!(stocks_after + 1, stocks_before, "a {percent}% launch costs a stock");
            assert_eq!(player_kos, 1);
        } else {
            assert_eq!(stocks_after, stocks_before, "a {percent}% hit doesn't cost a stock");
            assert_eq!(player_kos, 0);
        }
    }
}

#[test]
fn test_stun_chain_survives_short_gaps_and_resets_after_a_real_break() {
    let dt = 1.0 / 60.0;
    let mut chain = StunChain::default();
    // 1 s in hitstun, a gap shorter than the grace, 1 s more: still one chain.
    for _ in 0..60 {
        assert!(!chain.tick(true, dt));
    }
    for _ in 0..((STUNLOCK_CHAIN_GRACE_SECS * 60.0) as usize - 2) {
        assert!(!chain.tick(false, dt));
    }
    for _ in 0..60 {
        assert!(!chain.tick(true, dt));
    }
    assert!(chain.held_secs > 1.9);
    // A real break (longer than the grace) starts over.
    for _ in 0..((STUNLOCK_CHAIN_GRACE_SECS * 60.0) as usize + 2) {
        chain.tick(false, dt);
    }
    assert_eq!(chain.held_secs, 0.0);
    // Held for the full limit: it breaks free.
    let ticks = (STUNLOCK_BREAK_SECS * 60.0).ceil() as usize;
    let broke = (0..ticks + 1).any(|_| chain.tick(true, dt));
    assert!(broke, "held for {STUNLOCK_BREAK_SECS}s breaks free");
}

#[test]
fn test_an_enemy_held_in_hitstun_too_long_breaks_free() {
    let (mut app, player) = open_stage(Vec2::new(-200.0, 18.0));
    let enemy = spawn_light(&mut app, Vec2::new(0.0, 22.0));
    step_fixed_ticks(&mut app, 2);

    // Light jabs every 10 ticks keep it in hitstun without launching it.
    let mut broke_at = None;
    for i in 0..40 {
        strike(&mut app, player, Team::Player, enemy, 60.0, 0.0, 0.0);
        step_fixed_ticks(&mut app, 10);
        if app.world().get::<StunImmunity>(enemy).is_some() {
            broke_at = Some(i);
            break;
        }
    }
    let jabs = broke_at.expect("a stunlocked enemy breaks free") + 1;
    let held = jabs as f32 * 10.0 / 60.0;
    assert!(
        held >= STUNLOCK_BREAK_SECS - 0.2,
        "it doesn't break free early (after {held:.2}s)"
    );
    assert!(app.world().get::<Hitstun>(enemy).is_none(), "breaking free drops the hitstun");

    // While its armor lasts, another jab does damage but no hitstun.
    let before = app.world().get::<DamagePercent>(enemy).unwrap().0;
    strike(&mut app, player, Team::Player, enemy, 60.0, 0.0, 0.0);
    step_fixed_ticks(&mut app, 2);
    assert!(app.world().get::<DamagePercent>(enemy).unwrap().0 > before);
    assert!(app.world().get::<Hitstun>(enemy).is_none(), "the armor ignores hitstun");
}

#[test]
fn test_launch_markers_sit_on_the_right_screen_edge_in_whole_pixels() {
    use crate::rendering::launch_indicators::{edge_for_direction, edge_marker_placement};
    use crate::rendering::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};

    assert_eq!(edge_for_direction(Vec2::new(5.0, 1.0)), BlastEdge::Right);
    assert_eq!(edge_for_direction(Vec2::new(-5.0, 4.0)), BlastEdge::Left);
    assert_eq!(edge_for_direction(Vec2::new(1.0, 3.0)), BlastEdge::Top);
    assert_eq!(edge_for_direction(Vec2::new(1.0, -3.0)), BlastEdge::Bottom);

    let cam = Vec2::new(1000.3, 240.6);
    let half = Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32) * 0.5;
    // An enemy launched far off to the right and a little up.
    let (pos, angle) = edge_marker_placement(cam, Vec2::new(2200.0, 300.0), BlastEdge::Right);
    assert_eq!(pos, pos.round(), "whole pixels");
    assert!((pos.x - cam.x) > half.x - 16.0 && (pos.x - cam.x) < half.x, "on the right edge");
    assert!((pos.y - 300.0).abs() < 1.0, "level with the enemy");
    assert_eq!(angle, 0.0);
    // Far above and off to the left: clamped into the top edge, pointing up.
    let (pos, angle) = edge_marker_placement(cam, Vec2::new(-4000.0, 5000.0), BlastEdge::Top);
    assert!((pos - cam).x >= -half.x && (pos - cam).y < half.y && (pos - cam).y > half.y - 16.0);
    assert!((angle - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
}

/// Adding the Prologue's save slot must not wipe existing progress: a save written before it
/// (4 slots, RON tuples) loads into Stages 1-4 with an empty Prologue slot.
#[test]
fn test_pre_prologue_saves_still_load() {
    use crate::state::{CampaignSaveData, STAGE_SLOTS, StageId, parse_campaign_save};

    let legacy = r#"(
    stage1_cleared: true,
    stage2_cleared: true,
    stage3_cleared: true,
    stage4_cleared: true,
    last_diamond: Core,
    stage_best_ranks: (Some("S"), Some("A"), Some("S"), Some("A")),
    found_keepsakes: ((true, true, true), (true, true, false), (true, true, true), (true, true, true)),
    total_playtime_secs: 3613.875,
)"#;
    let save = parse_campaign_save(legacy).expect("a pre-Prologue save still parses");
    assert!(save.stage4_cleared && !save.prologue_cleared);
    assert_eq!(save.stage_best_ranks[StageId::Stage1Foundry.index()].as_deref(), Some("S"));
    assert_eq!(save.stage_best_ranks[StageId::Stage4AegisPrime.index()].as_deref(), Some("A"));
    assert_eq!(save.stage_best_ranks[StageId::Prologue.index()], None);
    assert_eq!(save.found_keepsakes[StageId::Stage2Cryo.index()], [true, true, false]);
    assert_eq!(save.found_keepsakes[StageId::Prologue.index()], [false; 3]);
    assert_eq!(save.total_playtime_secs, 3613.875);

    // A current save round-trips, Prologue slot included.
    let mut current = save.clone();
    current.prologue_cleared = true;
    current.stage_best_ranks[StageId::Prologue.index()] = Some("B".into());
    current.found_keepsakes[StageId::Prologue.index()] = [true, false, false];
    let text = ron::ser::to_string_pretty(&current, ron::ser::PrettyConfig::default()).unwrap();
    let back: CampaignSaveData = parse_campaign_save(&text).expect("current saves parse");
    assert_eq!(back, current);
    assert_eq!(back.stage_best_ranks.len(), STAGE_SLOTS);

    // A save from before ranks existed at all still loads.
    let bare = "(stage1_cleared: true)";
    let save = parse_campaign_save(bare).expect("missing fields default");
    assert!(save.stage1_cleared);
    assert!(save.stage_best_ranks.iter().all(Option::is_none));
}

#[test]
fn test_story_trigger_zone_plays_its_beat_once_when_levy_enters() {
    use crate::story::{StoryBeat, StoryCommsState, StoryTriggerZone};

    let (mut app, _player) = open_stage(Vec2::new(0.0, 18.0));
    app.world_mut().resource_mut::<StoryCommsState>().reset();
    app.world_mut().spawn(StoryTriggerZone {
        min: Vec2::new(-40.0, -10.0),
        max: Vec2::new(40.0, 120.0),
        beat: StoryBeat::PrologueBroadcast,
    });
    app.world_mut().spawn(StoryTriggerZone {
        min: Vec2::new(900.0, -10.0),
        max: Vec2::new(1000.0, 120.0),
        beat: StoryBeat::PrologueMinaRoof,
    });
    step_fixed_ticks(&mut app, 2);

    let comms = app.world().resource::<StoryCommsState>();
    assert!(comms.triggered.contains(&StoryBeat::PrologueBroadcast), "Levy is inside this one");
    assert!(!comms.triggered.contains(&StoryBeat::PrologueMinaRoof), "and nowhere near this one");
    assert_eq!(comms.active_beat, Some(StoryBeat::PrologueBroadcast));
    let lines_queued = comms.queue.len();

    // Standing in it doesn't queue the beat again.
    step_fixed_ticks(&mut app, 30);
    assert!(app.world().resource::<StoryCommsState>().queue.len() <= lines_queued);
}
