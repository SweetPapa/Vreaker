//! Regression tests for the lockdown leak in the Stage 3 playtest video ("The Conduction Deck",
//! end of wave 3): an Arc Weaver was knocked through the right-hand laser gate and stranded
//! outside, and two seconds later Levy, jumping up to hit him, went out the same way.
//!
//! A lockdown arena stays sealed until it clears: no knock, jump, climb, blink or dash takes a
//! fighter that is in the arena out of it. Hard slams into a gate still KO, and ring-outs off
//! the top or down a pit still count.

use bevy::prelude::*;

use super::{physics_test_app, step_fixed_ticks};
use crate::combat::{Grabbed, Hitstun, Invulnerable};
use crate::enemies::{
    ArenaScore, EncounterPhase, EnemyArchetype, EnemyFighter, LockdownEncounter, LockdownGate,
    spawn_stage_enemy,
};
use crate::physics::{KinematicBody, MovementState, OneWayPlatform, PlayerIntent, SolidRect};
use crate::state::{AspectDiamond, CampaignState};

const MIN_X: f32 = 0.0;
const MAX_X: f32 = 640.0;
const FLOOR_Y: f32 = 0.0;
/// The gates' inner faces: the arena interior a sealed fighter must stay within.
const LEFT_INNER: f32 = MIN_X + 16.0;
const RIGHT_INNER: f32 = MAX_X - 16.0;
const SLACK: f32 = 0.5;

/// A 640 px arena on a deck that runs well past both gates (so anything that leaks out lands
/// outside, stranded), with the high ledge beside the right gate that Arc Weavers perch on.
fn sealed_arena(
    waves: Vec<Vec<(EnemyArchetype, Vec2)>>,
    right_gate: bool,
) -> (App, Entity, Entity) {
    let (mut app, player) = physics_test_app(Vec2::new(320.0, 18.0));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-300.0, -32.0),
        Vec2::new(1000.0, FLOOR_Y),
    ));
    // Ledge top at floor + 180, spanning x = 496..624 (flush with the right gate's inner face).
    app.world_mut()
        .spawn(OneWayPlatform::new(Vec2::new(560.0, 176.0), 128.0, 8.0));
    let encounter = app
        .world_mut()
        .spawn(LockdownEncounter {
            id: 7,
            title: "THE CONDUCTION DECK".to_string(),
            is_boss: false,
            trigger_x: MIN_X + 85.0,
            min_x: MIN_X,
            max_x: MAX_X,
            floor_y: FLOOR_Y,
            arena_center: Vec2::new(320.0, FLOOR_Y + 92.0),
            spawn_right_gate: right_gate,
            waves,
            current_wave: 0,
            phase: EncounterPhase::Idle,
            active_enemies: Vec::new(),
            gate_entities: Vec::new(),
        })
        .id();
    step_fixed_ticks(&mut app, 2);
    assert_eq!(
        app.world()
            .get::<LockdownEncounter>(encounter)
            .unwrap()
            .phase,
        EncounterPhase::Active,
        "Levy standing in the arena closes the lockdown"
    );
    (app, player, encounter)
}

/// A brawler parked at the far left keeps the lockdown up while a test runs.
fn keep_alive_wave(extra: &[(EnemyArchetype, Vec2)]) -> Vec<Vec<(EnemyArchetype, Vec2)>> {
    let mut wave = vec![(EnemyArchetype::HeavyBrawler, Vec2::new(60.0, 22.0))];
    wave.extend_from_slice(extra);
    vec![wave]
}

fn wave_enemy(app: &App, encounter: Entity, archetype: EnemyArchetype) -> Entity {
    let enc = app.world().get::<LockdownEncounter>(encounter).unwrap();
    enc.active_enemies
        .iter()
        .copied()
        .find(|&e| {
            app.world()
                .get::<EnemyFighter>(e)
                .is_some_and(|f| f.archetype == archetype)
        })
        .expect("the wave spawned that enemy")
}

fn body(app: &App, e: Entity) -> Option<KinematicBody> {
    app.world().get::<KinematicBody>(e).cloned()
}

/// Puts `e` in flight from `pos` at `vel`, tumbling in hitstun for `stun` seconds.
fn launch(app: &mut App, e: Entity, pos: Vec2, vel: Vec2, stun: f32) {
    {
        let mut b = app.world_mut().get_mut::<KinematicBody>(e).unwrap();
        b.position = pos;
        b.velocity = vel;
        b.ground_speed = vel.x;
        b.state = MovementState::Airborne;
        b.on_one_way = false;
    }
    app.world_mut().entity_mut(e).insert(Hitstun::new(stun));
}

/// Levy ignores hits for the rest of the test, so the brawler keeping the lockdown up can't
/// knock him around.
fn untouchable(app: &mut App, player: Entity) {
    app.world_mut()
        .entity_mut(player)
        .insert(Invulnerable::new(60.0));
}

fn place_levy(app: &mut App, player: Entity, pos: Vec2, vel: Vec2, state: MovementState) {
    let mut b = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
    b.position = pos;
    b.velocity = vel;
    b.ground_speed = vel.x;
    b.state = state;
    b.air_jumps_remaining = 1;
}

fn set_intent(app: &mut App, player: Entity, f: impl FnOnce(&mut PlayerIntent)) {
    let mut intent = app.world_mut().get_mut::<PlayerIntent>(player).unwrap();
    *intent = PlayerIntent::default();
    f(&mut intent);
}

fn assert_inside(b: &KinematicBody, right_gate: bool, what: &str) {
    assert!(
        b.position.x - b.half_extents.x >= LEFT_INNER - SLACK,
        "{what}: went out through the left gate (x = {:.1}, the gate's inner face is {LEFT_INNER})",
        b.position.x
    );
    if right_gate {
        assert!(
            b.position.x + b.half_extents.x <= RIGHT_INNER + SLACK,
            "{what}: went out through the right gate (x = {:.1}, y = {:.1}, the gate's inner face \
             is {RIGHT_INNER})",
            b.position.x,
            b.position.y
        );
    }
}

/// The playtest: wave 3's Arc Weaver on the high ledge by the right gate takes a hit toward
/// the gate, 230 px/s sideways (under the 240 px/s wall-slam KO speed) and 560 px/s up. The old
/// 280 px gate topped out 100 px above the ledge, so he sailed over it and landed outside.
#[test]
fn test_enemy_knocked_at_gate_below_slam_speed_stays_inside() {
    let (mut app, player, encounter) = sealed_arena(
        keep_alive_wave(&[(EnemyArchetype::ArcaneZoner, Vec2::new(560.0, 200.0))]),
        true,
    );
    untouchable(&mut app, player);
    let weaver = wave_enemy(&app, encounter, EnemyArchetype::ArcaneZoner);
    launch(
        &mut app,
        weaver,
        Vec2::new(554.0, FLOOR_Y + 198.0),
        Vec2::new(230.0, 560.0),
        0.9,
    );
    let ko_before = app.world().resource::<ArenaScore>().ko_count;

    for tick in 0..150 {
        step_fixed_ticks(&mut app, 1);
        let b = body(&app, weaver)
            .unwrap_or_else(|| panic!("tick {tick}: a knock under the slam speed must not KO"));
        assert_inside(&b, true, &format!("tick {tick}: the Arc Weaver"));
    }
    assert_eq!(app.world().resource::<ArenaScore>().ko_count, ko_before);

    // The same knock along the deck from right beside the gate is turned back too.
    let striker = {
        let mut cmds = app.world_mut().commands();
        let e = spawn_stage_enemy(
            &mut cmds,
            EnemyArchetype::LightStriker,
            Vec2::new(600.0, 18.0),
            false,
            Some((MIN_X + 28.0, MAX_X - 28.0)),
        );
        app.world_mut().flush();
        e
    };
    step_fixed_ticks(&mut app, 1);
    launch(
        &mut app,
        striker,
        Vec2::new(612.0, 19.0),
        Vec2::new(230.0, 60.0),
        0.5,
    );
    for tick in 0..60 {
        step_fixed_ticks(&mut app, 1);
        let b = body(&app, striker).expect("a sub-threshold knock must not KO");
        assert_inside(&b, true, &format!("tick {tick}: the striker"));
    }
}

/// Levy, 10 px from the right gate, grabs an enemy hopping in front of him. The hold point
/// (22 px ahead of him) puts the enemy 12 px into the gate, and when it breaks free it is
/// shoved toward the gate at 180 px/s, under the slam speed. The old collider let it carry on
/// through and pushed it out of the far face.
#[test]
fn test_enemy_breaking_free_of_a_grab_at_the_gate_stays_inside() {
    let (mut app, player, encounter) = sealed_arena(
        keep_alive_wave(&[(EnemyArchetype::LightStriker, Vec2::new(520.0, 22.0))]),
        true,
    );
    untouchable(&mut app, player);
    let held = wave_enemy(&app, encounter, EnemyArchetype::LightStriker);
    place_levy(
        &mut app,
        player,
        Vec2::new(604.0, 18.0),
        Vec2::ZERO,
        MovementState::Grounded,
    );
    app.world_mut()
        .get_mut::<KinematicBody>(player)
        .unwrap()
        .facing = 1.0;
    {
        // Just off the deck, so the two aren't shoved apart before the grab lands.
        let mut b = app.world_mut().get_mut::<KinematicBody>(held).unwrap();
        b.position = Vec2::new(613.0, 30.0);
        b.velocity = Vec2::ZERO;
        b.state = MovementState::Airborne;
    }
    // Wave enemies blink in briefly invulnerable, and grabs pass through invulnerability.
    app.world_mut().entity_mut(held).remove::<Invulnerable>();
    set_intent(&mut app, player, |i| {
        i.guard_held = true;
        i.melee_just_pressed = true;
    });
    step_fixed_ticks(&mut app, 1);
    set_intent(&mut app, player, |_| {});

    let mut was_grabbed = false;
    let mut broke_free_at = None;
    for tick in 0..200 {
        step_fixed_ticks(&mut app, 1);
        let grabbed = app.world().get::<Grabbed>(held).is_some();
        was_grabbed |= grabbed;
        if was_grabbed && !grabbed && broke_free_at.is_none() {
            broke_free_at = Some(tick);
        }
        let b = body(&app, held).expect("breaking free must not KO the enemy");
        if !grabbed {
            assert_inside(&b, true, &format!("tick {tick}: the enemy that broke free"));
        }
    }
    assert!(was_grabbed, "Levy grabbed the enemy");
    assert!(broke_free_at.is_some(), "the enemy broke free of the hold");
}

/// The wall-slam KO is a feature: a launched enemy that hits a gate at 240 px/s or more is
/// blasted out of the fight. That holds for an ordinary launch and for a very high % launch
/// that covers more than the old 16 px gate's width in a single tick (it used to tunnel
/// through, land outside and live).
#[test]
fn test_enemy_launched_hard_into_gate_is_still_wall_slam_kod() {
    for (label, start_x, speed) in [
        ("ordinary launch", 560.0, 420.0),
        ("high % launch", 612.0, 2400.0),
    ] {
        let (mut app, player, encounter) = sealed_arena(
            keep_alive_wave(&[(EnemyArchetype::LightStriker, Vec2::new(520.0, 22.0))]),
            true,
        );
        untouchable(&mut app, player);
        let victim = wave_enemy(&app, encounter, EnemyArchetype::LightStriker);
        launch(
            &mut app,
            victim,
            Vec2::new(start_x, 19.0),
            Vec2::new(speed, 40.0),
            0.5,
        );
        let ko_before = app.world().resource::<ArenaScore>().ko_count;

        let mut kod = false;
        for tick in 0..12 {
            step_fixed_ticks(&mut app, 1);
            match body(&app, victim) {
                Some(b) => assert_inside(&b, true, &format!("{label}, tick {tick}")),
                None => {
                    kod = true;
                    break;
                }
            }
        }
        assert!(
            kod,
            "{label}: slamming into the gate at {speed} px/s must KO the enemy"
        );
        assert_eq!(
            app.world().resource::<ArenaScore>().ko_count,
            ko_before + 1,
            "{label}: the slam counts as one KO"
        );
    }
}

/// Levy can't leave by jumping at the gate's top corner, by wall-jumping up the gate, or by
/// coming down on it from above.
#[test]
fn test_levy_cannot_jump_or_climb_over_the_gate() {
    // 1. Rising past the old gate's top corner while holding toward it.
    {
        let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), true);
        untouchable(&mut app, player);
        place_levy(
            &mut app,
            player,
            Vec2::new(610.0, FLOOR_Y + 288.0),
            Vec2::new(250.0, 300.0),
            MovementState::Airborne,
        );
        set_intent(&mut app, player, |i| i.move_axis = Vec2::X);
        for tick in 0..120 {
            step_fixed_ticks(&mut app, 1);
            let b = body(&app, player).unwrap();
            assert_inside(&b, true, &format!("corner hop, tick {tick}: Levy"));
        }
    }

    // 2. Jump off the high ledge into the gate and keep jumping: wall-jumps and the double
    //    jump climb him up the gate's face.
    {
        let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), true);
        untouchable(&mut app, player);
        place_levy(
            &mut app,
            player,
            Vec2::new(590.0, FLOOR_Y + 198.0),
            Vec2::ZERO,
            MovementState::Grounded,
        );
        for tick in 0..300 {
            set_intent(&mut app, player, |i| {
                i.move_axis = Vec2::X;
                i.jump_held = true;
                i.jump_just_pressed = tick % 10 == 0;
            });
            step_fixed_ticks(&mut app, 1);
            let b = body(&app, player).unwrap();
            assert_inside(&b, true, &format!("climb, tick {tick}: Levy"));
        }
    }

    // 3. Coming down on the gate from above (a spring, a pillar launch, a pogo off a hit).
    {
        let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), true);
        untouchable(&mut app, player);
        place_levy(
            &mut app,
            player,
            Vec2::new(600.0, FLOOR_Y + 330.0),
            Vec2::new(250.0, 0.0),
            MovementState::Airborne,
        );
        set_intent(&mut app, player, |i| i.move_axis = Vec2::X);
        for tick in 0..120 {
            step_fixed_ticks(&mut app, 1);
            let b = body(&app, player).unwrap();
            assert_inside(&b, true, &format!("drop from above, tick {tick}: Levy"));
        }
    }

    // 4. The left gate holds the same way.
    {
        let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), true);
        untouchable(&mut app, player);
        place_levy(
            &mut app,
            player,
            Vec2::new(30.0, FLOOR_Y + 288.0),
            Vec2::new(-250.0, 300.0),
            MovementState::Airborne,
        );
        set_intent(&mut app, player, |i| i.move_axis = Vec2::NEG_X);
        for tick in 0..120 {
            step_fixed_ticks(&mut app, 1);
            let b = body(&app, player).unwrap();
            assert_inside(&b, true, &format!("left corner hop, tick {tick}: Levy"));
        }
    }
}

/// Volt Blink moves Levy 92 px in one tick and the Plasma Blitz dashes at 365 px/s. Into a gate
/// on the deck, high up beside it, or from the air above its old top, both leave him inside.
#[test]
fn test_levy_blink_and_dash_into_gate_stay_inside() {
    let cases = [
        (
            "grounded Volt Blink",
            AspectDiamond::Volt,
            Vec2::new(560.0, 18.0),
            MovementState::Grounded,
        ),
        (
            "airborne Volt Blink",
            AspectDiamond::Volt,
            Vec2::new(560.0, FLOOR_Y + 300.0),
            MovementState::Airborne,
        ),
        (
            "grounded Plasma Blitz",
            AspectDiamond::Forge,
            Vec2::new(560.0, 18.0),
            MovementState::Grounded,
        ),
        (
            "airborne Plasma Blitz",
            AspectDiamond::Forge,
            Vec2::new(590.0, FLOOR_Y + 300.0),
            MovementState::Airborne,
        ),
    ];
    for (label, diamond, pos, state) in cases {
        let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), true);
        untouchable(&mut app, player);
        {
            let mut camp = app.world_mut().resource_mut::<CampaignState>();
            camp.stage3_cleared = true;
            camp.active_diamond = diamond;
        }
        place_levy(&mut app, player, pos, Vec2::ZERO, state);
        set_intent(&mut app, player, |i| {
            i.move_axis = Vec2::X;
            i.special_just_pressed = true;
            i.special_held = true;
        });
        step_fixed_ticks(&mut app, 1);
        let b = body(&app, player).unwrap();
        assert_inside(&b, true, &format!("{label}, the special's tick"));
        // The blink lands up to 92 px ahead at once; the dash sets off at 365 px/s.
        assert!(
            b.position.x > pos.x + 20.0 || b.velocity.x >= 300.0,
            "{label}: the special fired toward the gate (x {} -> {}, vx {})",
            pos.x,
            b.position.x,
            b.velocity.x
        );
        set_intent(&mut app, player, |i| i.move_axis = Vec2::X);
        for tick in 0..90 {
            step_fixed_ticks(&mut app, 1);
            let b = body(&app, player).unwrap();
            assert_inside(&b, true, &format!("{label}, tick {tick}"));
        }
    }
}

/// The seal keeps fighters in; it never drags anyone in. A stage enemy that was outside when
/// the gates closed stays outside, even one standing right against a gate.
#[test]
fn test_enemies_outside_the_arena_are_never_pulled_in() {
    let (mut app, player) = physics_test_app(Vec2::new(320.0, 18.0));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-300.0, -32.0),
        Vec2::new(1000.0, FLOOR_Y),
    ));
    let (near, far) = {
        let mut cmds = app.world_mut().commands();
        let near = spawn_stage_enemy(
            &mut cmds,
            EnemyArchetype::LightStriker,
            Vec2::new(MAX_X + 14.0, 18.0),
            false,
            Some((MAX_X + 12.0, MAX_X + 12.0)),
        );
        let far = spawn_stage_enemy(
            &mut cmds,
            EnemyArchetype::LightStriker,
            Vec2::new(MAX_X + 160.0, 18.0),
            false,
            Some((MAX_X + 150.0, MAX_X + 170.0)),
        );
        app.world_mut().flush();
        (near, far)
    };
    app.world_mut().spawn(LockdownEncounter {
        id: 9,
        title: "OUTSIDERS".to_string(),
        is_boss: false,
        trigger_x: MIN_X + 85.0,
        min_x: MIN_X,
        max_x: MAX_X,
        floor_y: FLOOR_Y,
        arena_center: Vec2::new(320.0, FLOOR_Y + 92.0),
        spawn_right_gate: true,
        waves: keep_alive_wave(&[]),
        current_wave: 0,
        phase: EncounterPhase::Idle,
        active_enemies: Vec::new(),
        gate_entities: Vec::new(),
    });
    untouchable(&mut app, player);
    for tick in 0..120 {
        step_fixed_ticks(&mut app, 1);
        for (label, e) in [("the enemy by the gate", near), ("the far enemy", far)] {
            let b = body(&app, e).unwrap();
            assert!(
                b.position.x - b.half_extents.x >= MAX_X - SLACK,
                "tick {tick}: {label} was outside when the arena closed and must stay outside \
                 (x = {:.1})",
                b.position.x
            );
        }
    }
}

/// Ring-outs still count inside a sealed arena: off the top, and down a pit in the deck.
#[test]
fn test_ring_outs_still_work_in_a_sealed_arena() {
    let (mut app, player) = physics_test_app(Vec2::new(200.0, 18.0));
    // Deck with a pit at x = 300..380.
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-300.0, -32.0),
        Vec2::new(300.0, FLOOR_Y),
    ));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(380.0, -32.0),
        Vec2::new(1000.0, FLOOR_Y),
    ));
    let encounter = app
        .world_mut()
        .spawn(LockdownEncounter {
            id: 11,
            title: "PIT DECK".to_string(),
            is_boss: false,
            trigger_x: MIN_X + 85.0,
            min_x: MIN_X,
            max_x: MAX_X,
            floor_y: FLOOR_Y,
            arena_center: Vec2::new(320.0, FLOOR_Y + 92.0),
            spawn_right_gate: true,
            waves: keep_alive_wave(&[
                (EnemyArchetype::LightStriker, Vec2::new(500.0, 22.0)),
                (EnemyArchetype::ArcaneZoner, Vec2::new(560.0, 22.0)),
            ]),
            current_wave: 0,
            phase: EncounterPhase::Idle,
            active_enemies: Vec::new(),
            gate_entities: Vec::new(),
        })
        .id();
    step_fixed_ticks(&mut app, 2);
    untouchable(&mut app, player);
    let ko_before = app.world().resource::<ArenaScore>().ko_count;

    // Off the top, drifting toward the right gate on the way up.
    let skyward = wave_enemy(&app, encounter, EnemyArchetype::LightStriker);
    launch(
        &mut app,
        skyward,
        Vec2::new(560.0, 19.0),
        Vec2::new(150.0, 1500.0),
        2.0,
    );
    // Straight down the pit.
    let pitfall = wave_enemy(&app, encounter, EnemyArchetype::ArcaneZoner);
    launch(
        &mut app,
        pitfall,
        Vec2::new(340.0, 30.0),
        Vec2::new(0.0, -200.0),
        2.0,
    );

    step_fixed_ticks(&mut app, 120);
    assert!(
        body(&app, skyward).is_none(),
        "a launch off the top is a ring-out"
    );
    assert!(
        body(&app, pitfall).is_none(),
        "falling down the pit is a ring-out"
    );
    assert_eq!(app.world().resource::<ArenaScore>().ko_count, ko_before + 2);
}

/// Once the lockdown clears the gates come down and Levy walks out; a boss chamber without a
/// right gate never held the right side.
#[test]
fn test_seal_lifts_when_the_lockdown_clears_and_only_where_gates_stand() {
    let (mut app, player, encounter) = sealed_arena(keep_alive_wave(&[]), true);
    untouchable(&mut app, player);
    let enemies = app
        .world()
        .get::<LockdownEncounter>(encounter)
        .unwrap()
        .active_enemies
        .clone();
    for e in enemies {
        app.world_mut().entity_mut(e).despawn();
    }
    step_fixed_ticks(&mut app, 2);
    assert_eq!(
        app.world()
            .get::<LockdownEncounter>(encounter)
            .unwrap()
            .phase,
        EncounterPhase::Cleared
    );
    assert_eq!(
        app.world_mut()
            .query::<&LockdownGate>()
            .iter(app.world())
            .count(),
        0
    );
    place_levy(
        &mut app,
        player,
        Vec2::new(600.0, 18.0),
        Vec2::ZERO,
        MovementState::Grounded,
    );
    set_intent(&mut app, player, |i| i.move_axis = Vec2::X);
    step_fixed_ticks(&mut app, 90);
    assert!(
        body(&app, player).unwrap().position.x > MAX_X + 40.0,
        "after the clear Levy runs straight out past where the right gate stood"
    );

    // No right gate: the right side stays open while the lockdown is up.
    let (mut app, player, _) = sealed_arena(keep_alive_wave(&[]), false);
    untouchable(&mut app, player);
    place_levy(
        &mut app,
        player,
        Vec2::new(600.0, 18.0),
        Vec2::ZERO,
        MovementState::Grounded,
    );
    set_intent(&mut app, player, |i| i.move_axis = Vec2::X);
    step_fixed_ticks(&mut app, 90);
    let b = body(&app, player).unwrap();
    assert!(
        b.position.x > MAX_X + 40.0,
        "with no right gate Levy can leave to the right (x = {:.1})",
        b.position.x
    );
    assert_inside(&b, false, "Levy with no right gate");
}
