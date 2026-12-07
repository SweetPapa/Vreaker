//! The Cryo Conduit's second keepsake sits on a high ridge past the snowmobile kicker ramp: a
//! rider who doesn't jump at the lip sails onto the lower expressway without ever seeing it
//! (a playtest "Think I missed a locket..."). Breadcrumb cores trace the jump arc that reaches
//! it; these tests ride the real compiled geometry to prove the trail and the arc agree.

use bevy::prelude::*;
use bevy_ecs_ldtk::EntityInstance;
use bevy_ecs_ldtk::ldtk::LdtkJson;

use super::{physics_test_app, step_fixed_ticks};
use crate::enemies::ArenaScore;
use crate::physics::{KinematicBody, MovementState, PlayerIntent, SnowmobileRider};
use crate::state::{GameStateCommand, StageId};
use crate::story::StoryCommsState;

fn cryo_instances(x0: f32, x1: f32) -> Vec<EntityInstance> {
    let raw = std::fs::read_to_string(format!("assets/{}", StageId::Stage2Cryo.ldtk_asset_path()))
        .unwrap();
    let project: LdtkJson = serde_json::from_str(&raw).unwrap();
    let mut out = Vec::new();
    for level in &project.levels {
        for layer in level.layer_instances.iter().flatten() {
            for inst in &layer.entity_instances {
                let (min, max) = crate::level::ldtk_rect_to_bevy_min_max(inst);
                if max.x >= x0 && min.x <= x1 {
                    out.push(inst.clone());
                }
            }
        }
    }
    out
}

/// One snowmobile run over the kicker: Levy rides in from the slalom deck at cruising speed,
/// fires Turbo on the boost pad if `turbo`, and taps jump once he passes `jump_at`. Returns his
/// path and how many relics and cores he picked up.
fn ride_the_kicker(jump_at: Option<f32>, turbo: bool) -> (Vec<Vec2>, u32, u32) {
    let start = Vec2::new(6975.0, 50.0 + 18.0);
    let (mut app, player) = physics_test_app(start);
    app.world_mut()
        .write_message(GameStateCommand::SelectStageActAndPlay(StageId::Stage2Cryo, 0));
    app.update();
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in cryo_instances(6900.0, 7800.0) {
        if matches!(
            inst.identifier.as_str(),
            "SolidBlock" | "Slope" | "BoostPad" | "Collectible" | "OneWayPlatform"
        ) {
            app.world_mut().spawn(inst);
        }
    }
    app.update();
    app.world_mut().resource_mut::<StoryCommsState>().skip_all();
    {
        let world = app.world_mut();
        let mut body = KinematicBody::at(start);
        body.state = MovementState::Grounded;
        let mut rider = world.get::<SnowmobileRider>(player).copied().unwrap_or_default();
        rider.mount(&mut body);
        body.ground_speed = 420.0;
        body.velocity = Vec2::new(420.0, 0.0);
        world.entity_mut(player).insert((body, rider));
    }
    let before = *app.world().resource::<ArenaScore>();
    let mut path = Vec::new();
    let mut jumped = false;
    let mut boosted = false;
    for tick in 0..150 {
        let x = app.world().get::<KinematicBody>(player).unwrap().position.x;
        {
            let mut intent = app.world_mut().get_mut::<PlayerIntent>(player).unwrap();
            intent.move_axis = Vec2::new(1.0, 0.0);
            intent.boost_just_pressed = turbo && !boosted && x >= 7085.0;
            intent.boost_held = turbo && boosted;
            intent.jump_just_pressed = jump_at.is_some_and(|j| !jumped && x >= j);
            intent.jump_held = jumped && tick % 200 < 30;
        }
        if turbo && x >= 7085.0 {
            boosted = true;
        }
        if jump_at.is_some_and(|j| x >= j) {
            jumped = true;
        }
        step_fixed_ticks(&mut app, 1);
        path.push(app.world().get::<KinematicBody>(player).unwrap().position);
    }
    let after = *app.world().resource::<ArenaScore>();
    (
        path,
        after.relics_collected - before.relics_collected,
        after.cores_collected - before.cores_collected,
    )
}

/// The breadcrumb trail, in order, then the keepsake it leads to.
const TRAIL: [Vec2; 5] = [
    Vec2::new(7210.0, 186.0),
    Vec2::new(7260.0, 214.0),
    Vec2::new(7312.0, 232.0),
    Vec2::new(7370.0, 250.0),
    Vec2::new(7430.0, 248.0),
];
const KEEPSAKE: Vec2 = Vec2::new(7505.0, 250.0);

/// Which trail cores a path passes close enough to collect (the pickup reach of a core).
fn trail_hits(path: &[Vec2]) -> Vec<bool> {
    let reach = 16.0 + 14.0;
    TRAIL
        .iter()
        .map(|&c| path.iter().any(|p| p.distance(c) <= reach))
        .collect()
}

#[test]
fn test_the_kicker_trail_is_in_the_compiled_level() {
    let cores: Vec<Vec2> = cryo_instances(7150.0, 7520.0)
        .iter()
        .filter(|i| i.identifier == "Collectible")
        .map(crate::level::ldtk_entity_center)
        .collect();
    for c in TRAIL.iter().chain([&KEEPSAKE]) {
        assert!(
            cores.iter().any(|p| p.distance(*c) <= 2.0),
            "missing {c:?} (python3 tools/generate_cryo_conduit_ldtk.py)"
        );
    }
}

/// Jumping where the trail starts carries the rider through every breadcrumb onto the ridge
/// and the keepsake, with or without Turbo.
#[test]
fn test_following_the_trail_collects_the_keepsake() {
    for turbo in [false, true] {
        for jump_at in [7095.0, 7110.0, 7130.0] {
            let (path, relics, cores) = ride_the_kicker(Some(jump_at), turbo);
            assert_eq!(relics, 1, "turbo {turbo}, jump at {jump_at}: keepsake missed");
            assert_eq!(
                trail_hits(&path),
                vec![true; TRAIL.len()],
                "turbo {turbo}, jump at {jump_at}: the arc leaves the trail"
            );
            assert!(cores >= TRAIL.len() as u32, "turbo {turbo}, jump at {jump_at}: {cores} cores");
        }
    }
}

/// Riding the kicker without jumping never touches the trail, so the cores only mark the
/// jump line and can't be mistaken for the safe route below.
#[test]
fn test_the_trail_marks_only_the_jump_line() {
    let (path, relics, _) = ride_the_kicker(None, false);
    assert_eq!(relics, 0, "the low route doesn't reach the keepsake");
    assert_eq!(trail_hits(&path), vec![false; TRAIL.len()]);
}
