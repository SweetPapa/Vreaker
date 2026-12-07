//! Foundry Act 2, the designed Citadel core climb (`levels/foundry_act2.toml`) that replaced the
//! recycled hand-built Citadel: its compiled data, its story beats and the Core Lift set piece,
//! whose ride is checked against the real compiled geometry.

use bevy::prelude::*;
use bevy_ecs_ldtk::EntityInstance;
use bevy_ecs_ldtk::ldtk::LdtkJson;

use super::{physics_test_app, step_fixed_ticks};
use crate::enemies::{BlastEdge, BlastZoneKoEvent, EncounterStatus, EnemyArchetype, LiftAmbusher};
use crate::level::lift_ambush_plan;
use crate::physics::{ElevatorDeckChild, ElevatorShaft, KinematicBody, MovementState, OneWayPlatform, PlayerIntent};
use crate::player::DEFAULT_PLAYER_SPAWN;
use crate::state::{CampaignState, FOUNDRY_ACTS, GameStateCommand, StageId};
use crate::story::{StoryBeat, StoryCommsState, backfill_heard_dispatches, script_for_beat};

const ACT2_BEATS: [(&str, StoryBeat); 3] = [
    ("foundry2_lift", StoryBeat::Foundry2Lift),
    ("foundry2_gallery", StoryBeat::Foundry2Gallery),
    ("foundry2_throne", StoryBeat::Foundry2Throne),
];

fn act2_instances() -> Vec<EntityInstance> {
    let path = format!("assets/{}", FOUNDRY_ACTS[1].ldtk_path);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e} (python3 tools/level_designer/vbl.py build levels/foundry_act2.toml)"));
    let project: LdtkJson = serde_json::from_str(&raw).unwrap();
    project.levels[0].layer_instances.as_ref().unwrap()[0]
        .entity_instances
        .clone()
}

fn string_of(inst: &EntityInstance, field: &str) -> String {
    inst.field_instances
        .iter()
        .find(|f| f.identifier == field)
        .and_then(|f| match &f.value {
            bevy_ecs_ldtk::ldtk::FieldValue::String(s) => s.clone(),
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn test_default_spawn_is_the_foundry_citadels() {
    assert_eq!(DEFAULT_PLAYER_SPAWN, StageId::Stage1Foundry.default_spawn());
    assert_eq!(DEFAULT_PLAYER_SPAWN, FOUNDRY_ACTS[1].spawn);
}

#[test]
fn test_act_two_spawn_matches_its_compiled_player_spawn() {
    use crate::player::PlayerSpawnPoint;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in act2_instances() {
        app.world_mut().spawn(inst);
    }
    app.update();
    let spawn = app.world().resource::<PlayerSpawnPoint>().0;
    assert!(
        spawn.distance(FOUNDRY_ACTS[1].spawn) <= 16.0,
        "FOUNDRY_ACTS[1].spawn {:?} must match the compiled PlayerSpawn {spawn:?}",
        FOUNDRY_ACTS[1].spawn
    );
}

/// The act places its three comms beats where Levy walks into them, hides three keepsakes, rides
/// one named lift and ends at Vulcanus.
#[test]
fn test_act_two_places_its_story_keepsakes_lift_and_boss() {
    let instances = act2_instances();
    let of = |id: &'static str| instances.iter().filter(move |i| i.identifier == id);

    let mut placed: Vec<String> = of("StoryTrigger").map(|i| string_of(i, "beat")).collect();
    placed.sort();
    let mut expected: Vec<String> = ACT2_BEATS.iter().map(|(id, _)| id.to_string()).collect();
    expected.sort();
    assert_eq!(placed, expected);
    for (id, beat) in ACT2_BEATS {
        assert_eq!(StoryBeat::from_trigger_id(id), Some(beat));
        assert!(beat.is_level_placed());
        assert!(FOUNDRY_ACTS[1].dispatches.contains(&beat), "{beat:?} belongs in Act 2's log");
    }

    let relics = of("Collectible").filter(|i| string_of(i, "kind") == "relic").count();
    assert_eq!(relics, 3, "three keepsakes, one per slot");

    let lifts: Vec<_> = of("ElevatorShaft").collect();
    assert_eq!(lifts.len(), 1);
    let plan = lift_ambush_plan(
        &string_of(lifts[0], "title"),
        &string_of(lifts[0], "wave1"),
        &string_of(lifts[0], "wave2"),
    )
    .expect("the Core Lift brings its own riders");
    assert_eq!(plan.title, "CORE LIFT");
    assert_eq!(plan.waves[0], vec![EnemyArchetype::LightStriker; 2]);
    assert_eq!(
        plan.waves[1],
        vec![EnemyArchetype::HeavyBrawler, EnemyArchetype::ShadowAssassin, EnemyArchetype::LightStriker]
    );

    let bosses: Vec<_> = of("EncounterZone")
        .filter(|i| string_of(i, "preset") == "vulcanus_boss")
        .collect();
    assert_eq!(bosses.len(), 1, "Vulcanus ends the act");
}

#[test]
fn test_act_two_beats_have_lines_and_leave_the_music_up() {
    for (_, beat) in ACT2_BEATS {
        let lines = script_for_beat(beat);
        assert!(lines.len() >= 2, "{beat:?} needs a real exchange");
        assert!(lines.iter().all(|l| !l.text.trim().is_empty()));
        assert!(!beat.ducks_music(), "{beat:?} plays over the music, like keepsake comms");
        assert!(!beat.is_boss_intro());
    }
}

/// A save from before the Dispatch Log cleared the old Citadel, which had none of these
/// triggers, so backfilling it must not mark them heard. Played saves log them live.
#[test]
fn test_backfill_leaves_level_placed_beats_unheard() {
    let mut campaign = CampaignState {
        stage1_cleared: true,
        ..Default::default()
    };
    backfill_heard_dispatches(&mut campaign);
    let heard = |b: StoryBeat| campaign.heard_dispatches.contains(&b.id());
    assert!(heard(StoryBeat::Stage1Intro) && heard(StoryBeat::BossVulcanusDefeated));
    for (_, beat) in ACT2_BEATS {
        assert!(!heard(beat), "{beat:?}");
    }
}

#[test]
fn test_lift_ambush_plan_reads_the_level_fields() {
    let plan = lift_ambush_plan("core lift", " light, light ", "heavy,assassin,light").unwrap();
    assert_eq!(plan.title, "CORE LIFT");
    assert_eq!(plan.waves[0], vec![EnemyArchetype::LightStriker; 2]);
    assert_eq!(plan.waves[1].len(), 3);

    let untitled = lift_ambush_plan("", "mage", "").unwrap();
    assert_eq!(untitled.title, "ASCENT");
    assert_eq!(untitled.waves, [vec![EnemyArchetype::ArcaneZoner], vec![]]);

    assert!(lift_ambush_plan("CORE LIFT", "", " ").is_none(), "no riders keeps the Spire's ambush");
}

/// The lift's shelves never overhang its deck, so a landing one tile away can't catch a rider.
#[test]
fn test_lift_shelves_stay_within_the_deck() {
    let narrow = ElevatorShaft::new(1, 0.0, 256.0, 0.0, 300.0, 20.0);
    assert!(narrow.shelf_offset() + crate::physics::LIFT_SHELF_WIDTH * 0.5 <= 128.0);
    let spire = ElevatorShaft::new(1, 0.0, 380.0, 0.0, 300.0, 20.0);
    assert_eq!(spire.shelf_offset(), 105.0, "the Spire's wide lift keeps its layout");
}

/// Headless Act 2 with the Core Lift's real compiled geometry: every solid, one-way, the lift and
/// the blast zone. Levy stands at `at`; the act's briefing has been dismissed.
fn core_lift_app(at: Vec2) -> (App, Entity, Entity) {
    let (mut app, player) = physics_test_app(at);
    app.world_mut()
        .write_message(GameStateCommand::SelectStageActAndPlay(StageId::Stage1Foundry, 1));
    app.update();
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    crate::level::add_lift_reset_for_tests(&mut app);
    for inst in act2_instances() {
        if matches!(
            inst.identifier.as_str(),
            "SolidBlock" | "OneWayPlatform" | "ElevatorShaft" | "BlastZone"
        ) {
            app.world_mut().spawn(inst);
        }
    }
    app.update();
    app.world_mut().entity_mut(player).insert(KinematicBody::at(at));
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    let world = app.world_mut();
    let shaft = world
        .query_filtered::<Entity, With<ElevatorShaft>>()
        .single(world)
        .expect("Act 2 has one lift");
    (app, player, shaft)
}

fn hold(app: &mut App, player: Entity, x: f32) {
    app.world_mut().get_mut::<PlayerIntent>(player).unwrap().move_axis = Vec2::new(x, 0.0);
}

/// Rides the lift to its stop, clearing each ambush as it lands, and returns the banners shown.
fn ride_to_the_top(app: &mut App, player: Entity, shaft: Entity) -> Vec<String> {
    let mut banners: Vec<String> = Vec::new();
    let mut riders = 0;
    for _ in 0..1500 {
        step_fixed_ticks(app, 1);
        let banner = app.world().resource::<EncounterStatus>().banner_text.clone();
        if banner.contains("CORE LIFT") && !banners.contains(&banner) {
            banners.push(banner);
        }
        let world = app.world_mut();
        let ambushers: Vec<Entity> = world
            .query_filtered::<Entity, With<LiftAmbusher>>()
            .iter(world)
            .collect();
        riders += ambushers.len();
        for e in ambushers {
            world.entity_mut(e).despawn();
        }
        let lift = *app.world().get::<ElevatorShaft>(shaft).unwrap();
        let body = app.world().get::<KinematicBody>(player).unwrap();
        assert!(
            body.feet_y() >= lift.current_y - 4.0,
            "Levy left the rising deck (feet {:.1}, deck {:.1}, x {:.1})",
            body.feet_y(),
            lift.current_y,
            body.position.x
        );
        if lift.completed {
            assert_eq!(riders, 5, "both waves of the Core Lift's own roster rode up");
            return banners;
        }
    }
    panic!("the lift never reached its stop");
}

#[test]
fn test_core_lift_carries_levy_up_to_the_cooling_gallery() {
    let (mut app, player, shaft) = core_lift_app(Vec2::new(4380.0, 115.0));
    let start = *app.world().get::<ElevatorShaft>(shaft).unwrap();

    // Walk off the dock onto the deck's middle and wait for it to move.
    hold(&mut app, player, 1.0);
    for _ in 0..120 {
        step_fixed_ticks(&mut app, 1);
        if app.world().get::<KinematicBody>(player).unwrap().position.x >= start.center_x {
            break;
        }
    }
    hold(&mut app, player, 0.0);
    step_fixed_ticks(&mut app, 30);
    assert!(app.world().get::<ElevatorShaft>(shaft).unwrap().active, "standing on the deck starts it");

    let banners = ride_to_the_top(&mut app, player, shaft);
    assert!(banners.iter().any(|b| b.contains("WAVE 1/2")), "{banners:?}");
    assert!(banners.iter().any(|b| b.contains("WAVE 2/2")), "{banners:?}");

    // The deck stops level with the landing, and walking right steps onto it.
    let top = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert_eq!(top.current_y, 448.0);
    hold(&mut app, player, 1.0);
    for _ in 0..120 {
        step_fixed_ticks(&mut app, 1);
        let body = app.world().get::<KinematicBody>(player).unwrap();
        assert!(body.feet_y() >= 440.0, "Levy dropped into the shaft at x {:.1}", body.position.x);
    }
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert_eq!(body.state, MovementState::Grounded);
    assert!(body.position.x > top.center_x + top.width * 0.5 + 40.0, "on the landing: {:?}", body.position);
    assert!((body.feet_y() - 448.0).abs() <= 2.0);
}

/// A rider on the deck's very edge, next to the landing, rides up without catching on it, and
/// even creeping off that edge at the top reaches the landing instead of the shaft.
#[test]
fn test_core_lift_edge_rider_clears_the_landing() {
    let (mut app, player, shaft) = core_lift_app(Vec2::new(4552.0, 115.0));
    let probe = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    // The outer foot sensor (7.2 px out from Levy's centre) just over the deck's edge.
    let edge_x = probe.center_x + probe.width * 0.5 + 7.0;
    step_fixed_ticks(&mut app, 30);
    assert!(app.world().get::<ElevatorShaft>(shaft).unwrap().active);
    // Shuffle out to the deck's very tip for the rest of the ride.
    app.world_mut().get_mut::<KinematicBody>(player).unwrap().position.x = edge_x;
    step_fixed_ticks(&mut app, 2);
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert_eq!(body.state, MovementState::Grounded, "standing on the deck's edge: {:?}", body.position);

    ride_to_the_top(&mut app, player, shaft);
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert_eq!(body.state, MovementState::Grounded);
    assert!((body.feet_y() - 448.0).abs() <= 2.0, "rode all the way: {:?}", body.position);

    hold(&mut app, player, 0.3);
    for _ in 0..240 {
        step_fixed_ticks(&mut app, 1);
        let body = app.world().get::<KinematicBody>(player).unwrap();
        assert!(body.feet_y() >= 440.0, "a slow step off dropped Levy at x {:.1}", body.position.x);
    }
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert_eq!(body.state, MovementState::Grounded);
    assert!(body.position.x > probe.center_x + probe.width * 0.5 + 40.0, "on the landing: {:?}", body.position);
}

/// Falling off mid-ride sends the lift back down to the dock checkpoint and clears its riders,
/// so the retry starts the set piece over instead of stranding Levy below a finished lift.
#[test]
fn test_falling_off_the_core_lift_resets_it_to_the_dock() {
    let (mut app, player, shaft) = core_lift_app(Vec2::new(4544.0, 115.0));
    for _ in 0..600 {
        step_fixed_ticks(&mut app, 1);
        if app.world().get::<ElevatorShaft>(shaft).unwrap().spawned_wave1 {
            break;
        }
    }
    step_fixed_ticks(&mut app, 2);
    let mid = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert!(mid.active && mid.spawned_wave1 && mid.current_y > mid.start_y + 20.0);
    let riders = |app: &mut App| {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<LiftAmbusher>>().iter(world).count()
    };
    assert!(riders(&mut app) > 0, "wave 1 is aboard");

    let pos = app.world().get::<KinematicBody>(player).unwrap().position;
    app.world_mut().write_message(BlastZoneKoEvent {
        is_player: true,
        archetype: None,
        ko_pos: pos,
        edge: BlastEdge::Bottom,
        final_percent: 60.0,
    });
    app.update();
    let lift = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert!(!lift.active && !lift.spawned_wave1 && !lift.completed);
    assert_eq!(lift.current_y, lift.start_y);
    assert_eq!(riders(&mut app), 0, "the ambush leaves with the reset");
    let world = app.world_mut();
    for (child, shelf) in world.query::<(&ElevatorDeckChild, &OneWayPlatform)>().iter(world) {
        if child.shaft_entity == shaft {
            assert!(
                (shelf.center.y - (lift.start_y + child.local_offset.y - 3.0)).abs() <= 1.0,
                "shelf back at the dock: {:?}",
                shelf.center
            );
        }
    }
}

/// The capture script can open an act directly, so Act 2 can be screenshotted without a run.
#[test]
fn test_capture_scripts_can_open_foundry_act_two() {
    use crate::ui::dev_capture::{CaptureStep, parse_capture_script};

    assert_eq!(parse_capture_script("act 1 1").unwrap(), vec![CaptureStep::Act(1, 1)]);
    assert!(parse_capture_script("act 1 2").is_err(), "the Foundry has two acts");
    assert!(parse_capture_script("act 2 1").is_err(), "Cryo has one");
    assert!(parse_capture_script("act 9 0").is_err());
    assert!(parse_capture_script("act 1").is_err());
}

/// Knocked off a climbing lift onto its dock (found in an Act 2 capture: a Strider's hit dropped
/// Levy back onto the dock while the lift climbed on without him). After a second's grace to
/// jump back on, the lift comes back down with its riders gone, so he can ride it again.
#[test]
fn test_lift_comes_back_for_a_rider_knocked_onto_the_dock() {
    use crate::level::LIFT_LEFT_BEHIND_SECS;

    let (mut app, player, shaft) = core_lift_app(Vec2::new(4552.0, 115.0));
    for _ in 0..600 {
        step_fixed_ticks(&mut app, 1);
        if app.world().get::<ElevatorShaft>(shaft).unwrap().spawned_wave1 {
            break;
        }
    }
    step_fixed_ticks(&mut app, 2);
    let riders = |app: &mut App| {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<LiftAmbusher>>().iter(world).count()
    };
    assert!(riders(&mut app) > 0);
    let climbed = app.world().get::<ElevatorShaft>(shaft).unwrap().current_y;
    assert!(climbed > 96.0 + 40.0, "well clear of the dock: {climbed}");

    // Knocked onto the dock.
    {
        let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
        body.position = Vec2::new(4380.0, 115.0);
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        body.state = MovementState::Airborne;
    }
    let grace_ticks = (LIFT_LEFT_BEHIND_SECS * 60.0) as usize;
    step_fixed_ticks(&mut app, grace_ticks / 2);
    assert_eq!(app.world().get::<KinematicBody>(player).unwrap().state, MovementState::Grounded);
    let lift = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert!(lift.active && lift.current_y > climbed, "still climbing during the grace");

    step_fixed_ticks(&mut app, grace_ticks);
    let lift = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert!(!lift.active && !lift.completed && !lift.spawned_wave1, "{lift:?}");
    assert_eq!(lift.current_y, lift.start_y, "back at the dock");
    assert_eq!(riders(&mut app), 0, "its riders leave with it");

    // And it takes him up again.
    hold(&mut app, player, 1.0);
    for _ in 0..90 {
        step_fixed_ticks(&mut app, 1);
        if app.world().get::<KinematicBody>(player).unwrap().position.x >= 4552.0 {
            break;
        }
    }
    hold(&mut app, player, 0.0);
    step_fixed_ticks(&mut app, 30);
    assert!(app.world().get::<ElevatorShaft>(shaft).unwrap().active);
}

/// Riding normally never counts as being left behind: the full ride above already reaches the
/// top, and a rider jumping on the deck is airborne, not stranded.
#[test]
fn test_jumping_on_the_lift_is_not_being_left_behind() {
    let (mut app, player, shaft) = core_lift_app(Vec2::new(4552.0, 115.0));
    step_fixed_ticks(&mut app, 60);
    for _ in 0..6 {
        app.world_mut().get_mut::<PlayerIntent>(player).unwrap().jump_just_pressed = true;
        step_fixed_ticks(&mut app, 1);
        app.world_mut().get_mut::<PlayerIntent>(player).unwrap().jump_just_pressed = false;
        step_fixed_ticks(&mut app, 50);
    }
    let lift = *app.world().get::<ElevatorShaft>(shaft).unwrap();
    assert!(lift.active && lift.current_y > lift.start_y + 80.0, "{lift:?}");
}
