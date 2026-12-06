//! Enemy pursuit AI from the second playtest: "need enemies to come at you more. This guy is
//! just standing there". Stage enemies now hunt Levy across a screen, jump lips and small
//! gaps, step down ledges towards him, never leap into pits, take turns attacking (at most two
//! at once), and walk home when he leaves.

use bevy::prelude::*;

use super::{physics_test_app, step_fixed_ticks};
use crate::combat::Invulnerable;
use crate::enemies::{
    ENEMY_GAP_JUMP_MAX, ENEMY_STEP_UP_MAX, EnemyAiState, EnemyArchetype, EnemyFighter,
    MAX_ACTIVE_ATTACKERS, PursuitStep, plan_pursuit_step, spawn_stage_enemy,
};
use crate::physics::{KinematicBody, MovementState, OneWayPlatform, SolidRect};

fn solid(app: &mut App, min: Vec2, max: Vec2) {
    app.world_mut().spawn(SolidRect::from_min_max(min, max));
}

fn spawn(app: &mut App, archetype: EnemyArchetype, at: Vec2) -> Entity {
    let mut cmds = app.world_mut().commands();
    let id = spawn_stage_enemy(&mut cmds, archetype, at, false, None);
    app.world_mut().flush();
    id
}

fn levy_app(at: Vec2) -> (App, Entity) {
    let (mut app, player) = physics_test_app(at);
    // Levy just stands there: the tests watch the enemies, not the fight.
    app.world_mut()
        .entity_mut(player)
        .insert(Invulnerable::new(9999.0));
    (app, player)
}

fn body(app: &App, e: Entity) -> KinematicBody {
    app.world().get::<KinematicBody>(e).unwrap().clone()
}

#[test]
fn test_stage_enemy_pursues_well_past_its_old_post_leash() {
    let (mut app, _levy) = levy_app(Vec2::new(700.0, 18.0));
    solid(&mut app, Vec2::new(-400.0, -32.0), Vec2::new(2000.0, 0.0));
    // Home at x = 300: the old free-roam leash stopped it at 372, 330 px short of Levy.
    let drone = spawn(&mut app, EnemyArchetype::LightStriker, Vec2::new(300.0, 22.0));
    step_fixed_ticks(&mut app, 180);
    let b = body(&app, drone);
    assert!(
        b.position.x > 600.0,
        "the drone must run Levy down instead of waiting at its post, got x={:.0}",
        b.position.x
    );
}

#[test]
fn test_pursuer_jumps_a_small_gap_and_a_low_wall_to_reach_levy() {
    let (mut app, _levy) = levy_app(Vec2::new(520.0, 18.0));
    solid(&mut app, Vec2::new(-300.0, -32.0), Vec2::new(160.0, 0.0));
    // A 64 px gap (a pit below), then floor with a 40 px lip on it.
    solid(&mut app, Vec2::new(224.0, -32.0), Vec2::new(1000.0, 0.0));
    solid(&mut app, Vec2::new(330.0, 0.0), Vec2::new(370.0, 40.0));
    let drone = spawn(&mut app, EnemyArchetype::LightStriker, Vec2::new(60.0, 22.0));

    let mut lowest = f32::MAX;
    for _ in 0..300 {
        step_fixed_ticks(&mut app, 1);
        lowest = lowest.min(body(&app, drone).position.y);
    }
    let b = body(&app, drone);
    assert!(lowest > 0.0, "the drone never dropped into the gap (lowest y={lowest:.1})");
    assert!(
        b.position.x > 380.0,
        "the drone must clear the gap and the lip to reach Levy, got x={:.0}",
        b.position.x
    );
}

#[test]
fn test_pursuer_never_jumps_into_a_wide_pit() {
    let (mut app, _levy) = levy_app(Vec2::new(480.0, 18.0));
    solid(&mut app, Vec2::new(-300.0, -32.0), Vec2::new(200.0, 0.0));
    solid(&mut app, Vec2::new(400.0, -32.0), Vec2::new(1000.0, 0.0));
    let striker = spawn(&mut app, EnemyArchetype::ShadowAssassin, Vec2::new(100.0, 22.0));
    for _ in 0..240 {
        step_fixed_ticks(&mut app, 1);
        let b = body(&app, striker);
        assert!(b.position.y > -4.0, "fell into the pit at {:?}", b.position);
    }
    let b = body(&app, striker);
    assert!(b.position.x < 200.0, "stops at the 200 px pit edge, got x={:.0}", b.position.x);
    assert_eq!(b.state, MovementState::Grounded);
}

#[test]
fn test_pursuer_steps_down_a_ledge_to_reach_levy_below() {
    let (mut app, _levy) = levy_app(Vec2::new(380.0, 18.0));
    solid(&mut app, Vec2::new(-300.0, -32.0), Vec2::new(800.0, 0.0));
    // A 120 px high block the enemy starts on.
    solid(&mut app, Vec2::new(-300.0, 0.0), Vec2::new(150.0, 120.0));
    let brute = spawn(&mut app, EnemyArchetype::HeavyBrawler, Vec2::new(40.0, 142.0));
    step_fixed_ticks(&mut app, 300);
    let b = body(&app, brute);
    assert!(
        b.position.y < 60.0 && b.position.x > 180.0,
        "the brawler must step off the block and close in on Levy, got {:?}",
        b.position
    );
}

#[test]
fn test_at_most_two_enemies_attack_levy_at_once() {
    let (mut app, _levy) = levy_app(Vec2::new(0.0, 18.0));
    solid(&mut app, Vec2::new(-600.0, -32.0), Vec2::new(600.0, 0.0));
    let crowd: Vec<Entity> = [-90.0, -50.0, 50.0, 90.0]
        .into_iter()
        .map(|x| spawn(&mut app, EnemyArchetype::LightStriker, Vec2::new(x, 22.0)))
        .collect();

    let mut swings_started = 0;
    let mut was_attacking = vec![false; crowd.len()];
    for _ in 0..600 {
        step_fixed_ticks(&mut app, 1);
        let attacking: Vec<bool> = crowd
            .iter()
            .map(|&e| app.world().get::<EnemyFighter>(e).unwrap().is_attacking())
            .collect();
        let now = attacking.iter().filter(|&&a| a).count();
        assert!(
            now <= MAX_ACTIVE_ATTACKERS,
            "{now} enemies winding up or swinging at once"
        );
        swings_started += attacking
            .iter()
            .zip(&was_attacking)
            .filter(|(now, before)| **now && !**before)
            .count();
        was_attacking = attacking;
    }
    assert!(
        swings_started >= 6,
        "the crowd must keep pressing Levy in turns, only {swings_started} attacks in 10 s"
    );
}

#[test]
fn test_pursuer_gives_up_and_walks_home_when_levy_leaves() {
    let (mut app, levy) = levy_app(Vec2::new(620.0, 18.0));
    solid(&mut app, Vec2::new(-500.0, -32.0), Vec2::new(3200.0, 0.0));
    let drone = spawn(&mut app, EnemyArchetype::LightStriker, Vec2::new(300.0, 22.0));
    step_fixed_ticks(&mut app, 120);
    assert!(body(&app, drone).position.x > 450.0, "it went after Levy first");

    app.world_mut().get_mut::<KinematicBody>(levy).unwrap().position = Vec2::new(2900.0, 18.0);
    step_fixed_ticks(&mut app, 420);
    let fighter = app.world().get::<EnemyFighter>(drone).unwrap();
    assert_eq!(fighter.state, EnemyAiState::Patrol);
    let x = body(&app, drone).position.x;
    assert!((x - 300.0).abs() < 90.0, "it walked back to its post, got x={x:.0}");
}

#[test]
fn test_pursuit_terrain_planner() {
    let half = Vec2::new(10.0, 18.0);
    let at = Vec2::new(0.0, 18.0); // feet on y = 0
    let floor = SolidRect::from_min_max(Vec2::new(-400.0, -32.0), Vec2::new(400.0, 0.0));
    let plan = |solids: &[SolidRect], plats: &[OneWayPlatform], below: bool| {
        plan_pursuit_step(at, half, 1.0, below, solids, plats, &[])
    };

    assert_eq!(plan(&[floor], &[], false), PursuitStep::Run);

    let lip = SolidRect::from_min_max(Vec2::new(20.0, 0.0), Vec2::new(60.0, ENEMY_STEP_UP_MAX - 6.0));
    assert_eq!(plan(&[floor, lip], &[], false), PursuitStep::Jump, "a low lip is jumped");

    let wall = SolidRect::from_min_max(Vec2::new(20.0, 0.0), Vec2::new(60.0, 160.0));
    assert_eq!(plan(&[floor, wall], &[], false), PursuitStep::Stop, "a tall wall stops it");

    let left = SolidRect::from_min_max(Vec2::new(-400.0, -32.0), Vec2::new(20.0, 0.0));
    let near = SolidRect::from_min_max(
        Vec2::new(20.0 + ENEMY_GAP_JUMP_MAX - 10.0, -32.0),
        Vec2::new(400.0, 0.0),
    );
    assert_eq!(plan(&[left, near], &[], false), PursuitStep::Jump, "a small gap is jumped");

    let far = SolidRect::from_min_max(Vec2::new(220.0, -32.0), Vec2::new(400.0, 0.0));
    assert_eq!(plan(&[left, far], &[], false), PursuitStep::Stop, "a wide pit stops it");

    // A ledge over a lower floor: step down only when Levy is down there.
    let lower = SolidRect::from_min_max(Vec2::new(-400.0, -200.0), Vec2::new(400.0, -120.0));
    assert_eq!(plan(&[left, lower], &[], true), PursuitStep::DropDown);
    assert_eq!(plan(&[left, lower], &[], false), PursuitStep::Stop);

    // A one-way catwalk across the gap counts as ground to land on.
    let catwalk = OneWayPlatform::new(Vec2::new(120.0, -4.0), 120.0, 8.0);
    assert_eq!(plan(&[left], &[catwalk], false), PursuitStep::Jump);
}
