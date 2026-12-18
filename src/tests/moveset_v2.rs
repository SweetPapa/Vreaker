//! Headless tests for moveset v2 (`docs/moveset-v2.md`): hit-confirm cancels, the Up-tilt
//! launcher, juggle aerials, stale-move decay, hitstop input buffering, grabs and throws, the
//! Breaker Gauge and BREAKER ART.

use bevy::prelude::*;

use super::{physics_test_app, spawn_test_target, step_fixed_ticks};
use crate::combat::moveset::{
    BREAKER_ART_FINAL_DAMAGE, BREAKER_ART_STRIKE_DAMAGE, BREAKER_ART_STRIKES_PER_TARGET,
    GAUGE_PER_KO, GAUGE_PER_MELEE_HIT, HIT_CONFIRM_WINDOW_SECS, JUGGLE_AIR_STALL_VY, JUGGLE_POP,
    LAUNCHER_HITSTUN_SECS, LAUNCHER_LAUNCH, PUMMEL_DAMAGE, STALE_QUEUE_LEN, grab_hold_secs,
};
use crate::combat::{
    AttackKind, AttackState, BreakerArtState, BreakerGauge, DamagePercent, GrabPhase, GrabState,
    Grabbed, Hitstop, Hitstun, Invulnerable, LastMoveCallout, StaleMoveQueue, SuperArmor,
    ThrownBody,
};
use crate::enemies::{BlastEdge, BlastZoneKoEvent};
use crate::physics::{KinematicBody, MovementState, PlayerIntent, SolidRect};

/// Grounded arena: a wide floor at `y = 0` and Levy standing still at `(0, 18)` facing right.
fn grounded_arena() -> (App, Entity) {
    let (mut app, player) = physics_test_app(Vec2::new(0.0, 18.0));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-600.0, -32.0),
        Vec2::new(900.0, 0.0),
    ));
    step_fixed_ticks(&mut app, 2);
    {
        let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
        body.state = MovementState::Grounded;
        body.facing = 1.0;
        body.ground_speed = 0.0;
        body.velocity = Vec2::ZERO;
    }
    (app, player)
}

/// Holds `set` on the intent for one tick, then releases every input.
fn press(app: &mut App, player: Entity, set: impl FnOnce(&mut PlayerIntent)) {
    set(&mut app.world_mut().get_mut::<PlayerIntent>(player).unwrap());
    step_fixed_ticks(app, 1);
    *app.world_mut().get_mut::<PlayerIntent>(player).unwrap() = PlayerIntent::default();
}

fn attack(app: &App, player: Entity) -> AttackState {
    app.world().get::<AttackState>(player).unwrap().clone()
}

fn percent(app: &App, e: Entity) -> f32 {
    app.world().get::<DamagePercent>(e).unwrap().0
}

fn velocity(app: &App, e: Entity) -> Vec2 {
    app.world().get::<KinematicBody>(e).unwrap().velocity
}

fn in_hitstop(app: &App, e: Entity) -> bool {
    app.world()
        .get::<Hitstop>(e)
        .is_some_and(Hitstop::is_active)
}

/// Steps until `e`'s % rises above `before` (at most `max_ticks`); returns whether it did.
fn step_until_hit(app: &mut App, e: Entity, before: f32, max_ticks: usize) -> bool {
    for _ in 0..max_ticks {
        step_fixed_ticks(app, 1);
        if percent(app, e) > before {
            return true;
        }
    }
    false
}

/// Lands a Down-tilt on a target in front, then waits for hitstop to end. Returns the target.
fn land_down_tilt(app: &mut App, player: Entity, with_target: bool) -> Option<Entity> {
    let target = with_target.then(|| spawn_test_target(app, Vec2::new(24.0, 18.0), 0.0));
    press(app, player, |i| {
        i.move_axis = Vec2::new(0.0, -1.0);
        i.melee_just_pressed = true;
    });
    // Hit the same frame (or the next), then wait out hitstop.
    for _ in 0..12 {
        if !in_hitstop(app, player) && target.is_none_or(|t| percent(app, t) > 0.0) {
            break;
        }
        step_fixed_ticks(app, 1);
    }
    if !with_target {
        // Match the hit case's timing: the attack starts, then a few frames pass.
        step_fixed_ticks(app, 4);
    }
    target
}

#[test]
fn test_hit_confirm_cancel_skips_cooldown_only_after_a_hit() {
    // 1. A confirmed Down-tilt hit lets Up + Melee cancel straight into the Up-tilt.
    let (mut app, player) = grounded_arena();
    let target = land_down_tilt(&mut app, player, true).unwrap();
    assert!(percent(&app, target) > 0.0, "Down-tilt must connect");
    let state = attack(&app, player);
    assert!(
        state.cooldown > 0.0,
        "Down-tilt recovery must still be running"
    );
    assert!(
        state.hit_confirm_timer > 0.0 && state.hit_confirm_timer <= HIT_CONFIRM_WINDOW_SECS,
        "a confirmed hit opens the cancel window, got {}",
        state.hit_confirm_timer
    );
    assert_eq!(state.hit_confirm_move, Some(AttackKind::DownTilt));
    assert!(
        (app.world().resource::<BreakerGauge>().value - GAUGE_PER_MELEE_HIT).abs() < 1e-4,
        "a melee hit fills the Breaker Gauge by {GAUGE_PER_MELEE_HIT}"
    );
    press(&mut app, player, |i| {
        i.move_axis = Vec2::new(0.0, 1.0);
        i.melee_just_pressed = true;
    });
    assert_eq!(
        attack(&app, player).active_move,
        Some(AttackKind::UpTilt),
        "Down-tilt hit must cancel into Up-tilt"
    );

    // 2. A whiff opens no window: the same input during recovery does nothing.
    let (mut app, player) = grounded_arena();
    land_down_tilt(&mut app, player, false);
    let state = attack(&app, player);
    assert!(state.cooldown > 0.0);
    assert_eq!(
        state.hit_confirm_timer, 0.0,
        "a whiff never opens the window"
    );
    press(&mut app, player, |i| {
        i.move_axis = Vec2::new(0.0, 1.0);
        i.melee_just_pressed = true;
    });
    assert_ne!(
        attack(&app, player).active_move,
        Some(AttackKind::UpTilt),
        "a whiffed Down-tilt must not cancel"
    );

    // 3. The window can't be spent on the move that opened it.
    let (mut app, player) = grounded_arena();
    land_down_tilt(&mut app, player, true);
    press(&mut app, player, |i| {
        i.move_axis = Vec2::new(0.0, -1.0);
        i.melee_just_pressed = true;
    });
    let state = attack(&app, player);
    assert!(
        state.cooldown > 0.0,
        "the blocked cancel restores the recovery"
    );
    assert_eq!(
        state.hit_confirm_move,
        Some(AttackKind::DownTilt),
        "the window stays open for a different move"
    );
}

#[test]
fn test_up_tilt_launcher_sets_fixed_launch_regardless_of_percent() {
    let launch_at = |initial_pct: f32, armored: bool| -> (Vec2, f32) {
        let (mut app, player) = grounded_arena();
        let target = spawn_test_target(&mut app, Vec2::new(12.0, 18.0), initial_pct);
        if armored {
            app.world_mut().entity_mut(target).insert(SuperArmor);
        }
        press(&mut app, player, |i| {
            i.move_axis = Vec2::new(0.0, 1.0);
            i.melee_just_pressed = true;
        });
        assert!(
            percent(&app, target) > initial_pct || step_until_hit(&mut app, target, initial_pct, 4),
            "Up-tilt must connect"
        );
        let hitstun = app
            .world()
            .get::<Hitstun>(target)
            .map_or(0.0, |h| h.0.duration().as_secs_f32());
        (velocity(&app, target), hitstun)
    };

    let (low, low_stun) = launch_at(0.0, false);
    let (high, high_stun) = launch_at(120.0, false);
    assert!(
        (low.y - LAUNCHER_LAUNCH.y).abs() < 1.0 && (high.y - LAUNCHER_LAUNCH.y).abs() < 1.0,
        "the launcher's vertical launch is set, not %-scaled: {low:?} vs {high:?}"
    );
    assert!(
        (low.x - LAUNCHER_LAUNCH.x).abs() < 1.0,
        "launch follows Levy's facing: {low:?}"
    );
    assert!(
        (low_stun - LAUNCHER_HITSTUN_SECS).abs() < 0.02 && (high_stun - low_stun).abs() < 1e-4,
        "launcher hitstun is fixed at {LAUNCHER_HITSTUN_SECS}s, got {low_stun} / {high_stun}"
    );

    let (armored, _) = launch_at(0.0, true);
    assert!(
        (armored.y - LAUNCHER_LAUNCH.y).abs() > 50.0,
        "super-armored targets take normal knockback, not the launcher: {armored:?}"
    );
}

#[test]
fn test_juggle_aerial_pops_tumbling_target_and_stalls_levy() {
    let n_air_on = |juggled: bool| -> (Vec2, Vec2) {
        let (mut app, player) = physics_test_app(Vec2::new(0.0, 120.0));
        {
            let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
            body.state = MovementState::Airborne;
            body.facing = 1.0;
            body.velocity = Vec2::new(0.0, -60.0);
        }
        let target = spawn_test_target(&mut app, Vec2::new(8.0, 122.0), 50.0);
        if juggled {
            app.world_mut().entity_mut(target).insert(Hitstun::new(0.5));
            app.world_mut()
                .get_mut::<KinematicBody>(target)
                .unwrap()
                .state = MovementState::Airborne;
        }
        press(&mut app, player, |i| i.melee_just_pressed = true);
        assert_eq!(
            attack(&app, player).active_move,
            Some(AttackKind::NeutralAir)
        );
        assert!(
            percent(&app, target) > 50.0 || step_until_hit(&mut app, target, 50.0, 4),
            "N-air must connect"
        );
        (velocity(&app, target), velocity(&app, player))
    };

    let (pop, levy) = n_air_on(true);
    assert!(
        (pop - JUGGLE_POP).length() < 1.0,
        "N-air on a tumbling target applies the set juggle pop, got {pop:?}"
    );
    assert!(
        levy.y >= JUGGLE_AIR_STALL_VY - 0.5,
        "landing a juggle aerial stalls Levy in the air, got vy={}",
        levy.y
    );

    let (normal, _) = n_air_on(false);
    assert!(
        (normal - JUGGLE_POP).length() > 20.0,
        "N-air on a target that isn't tumbling uses normal knockback, got {normal:?}"
    );
}

#[test]
fn test_stale_move_queue_weakens_repeats() {
    let mut q = StaleMoveQueue::default();
    for _ in 0..3 {
        q.push(AttackKind::DownTilt);
    }
    assert_eq!(q.staleness(AttackKind::DownTilt), 3);
    assert_eq!(q.staleness(AttackKind::UpTilt), 0);
    for _ in 0..STALE_QUEUE_LEN {
        q.push(AttackKind::Jab1);
    }
    assert_eq!(
        q.staleness(AttackKind::DownTilt),
        0,
        "only the last {STALE_QUEUE_LEN} hits count"
    );
    assert_eq!(StaleMoveQueue::hitstun_mult(0), 1.0);
    assert!((StaleMoveQueue::hitstun_mult(1) - 0.88).abs() < 1e-5);
    assert!((StaleMoveQueue::knockback_mult(2) - 0.88).abs() < 1e-5);
    assert!(StaleMoveQueue::hitstun_mult(20) >= 0.4 && StaleMoveQueue::knockback_mult(20) >= 0.6);

    // In game: a second Up-tilt in the same combo launches 6% less.
    let (mut app, player) = grounded_arena();
    let first = spawn_test_target(&mut app, Vec2::new(12.0, 18.0), 0.0);
    press(&mut app, player, |i| {
        i.move_axis = Vec2::new(0.0, 1.0);
        i.melee_just_pressed = true;
    });
    assert!(percent(&app, first) > 0.0 || step_until_hit(&mut app, first, 0.0, 4));
    let fresh = velocity(&app, first).y;
    app.world_mut().despawn(first);
    step_fixed_ticks(&mut app, 30);
    {
        let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
        body.position = Vec2::new(0.0, 18.0);
        body.facing = 1.0;
    }
    let second = spawn_test_target(&mut app, Vec2::new(12.0, 18.0), 0.0);
    press(&mut app, player, |i| {
        i.move_axis = Vec2::new(0.0, 1.0);
        i.melee_just_pressed = true;
    });
    assert!(percent(&app, second) > 0.0 || step_until_hit(&mut app, second, 0.0, 4));
    let stale = velocity(&app, second).y;
    assert!(
        (stale - fresh * StaleMoveQueue::knockback_mult(1)).abs() < 1.0,
        "repeat Up-tilt launch should be 6% weaker: fresh {fresh}, repeat {stale}"
    );
}

#[test]
fn test_attack_press_during_hitstop_is_buffered() {
    let (mut app, player) = grounded_arena();
    let target = spawn_test_target(&mut app, Vec2::new(24.0, 18.0), 0.0);
    press(&mut app, player, |i| i.melee_just_pressed = true);
    assert_eq!(attack(&app, player).active_move, Some(AttackKind::Jab1));
    for _ in 0..4 {
        if in_hitstop(&app, player) {
            break;
        }
        step_fixed_ticks(&mut app, 1);
    }
    assert!(percent(&app, target) > 0.0, "Jab1 must connect");
    assert!(
        in_hitstop(&app, player),
        "Levy must be in hitstop after the hit"
    );

    // One single-frame press while frozen in hitstop...
    press(&mut app, player, |i| i.melee_just_pressed = true);
    // ...still comes out as the next jab once hitstop ends.
    let mut saw_jab2 = false;
    for _ in 0..20 {
        step_fixed_ticks(&mut app, 1);
        if attack(&app, player).active_move == Some(AttackKind::Jab2) {
            saw_jab2 = true;
            break;
        }
    }
    assert!(saw_jab2, "a press during hitstop must not be dropped");
}

/// Grabs the target in front and returns once Levy is holding it.
fn grab(app: &mut App, player: Entity, target: Entity) {
    press(app, player, |i| {
        i.guard_held = true;
        i.melee_just_pressed = true;
    });
    for _ in 0..8 {
        if app.world().get::<GrabState>(player).unwrap().held_target() == Some(target) {
            break;
        }
        step_fixed_ticks(app, 1);
    }
    assert_eq!(
        app.world().get::<GrabState>(player).unwrap().held_target(),
        Some(target),
        "Guard + Melee must grab the enemy in front"
    );
    assert!(app.world().get::<Grabbed>(target).is_some());
}

/// Holds a direction until the throw comes out.
fn throw(app: &mut App, player: Entity, axis: Vec2) {
    for _ in 0..12 {
        app.world_mut()
            .get_mut::<PlayerIntent>(player)
            .unwrap()
            .move_axis = axis;
        step_fixed_ticks(app, 1);
        if matches!(
            app.world().get::<GrabState>(player).unwrap().phase,
            GrabPhase::Throwing { .. }
        ) {
            break;
        }
    }
    *app.world_mut().get_mut::<PlayerIntent>(player).unwrap() = PlayerIntent::default();
    assert!(
        matches!(
            app.world().get::<GrabState>(player).unwrap().phase,
            GrabPhase::Throwing { .. }
        ),
        "holding a direction must throw"
    );
}

#[test]
fn test_grab_pummel_and_four_throws() {
    // Pummel, then Frontier Hurl (forward throw).
    let (mut app, player) = grounded_arena();
    let target = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 30.0);
    grab(&mut app, player, target);
    press(&mut app, player, |i| i.melee_just_pressed = true);
    assert!(
        (percent(&app, target) - (30.0 + PUMMEL_DAMAGE)).abs() < 1e-3,
        "pummel deals {PUMMEL_DAMAGE}%"
    );
    step_fixed_ticks(&mut app, 4);
    throw(&mut app, player, Vec2::new(1.0, 0.0));
    let v = velocity(&app, target);
    assert!(
        v.x > 200.0 && v.y > 0.0,
        "Frontier Hurl launches forward, got {v:?}"
    );
    assert!(app.world().get::<ThrownBody>(target).is_some());
    assert!(app.world().get::<Grabbed>(target).is_none());
    assert_eq!(
        attack(&app, player).active_move,
        Some(AttackKind::ForwardThrow)
    );

    // Cavalry Suplex: Levy turns around and throws the enemy behind him.
    let (mut app, player) = grounded_arena();
    let target = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 30.0);
    grab(&mut app, player, target);
    throw(&mut app, player, Vec2::new(-1.0, 0.0));
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert_eq!(body.facing, -1.0, "the back throw turns Levy around");
    let t_body = app.world().get::<KinematicBody>(target).unwrap();
    assert!(
        t_body.position.x < body.position.x,
        "the enemy ends up behind Levy"
    );
    assert!(
        t_body.velocity.x < -200.0,
        "and flies backward: {:?}",
        t_body.velocity
    );

    // Skyward Heave and Anvil Slam are set launches.
    for (axis, expect) in [
        (Vec2::new(0.0, 1.0), Vec2::new(0.0, 560.0)),
        (Vec2::new(0.0, -1.0), Vec2::new(30.0, 380.0)),
    ] {
        let (mut app, player) = grounded_arena();
        let target = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 80.0);
        grab(&mut app, player, target);
        throw(&mut app, player, axis);
        let v = velocity(&app, target);
        assert!(
            (v - expect).length() < 1.0,
            "throw {axis:?} launches {expect:?}, got {v:?}"
        );
    }
}

#[test]
fn test_grab_rejects_armored_bosses_and_enemies_break_free() {
    // Bosses are too heavy to grab.
    let (mut app, player) = grounded_arena();
    let boss = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 0.0);
    app.world_mut().entity_mut(boss).insert(SuperArmor);
    press(&mut app, player, |i| {
        i.guard_held = true;
        i.melee_just_pressed = true;
    });
    step_fixed_ticks(&mut app, 4);
    assert!(app.world().get::<Grabbed>(boss).is_none());
    assert!(matches!(
        app.world().get::<GrabState>(player).unwrap().phase,
        GrabPhase::Recovering { .. }
    ));
    assert_eq!(
        app.world().resource::<LastMoveCallout>().label,
        "TOO HEAVY!"
    );

    // An enemy held without a throw breaks free once the hold time runs out.
    let (mut app, player) = grounded_arena();
    let target = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 0.0);
    grab(&mut app, player, target);
    let hold_ticks = (grab_hold_secs(0.0) * 60.0).ceil() as usize;
    step_fixed_ticks(&mut app, hold_ticks - 10);
    assert_eq!(
        app.world().get::<GrabState>(player).unwrap().held_target(),
        Some(target),
        "still held before the hold time runs out"
    );
    step_fixed_ticks(&mut app, 14);
    assert!(
        app.world().get::<Grabbed>(target).is_none(),
        "the enemy broke free"
    );
    assert!(
        app.world()
            .get::<GrabState>(player)
            .unwrap()
            .held_target()
            .is_none()
    );
}

#[test]
fn test_frontier_hurl_chain_reaction_hits_another_enemy() {
    let (mut app, player) = grounded_arena();
    let thrown = spawn_test_target(&mut app, Vec2::new(26.0, 18.0), 40.0);
    let bystander = spawn_test_target(&mut app, Vec2::new(80.0, 18.0), 0.0);
    grab(&mut app, player, thrown);
    throw(&mut app, player, Vec2::new(1.0, 0.0));
    assert_eq!(percent(&app, bystander), 0.0);
    let hit = step_until_hit(&mut app, bystander, 0.0, 40);
    assert!(hit, "the thrown enemy must hit the one behind it");
    assert!(
        velocity(&app, bystander).x > 0.0,
        "the chain reaction knocks the bystander along the throw"
    );
    assert_eq!(
        app.world().resource::<LastMoveCallout>().label,
        "CHAIN REACTION!"
    );
}

#[test]
fn test_breaker_gauge_fills_from_kos_and_clamps() {
    let mut gauge = BreakerGauge::default();
    gauge.add(250.0);
    assert_eq!(gauge.value, BreakerGauge::MAX);
    assert!(gauge.is_full());
    assert_eq!(gauge.ratio(), 1.0);

    let (mut app, _player) = grounded_arena();
    let ko = |is_player: bool| BlastZoneKoEvent {
        is_player,
        archetype: None,
        ko_pos: Vec2::ZERO,
        edge: BlastEdge::Left,
        final_percent: 120.0,
    };
    app.world_mut().write_message(ko(false));
    step_fixed_ticks(&mut app, 1);
    assert!(
        (app.world().resource::<BreakerGauge>().value - GAUGE_PER_KO).abs() < 1e-4,
        "an enemy KO adds {GAUGE_PER_KO}"
    );
    app.world_mut().write_message(ko(true));
    step_fixed_ticks(&mut app, 1);
    assert!(
        (app.world().resource::<BreakerGauge>().value - GAUGE_PER_KO).abs() < 1e-4,
        "Levy's own KO adds nothing"
    );
}

#[test]
fn test_breaker_art_needs_full_gauge_and_strikes_every_target_in_range() {
    let start_art = |app: &mut App, player: Entity| {
        press(app, player, |i| {
            i.guard_held = true;
            i.special_just_pressed = true;
        });
    };

    // Without a full gauge nothing happens.
    let (mut app, player) = grounded_arena();
    spawn_test_target(&mut app, Vec2::new(60.0, 18.0), 0.0);
    app.world_mut().resource_mut::<BreakerGauge>().value = 60.0;
    start_art(&mut app, player);
    assert!(!app.world().get::<BreakerArtState>(player).unwrap().active);
    assert_eq!(app.world().resource::<BreakerGauge>().value, 60.0);

    // With a full gauge: every enemy in range takes 3 strikes and the final launch.
    let (mut app, player) = grounded_arena();
    let near = spawn_test_target(&mut app, Vec2::new(60.0, 18.0), 0.0);
    let behind = spawn_test_target(&mut app, Vec2::new(-120.0, 18.0), 0.0);
    let far_in_range = spawn_test_target(&mut app, Vec2::new(200.0, 18.0), 0.0);
    let out_of_range = spawn_test_target(&mut app, Vec2::new(500.0, 18.0), 0.0);
    let boss = spawn_test_target(&mut app, Vec2::new(100.0, 18.0), 0.0);
    app.world_mut().entity_mut(boss).insert(SuperArmor);
    app.world_mut().resource_mut::<BreakerGauge>().value = BreakerGauge::MAX;
    let origin = app.world().get::<KinematicBody>(player).unwrap().position;

    start_art(&mut app, player);
    let art = app.world().get::<BreakerArtState>(player).unwrap().clone();
    assert!(
        art.active,
        "Guard + Special with a full gauge starts BREAKER ART"
    );
    assert_eq!(art.targets.len(), 4, "four enemies are in range");
    assert_eq!(
        app.world().resource::<BreakerGauge>().value,
        0.0,
        "the gauge is spent"
    );
    assert!(
        app.world()
            .get::<Invulnerable>(player)
            .is_some_and(Invulnerable::is_active),
        "Levy is invulnerable during the super"
    );
    assert_eq!(
        attack(&app, player).active_move,
        Some(AttackKind::BreakerArt)
    );

    let mut finished_strikes = false;
    for _ in 0..80 {
        step_fixed_ticks(&mut app, 1);
        let pos = app.world().get::<KinematicBody>(player).unwrap().position;
        assert!(
            pos.distance(origin) < 0.5,
            "Levy's body stays put during the super"
        );
        if app
            .world()
            .get::<BreakerArtState>(player)
            .unwrap()
            .final_done
        {
            finished_strikes = true;
            break;
        }
    }
    assert!(finished_strikes, "the final launch must happen");

    let expected = BREAKER_ART_STRIKES_PER_TARGET as f32 * BREAKER_ART_STRIKE_DAMAGE
        + BREAKER_ART_FINAL_DAMAGE;
    for (target, label) in [(near, "near"), (behind, "behind"), (far_in_range, "far")] {
        assert!(
            (percent(&app, target) - expected).abs() < 1e-3,
            "{label} target takes {expected}%, got {}",
            percent(&app, target)
        );
        assert!(
            velocity(&app, target).length() > 400.0,
            "{label} target is launched hard, got {:?}",
            velocity(&app, target)
        );
    }
    assert!(
        velocity(&app, behind).x < 0.0 && velocity(&app, near).x > 0.0,
        "targets fly away from Levy"
    );
    assert!(
        (percent(&app, boss) - expected).abs() < 1e-3,
        "the boss takes the damage"
    );
    assert!(
        velocity(&app, boss).length() < 1.0,
        "but not the launch: {:?}",
        velocity(&app, boss)
    );
    assert_eq!(
        percent(&app, out_of_range),
        0.0,
        "out-of-range enemies are untouched"
    );

    step_fixed_ticks(&mut app, 30);
    let art = app.world().get::<BreakerArtState>(player).unwrap();
    assert!(!art.active, "the super ends");
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert!(!body.levitating, "gravity comes back after the super");
    assert_eq!(attack(&app, player).active_move, None);
}

#[test]
fn test_lethal_launch_prediction_matches_blast_zone_geometry() {
    use crate::combat::moveset::launch_exits_blast_zone;
    use crate::physics::PhysicsConfig;

    let cfg = PhysicsConfig::default();
    let zone_min = Vec2::new(-400.0, -300.0);
    let zone_max = Vec2::new(400.0, 500.0);
    let lethal = |pos: Vec2, vel: Vec2| {
        launch_exits_blast_zone(pos, vel, cfg.gravity, cfg.air_drag, zone_min, zone_max)
    };

    assert!(
        lethal(Vec2::new(250.0, 0.0), Vec2::new(900.0, 400.0)),
        "a strong launch near the edge carries past the side"
    );
    assert!(
        lethal(Vec2::new(0.0, 100.0), Vec2::new(0.0, 1400.0)),
        "a huge vertical launch clears the top"
    );
    assert!(
        !lethal(Vec2::ZERO, Vec2::new(150.0, 200.0)),
        "a light pop at center stage isn't lethal"
    );
    assert!(
        !lethal(Vec2::new(0.0, 100.0), Vec2::new(0.0, -900.0)),
        "downward launches are never called lethal (floors stop them)"
    );
}
