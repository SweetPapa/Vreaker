//! Regression tests for the second recorded playtest (2026-12-06, 17 minutes).
//!
//! The notes it came from: enemies stuck on boost pads looped the pad sound, enemies off
//! screen were audible, the snowmobile headlight was a solid rectangle, enemies stood still
//! instead of pressing Levy, checkpoints needed to be touched on foot, and Down-B over a pit
//! was a self-destruct.

use bevy::prelude::*;

use super::{physics_test_app, step_fixed_ticks};
use crate::audio::{SFX_VIEW_HALF, SfxListener, combat_visual_pos, spatial_sfx_gain};
use crate::combat::CombatVisualEvent;
use crate::enemies::{EnemyArchetype, spawn_stage_enemy};
use crate::physics::{
    BoostPad, JumpPad, KinematicBody, MagRail, MovementEvent, MovementFxKind, MovementState,
    SolidRect,
};

fn movement_events(app: &App) -> Vec<MovementEvent> {
    let messages = app.world().resource::<Messages<MovementEvent>>();
    messages.get_cursor().read(messages).copied().collect()
}

fn floor(app: &mut App, min_x: f32, max_x: f32) {
    app.world_mut()
        .spawn(SolidRect::from_min_max(Vec2::new(min_x, -32.0), Vec2::new(max_x, 0.0)));
}

/// Playtest 06:46 / 10:17: "one of the enemies is getting stuck on the accelerator". An enemy
/// pacing against a boost pad was flung back on every turn and re-fired the pad sound forever.
#[test]
fn test_enemies_walk_over_pads_without_triggering_them() {
    let (mut app, _player) = physics_test_app(Vec2::new(4000.0, 18.0));
    floor(&mut app, -600.0, 600.0);
    // A left-pointing boost pad, a spring and a mag-rail under where enemies stand.
    app.world_mut().spawn(BoostPad::new(
        Vec2::new(0.0, 4.0),
        Vec2::new(64.0, 8.0),
        Vec2::NEG_X,
        620.0,
    ));
    app.world_mut()
        .spawn(JumpPad::new(Vec2::new(-300.0, 5.0), Vec2::new(40.0, 10.0), 600.0));
    app.world_mut()
        .spawn(MagRail::new(Vec2::new(300.0, 6.0), Vec2::new(200.0, 14.0), 1.0, 700.0));

    let mut bodies = Vec::new();
    for x in [0.0, -300.0, 300.0] {
        let body = app
            .world_mut()
            .spawn((
                KinematicBody {
                    position: Vec2::new(x, 18.0),
                    state: MovementState::Grounded,
                    ..default()
                },
                Transform::from_xyz(x, 18.0, 0.0),
            ))
            .id();
        bodies.push(body);
    }
    // And a real patrolling enemy whose home is on the boost pad.
    let striker = {
        let mut cmds = app.world_mut().commands();
        let id = spawn_stage_enemy(
            &mut cmds,
            EnemyArchetype::LightStriker,
            Vec2::new(0.0, 22.0),
            false,
            None,
        );
        app.world_mut().flush();
        id
    };

    step_fixed_ticks(&mut app, 300);

    for &body in &bodies {
        let b = app.world().get::<KinematicBody>(body).unwrap();
        assert!(
            b.velocity.length() < 120.0,
            "a non-player body must not be boosted or sprung by pads, got v={:?} at {:?}",
            b.velocity,
            b.position
        );
    }
    let pad_noise: Vec<_> = movement_events(&app)
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                MovementFxKind::BoostPad | MovementFxKind::JumpPad | MovementFxKind::MagRail
            )
        })
        .collect();
    assert!(
        pad_noise.is_empty(),
        "enemies must not fire pad events (each one plays a sound): {pad_noise:?}"
    );
    let s = app.world().get::<KinematicBody>(striker).unwrap();
    assert_eq!(s.state, MovementState::Grounded, "the patrolling enemy stays on its feet");
}

/// Playtest 13:37: "enemies that are off-screen are making noises". World sounds play at full
/// level on screen, fade at the edge and are silent past 1.15x the half-screen.
#[test]
fn test_world_sounds_fade_out_past_the_screen_edge() {
    let cam = Vec2::new(1000.0, 300.0);
    let at = |fx: f32, fy: f32| {
        spatial_sfx_gain(Some(cam), cam + Vec2::new(SFX_VIEW_HALF.x * fx, SFX_VIEW_HALF.y * fy))
    };
    assert_eq!(at(0.0, 0.0), 1.0);
    assert_eq!(at(0.9, 0.0), 1.0, "on screen is full level");
    assert_eq!(at(-0.9, 0.9), 1.0);
    let edge = at(1.05, 0.0);
    assert!(edge > 0.0 && edge < 1.0, "just past the edge fades, got {edge}");
    assert_eq!(at(1.2, 0.0), 0.0, "past 1.15x half-screen is silent");
    assert_eq!(at(0.0, -1.3), 0.0, "below the screen is silent too");
    assert_eq!(at(-3.0, 0.0), 0.0);
    assert_eq!(
        spatial_sfx_gain(None, Vec2::new(9e4, 9e4)),
        1.0,
        "with no camera (headless) nothing is culled"
    );
    assert_eq!(
        combat_visual_pos(&CombatVisualEvent::GroundSlam { pos: Vec2::new(5.0, 6.0) }),
        Some(Vec2::new(5.0, 6.0))
    );
    assert_eq!(
        combat_visual_pos(&CombatVisualEvent::GravityFlipWave { inverted: true }),
        None,
        "screen-wide cues are never culled"
    );
}

/// The same, end to end: an enemy pad/jump sound far off screen spawns no audio player, the
/// same sound beside the camera does, and Levy's own sounds always play.
#[test]
fn test_offscreen_enemy_movement_sounds_spawn_no_audio() {
    use crate::audio::GameAudioPlugin;
    use crate::player::Player;
    use crate::rendering::PixelWorldCamera;
    use crate::state::AppState;
    use bevy::asset::AssetPlugin;
    use bevy::state::app::StatesPlugin;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        StatesPlugin,
        crate::state::GameStatePlugin,
    ));
    app.init_asset::<AudioSource>()
        .init_resource::<crate::enemies::EncounterStatus>()
        .add_message::<MovementEvent>()
        .add_message::<CombatVisualEvent>()
        .add_message::<crate::combat::CombatHitEvent>()
        .add_message::<crate::combat::BusterShotEvent>()
        .add_message::<crate::enemies::BlastZoneKoEvent>()
        .add_plugins(GameAudioPlugin);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();

    app.world_mut()
        .spawn((PixelWorldCamera::default(), Transform::from_xyz(0.0, 0.0, 0.0)));
    let levy = app.world_mut().spawn(Player).id();
    let enemy = app.world_mut().spawn_empty().id();

    let count_players = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&AudioPlayer>().iter(world).count()
    };
    let run = |app: &mut App, entity: Entity, pos: Vec2| {
        let before = count_players(app);
        app.world_mut().write_message(MovementEvent {
            entity,
            kind: MovementFxKind::JumpPad,
            pos,
            dir: Vec2::Y,
        });
        app.update();
        count_players(app) - before
    };

    assert_eq!(run(&mut app, enemy, Vec2::new(2000.0, 0.0)), 0, "off screen: silent");
    assert_eq!(run(&mut app, enemy, Vec2::new(120.0, 40.0)), 1, "on screen: heard");
    assert_eq!(
        run(&mut app, levy, Vec2::new(2000.0, 0.0)),
        1,
        "Levy's own sounds are never culled"
    );
    assert!(app.world().resource::<SfxListener>().center.is_some());
}

/// Playtest 07:49: "my headlights are a giant rectangle". The beam is now the lamp-cone shader:
/// narrow at the sled's lamp and opening forward.
#[test]
fn test_snowmobile_headlight_is_a_cone_starting_at_the_lamp() {
    use crate::rendering::vfx_energy::vfx_mode;
    use crate::rendering::{
        HEADLIGHT_BEAM_LENGTH, HEADLIGHT_BEAM_WIDTH, headlight_cone_material,
        headlight_cone_transform,
    };

    for boosting in [false, true] {
        let mat = headlight_cone_material(boosting);
        assert_eq!(mat.data.params0.x, vfx_mode::LAMP_LIGHT_CONE);
        assert!(mat.data.color_a.w < 0.5, "the beam stays translucent");
    }
    let tf = headlight_cone_transform();
    // The unit quad's top edge (uv.y = 0) is the cone's narrow end.
    let narrow = tf.transform_point(Vec3::new(0.0, 0.5, 0.0));
    let wide = tf.transform_point(Vec3::new(0.0, -0.5, 0.0));
    assert!(
        (20.0..=45.0).contains(&narrow.x),
        "the beam starts at the sled's front lamp, got {narrow:?}"
    );
    assert!(
        wide.x - narrow.x > HEADLIGHT_BEAM_LENGTH * 0.95,
        "and opens forward (+x), got {narrow:?} -> {wide:?}"
    );
    assert!((wide.y - narrow.y).abs() < 20.0, "nearly level");
    let far_end_width = (tf.transform_point(Vec3::new(0.5, -0.5, 0.0))
        - tf.transform_point(Vec3::new(-0.5, -0.5, 0.0)))
    .length();
    assert!((far_end_width - HEADLIGHT_BEAM_WIDTH).abs() < 1.0);
}

/// Playtest 08:51: "checkpoints should also register even if you jump over them". The trigger
/// is a tall gate: anywhere in a 230 px pillar above the pylon counts.
#[test]
fn test_jumping_over_a_checkpoint_still_activates_it() {
    use crate::enemies::{
        CHECKPOINT_GATE_HEIGHT, PlayerCheckpoint, checkpoint_gate_contains,
    };
    use crate::physics::CheckpointBeacon;

    let base = Vec2::new(500.0, 0.0);
    assert!(checkpoint_gate_contains(base, base + Vec2::new(0.0, 18.0)), "on foot");
    assert!(checkpoint_gate_contains(base, base + Vec2::new(-30.0, 160.0)), "mid-jump");
    assert!(checkpoint_gate_contains(base, base + Vec2::new(10.0, CHECKPOINT_GATE_HEIGHT - 1.0)));
    assert!(!checkpoint_gate_contains(base, base + Vec2::new(0.0, CHECKPOINT_GATE_HEIGHT + 40.0)));
    assert!(!checkpoint_gate_contains(base, base + Vec2::new(60.0, 18.0)));

    // End to end: Levy arcs over the pylon 150 px up and never touches the ground near it.
    let (mut app, player) = physics_test_app(Vec2::new(380.0, 150.0));
    floor(&mut app, -200.0, 1200.0);
    let beacon = app.world_mut().spawn(CheckpointBeacon::new(3, base)).id();
    {
        let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
        body.state = MovementState::Airborne;
        body.velocity = Vec2::new(520.0, 260.0);
    }
    step_fixed_ticks(&mut app, 24);
    let b = app.world().get::<KinematicBody>(player).unwrap();
    assert!(b.position.x > 532.0, "Levy flew past the pylon (x={:.0})", b.position.x);
    assert!(app.world().get::<CheckpointBeacon>(beacon).unwrap().activated);
    assert!((app.world().resource::<PlayerCheckpoint>().0.x - 500.0).abs() < 1.0);
}

/// Playtest 04:54: "Nooo! I down-B'd to my doom!" After 20 frames of Meteor Dive, Jump (with
/// the double jump left) or Shield cancels it.
#[test]
fn test_meteor_dive_can_be_cancelled_after_twenty_frames() {
    use crate::combat::{AirDodgeState, AttackKind, AttackState, METEOR_DIVE_CANCEL_SECS, MeteorDiveState};
    use crate::physics::PlayerIntent;

    let dive_over_pit = |app: &mut App, player: Entity| {
        {
            let mut body = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
            body.state = MovementState::Airborne;
            body.velocity = Vec2::ZERO;
            body.air_jumps_remaining = 1;
        }
        {
            let mut intent = app.world_mut().get_mut::<PlayerIntent>(player).unwrap();
            intent.move_axis = Vec2::new(0.0, -1.0);
            intent.special_just_pressed = true;
        }
        step_fixed_ticks(app, 1);
        *app.world_mut().get_mut::<PlayerIntent>(player).unwrap() = PlayerIntent::default();
        assert!(app.world().get::<MeteorDiveState>(player).unwrap().active);
    };
    let press = |app: &mut App, player: Entity, f: fn(&mut PlayerIntent)| {
        f(&mut app.world_mut().get_mut::<PlayerIntent>(player).unwrap());
        step_fixed_ticks(app, 1);
        *app.world_mut().get_mut::<PlayerIntent>(player).unwrap() = PlayerIntent::default();
    };
    let cancel_ticks = (METEOR_DIVE_CANCEL_SECS * 60.0).ceil() as usize;

    // Jump: too early does nothing, after the window it becomes the double jump.
    let (mut app, player) = physics_test_app(Vec2::new(0.0, 500.0));
    dive_over_pit(&mut app, player);
    step_fixed_ticks(&mut app, 8);
    press(&mut app, player, |i| i.jump_just_pressed = true);
    assert!(
        app.world().get::<MeteorDiveState>(player).unwrap().active,
        "the dive commits for its first 20 frames"
    );
    step_fixed_ticks(&mut app, cancel_ticks);
    press(&mut app, player, |i| i.jump_just_pressed = true);
    let dive = app.world().get::<MeteorDiveState>(player).unwrap();
    let body = app.world().get::<KinematicBody>(player).unwrap();
    assert!(!dive.active, "Jump cancels the dive after the window");
    assert!(body.velocity.y > 200.0, "into a double jump, vy={}", body.velocity.y);
    assert_eq!(body.air_jumps_remaining, 0);
    assert_ne!(
        app.world().get::<AttackState>(player).unwrap().active_move,
        Some(AttackKind::DownSpecialDive)
    );

    // Shield: cancels into an air dodge.
    let (mut app, player) = physics_test_app(Vec2::new(0.0, 500.0));
    dive_over_pit(&mut app, player);
    step_fixed_ticks(&mut app, cancel_ticks);
    press(&mut app, player, |i| {
        i.guard_just_pressed = true;
        i.guard_held = true;
        i.move_axis = Vec2::new(0.0, 1.0);
    });
    assert!(!app.world().get::<MeteorDiveState>(player).unwrap().active);
    assert!(
        app.world().get::<AirDodgeState>(player).unwrap().active_timer > 0.0,
        "Shield turns the cancelled dive into an air dodge"
    );
}
