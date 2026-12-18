//! Paired Rift Gates: the playtest note "it'd be cool if the portals like sucked you in and shot
//! you out through the other one". Gates sharing a link id pull Levy in, hold him for a moment,
//! and fire him out of the partner along that gate's exit direction. Enemies ignore them, and a
//! pair can never bounce Levy back and forth on its own.
//!
//! Second playtest: a Plasma Blitz across the deck just past a checkpoint clipped the gate Levy
//! *arrives* at, and it fired him back up to an earlier ledge (~14 s of backtracking). Pairs can
//! now be one-way: the ENTRY vortex teleports, the `exit_only` arrival ring never does. Every
//! Stage 4 pair is one-way and leads east; two-way pairs that remain possible re-arm late, ignore
//! grazes and dashes, and face Levy away from the partner.

use bevy::prelude::*;
use bevy_ecs_ldtk::EntityInstance;
use bevy_ecs_ldtk::ldtk::LdtkJson;
use bevy_ecs_ldtk::prelude::LdtkFields;

use super::{physics_test_app, step_fixed_ticks};
use crate::combat::{
    AttackKind, AttackState, DamagePercent, Hitbox, Hitstun, Invulnerable, Team,
};
use crate::enemies::{EnemyArchetype, spawn_stage_enemy};
use crate::level::ldtk_rect_to_bevy_min_max;
use crate::physics::{
    KinematicBody, MovementEvent, MovementFxKind, MovementState, PLAYER_FOOT_HALF_EXTENTS,
    PlayerIntent, RIFT_REENTRY_COOLDOWN_SECS, RIFT_TRANSIT_SECS, RiftGate, RiftGateRole,
    SolidRect, WorldEra, WorldEraKind,
};
use crate::player::PlayerRespawnState;
use crate::state::StageWorldEntity;

const STAGE4_LDTK: &str = "assets/levels/stage4_aegis_prime.ldtk";
const TICK: f32 = 1.0 / 60.0;

fn movement_events(app: &App) -> Vec<MovementEvent> {
    let messages = app.world().resource::<Messages<MovementEvent>>();
    messages.get_cursor().read(messages).copied().collect()
}

fn rift_events(app: &App, kind: MovementFxKind) -> Vec<MovementEvent> {
    movement_events(app)
        .into_iter()
        .filter(|e| e.kind == kind)
        .collect()
}

fn floor(app: &mut App, min_x: f32, max_x: f32) {
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(min_x, -32.0),
        Vec2::new(max_x, 0.0),
    ));
}

fn body(app: &App, e: Entity) -> KinematicBody {
    app.world().get::<KinematicBody>(e).unwrap().clone()
}

fn place(app: &mut App, e: Entity, pos: Vec2) {
    let mut b = app.world_mut().get_mut::<KinematicBody>(e).unwrap();
    *b = KinematicBody::at(pos);
}

/// Touching gate A pulls Levy in, holds him at A's center for the transit (no gravity, no
/// input), then fires him out of partner B, just outside B along B's exit direction, at B's
/// exit speed: airborne, with his double jump back.
#[test]
fn test_entering_gate_a_fires_levy_out_of_gate_b() {
    let (mut app, player) = physics_test_app(Vec2::new(0.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let a = RiftGate::new(7, Vec2::new(120.0, 26.0), 24.0, 180.0, 300.0);
    let b = RiftGate::new(7, Vec2::new(900.0, 260.0), 24.0, 45.0, 500.0);
    app.world_mut().spawn(a);
    let b_entity = app.world_mut().spawn(b).id();
    // A gate with no partner does nothing.
    app.world_mut().spawn(RiftGate::new(
        99,
        Vec2::new(-200.0, 26.0),
        24.0,
        90.0,
        900.0,
    ));

    // Levy runs right into A holding right, then mashes jump while he is inside the rift.
    {
        let mut b0 = app.world_mut().get_mut::<KinematicBody>(player).unwrap();
        b0.state = MovementState::Grounded;
        b0.air_jumps_remaining = 0;
    }
    app.world_mut()
        .get_mut::<PlayerIntent>(player)
        .unwrap()
        .move_axis = Vec2::X;

    let mut captured_at = None;
    let mut held_positions = Vec::new();
    let mut exited_at = None;
    for tick in 0..120 {
        let mashing = captured_at.is_some_and(|c: usize| tick > c && tick <= c + 6);
        app.world_mut()
            .get_mut::<PlayerIntent>(player)
            .unwrap()
            .jump_just_pressed = mashing && tick % 2 == 0;
        step_fixed_ticks(&mut app, 1);
        let now = body(&app, player);
        if captured_at.is_none() && now.rift_transit.is_some() {
            captured_at = Some(tick);
        }
        if captured_at.is_some() && exited_at.is_none() {
            if now.rift_transit.is_some() {
                held_positions.push((now.position, now.velocity));
            } else {
                exited_at = Some((tick, now.clone()));
            }
        }
        if exited_at.is_some() {
            break;
        }
    }
    let captured_at = captured_at.expect("walking into gate A pulls Levy in");
    let (exit_tick, out) = exited_at.expect("Levy comes out of gate B");

    // Held inside the rift for the transit, drawn onto A's center, motionless.
    let held_ticks = exit_tick - captured_at;
    let expected = (RIFT_TRANSIT_SECS / TICK).round() as usize;
    assert!(
        held_ticks.abs_diff(expected) <= 1,
        "held for {held_ticks} ticks, expected ~{expected}"
    );
    for &(_, vel) in &held_positions {
        assert_eq!(vel, Vec2::ZERO, "no gravity or input while inside the rift");
    }
    let (last_held, _) = *held_positions.last().unwrap();
    assert!(
        last_held.distance(a.center) < 1.0,
        "drawn into A's center, was at {last_held:?}"
    );

    // Fired out of B: one physics tick after being placed just outside B along its exit.
    let exit_pos = b.exit_position(PLAYER_FOOT_HALF_EXTENTS);
    assert!(
        !b.overlaps(exit_pos, PLAYER_FOOT_HALF_EXTENTS),
        "placed outside B's disc"
    );
    let launch = b.exit_dir * 500.0;
    assert!(
        out.position.distance(exit_pos + launch * TICK) < 4.0,
        "came out at {:?}, expected near {:?}",
        out.position,
        exit_pos + launch * TICK
    );
    assert!(
        (out.velocity - launch).length() < 25.0,
        "launched at {:?}, expected B's 45 degrees at 500 px/s = {launch:?}",
        out.velocity
    );
    assert_eq!(out.state, MovementState::Airborne);
    assert_eq!(out.air_jumps_remaining, 1, "double jump refreshed");
    assert!(out.rift_cooldown > RIFT_REENTRY_COOLDOWN_SECS - 2.0 * TICK);
    assert_eq!(out.rift_ignore_gate, Some(b_entity));

    let enters = rift_events(&app, MovementFxKind::RiftEnter);
    let exits = rift_events(&app, MovementFxKind::RiftExit);
    assert_eq!(enters.len(), 1, "{enters:?}");
    assert_eq!(enters[0].pos, a.center);
    assert_eq!(exits.len(), 1, "{exits:?}");
    assert_eq!(exits[0].pos, b.center);
    assert!((exits[0].dir - b.exit_dir).length() < 1e-4);
}

/// Classic portal ping-pong: B fires Levy straight up so gently that he drops right back into B
/// and stands in it. Over several seconds he passes through once; B ignores him while he is
/// still leaving it. Once he has walked clear, B works again.
#[test]
fn test_cooldown_stops_a_bounce_back_loop() {
    let (mut app, player) = physics_test_app(Vec2::new(0.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let a = RiftGate::new(3, Vec2::new(0.0, 24.0), 24.0, 0.0, 200.0);
    let b = RiftGate::new(3, Vec2::new(600.0, 24.0), 24.0, 90.0, 240.0);
    app.world_mut().spawn(a);
    app.world_mut().spawn(b);

    // Levy stands still inside A.
    place(&mut app, player, Vec2::new(0.0, 18.0));
    step_fixed_ticks(&mut app, 240);

    assert_eq!(
        rift_events(&app, MovementFxKind::RiftEnter).len(),
        1,
        "passed through once"
    );
    assert_eq!(rift_events(&app, MovementFxKind::RiftExit).len(), 1);
    let now = body(&app, player);
    assert_eq!(
        now.state,
        MovementState::Grounded,
        "landed back on the floor"
    );
    assert!(
        b.overlaps(now.position, now.half_extents),
        "standing in B's disc ({:?}) without being sent back",
        now.position
    );
    assert!(now.rift_transit.is_none());

    // Walk clear of B, wait out the cooldown, then walk back in: B sends him to A.
    app.world_mut()
        .get_mut::<PlayerIntent>(player)
        .unwrap()
        .move_axis = Vec2::X;
    step_fixed_ticks(&mut app, 40);
    let clear = body(&app, player);
    assert!(
        !b.overlaps(clear.position, clear.half_extents),
        "walked clear of B"
    );
    app.world_mut()
        .get_mut::<PlayerIntent>(player)
        .unwrap()
        .move_axis = Vec2::NEG_X;
    let mut back_at_a = false;
    for _ in 0..90 {
        step_fixed_ticks(&mut app, 1);
        if rift_events(&app, MovementFxKind::RiftExit).len() == 2 {
            back_at_a = true;
            break;
        }
    }
    assert!(
        back_at_a,
        "after leaving B, walking back into it is a fresh trip"
    );
    let exits = rift_events(&app, MovementFxKind::RiftExit);
    assert_eq!(exits[1].pos, a.center, "the second trip comes out of A");
}

/// Enemies (bodies without `PlayerIntent`) walk and stand in gates untouched, like pads.
#[test]
fn test_enemies_ignore_rift_gates() {
    let (mut app, player) = physics_test_app(Vec2::new(-3000.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let a = RiftGate::new(5, Vec2::new(0.0, 24.0), 24.0, 0.0, 400.0);
    let b = RiftGate::new(5, Vec2::new(800.0, 24.0), 24.0, 0.0, 400.0);
    app.world_mut().spawn(a);
    app.world_mut().spawn(b);

    let dummy = app
        .world_mut()
        .spawn((
            KinematicBody {
                position: Vec2::new(0.0, 18.0),
                state: MovementState::Grounded,
                ..default()
            },
            Transform::from_xyz(0.0, 18.0, 0.0),
        ))
        .id();
    let striker = {
        let mut cmds = app.world_mut().commands();
        let id = spawn_stage_enemy(
            &mut cmds,
            EnemyArchetype::LightStriker,
            Vec2::new(800.0, 22.0),
            false,
            None,
        );
        app.world_mut().flush();
        id
    };

    let mut last = [body(&app, dummy).position, body(&app, striker).position];
    for _ in 0..180 {
        step_fixed_ticks(&mut app, 1);
        for (i, e) in [dummy, striker].into_iter().enumerate() {
            let b = body(&app, e);
            assert!(
                b.rift_transit.is_none(),
                "an enemy body was pulled into a gate"
            );
            assert!(
                b.position.distance(last[i]) < 40.0,
                "an enemy body jumped from {:?} to {:?} in one tick",
                last[i],
                b.position
            );
            last[i] = b.position;
        }
    }

    let d = body(&app, dummy);
    assert!(
        d.position.distance(Vec2::new(0.0, 18.0)) < 4.0,
        "the dummy stays in gate A, at {:?}",
        d.position
    );
    assert!(rift_events(&app, MovementFxKind::RiftEnter).is_empty());
    assert!(rift_events(&app, MovementFxKind::RiftExit).is_empty());
    assert!(body(&app, player).rift_transit.is_none());
}

fn stage4_instances() -> Vec<EntityInstance> {
    let raw = std::fs::read_to_string(STAGE4_LDTK).expect("Stage 4 LDtk exists");
    let project: LdtkJson = serde_json::from_str(&raw).expect("Stage 4 LDtk parses");
    project.levels[0].layer_instances.as_ref().unwrap()[0]
        .entity_instances
        .clone()
}

/// Lockdown arenas (min_x, max_x) of a level.
fn encounter_spans(instances: &[EntityInstance]) -> Vec<(f32, f32)> {
    instances
        .iter()
        .filter(|i| i.identifier == "EncounterZone")
        .map(|i| {
            let (min, max) = ldtk_rect_to_bevy_min_max(i);
            (min.x, max.x)
        })
        .collect()
}

fn same_side_of_every_lockdown(spans: &[(f32, f32)], xs: &[f32]) -> bool {
    spans
        .iter()
        .all(|&(lo, hi)| xs.iter().all(|&x| x < lo) || xs.iter().all(|&x| x > hi))
}

fn aabb_hits_solid(pos: Vec2, half: Vec2, solids: &[SolidRect]) -> Option<SolidRect> {
    solids.iter().copied().find(|s| {
        (pos.x - s.center.x).abs() < half.x + s.half_extents.x
            && (pos.y - s.center.y).abs() < half.y + s.half_extents.y
    })
}

/// The Stage 4 map hydrates real `RiftGate` components from its "RiftGate" entities: at least two
/// complete pairs, every link id with exactly two gates, every gate and exit point in open air
/// (in either era), and no pair reaching across a lockdown arena.
#[test]
fn test_stage4_rift_gates_hydrate_as_complete_pairs() {
    let instances = stage4_instances();
    let gate_insts: Vec<&EntityInstance> = instances
        .iter()
        .filter(|i| i.identifier == "RiftGate")
        .collect();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in &instances {
        app.world_mut().spawn(inst.clone());
    }
    app.update();
    let world = app.world_mut();
    let gates: Vec<(RiftGate, bool)> = world
        .query::<(&RiftGate, Has<StageWorldEntity>)>()
        .iter(world)
        .map(|(g, tagged)| (*g, tagged))
        .collect();
    let solids: Vec<SolidRect> = world.query::<&SolidRect>().iter(world).copied().collect();

    assert_eq!(
        gates.len(),
        gate_insts.len(),
        "every RiftGate entity hydrates a gate"
    );
    assert!(
        gates.iter().all(|&(_, tagged)| tagged),
        "gates are stage entities, so a stage switch clears them"
    );
    // Hydrated values match the LDtk fields.
    for inst in &gate_insts {
        let (min, max) = ldtk_rect_to_bevy_min_max(inst);
        let center = (min + max) * 0.5;
        let gate = gates
            .iter()
            .map(|&(g, _)| g)
            .find(|g| g.center == center)
            .expect("a gate at each RiftGate entity's center");
        assert_eq!(gate.link_id, *inst.get_int_field("link_id").unwrap() as u32);
        assert!(
            (gate.exit_angle_deg() - inst.get_float_field("exit_angle_deg").unwrap()).abs() < 0.01
        );
        assert_eq!(
            gate.exit_speed,
            *inst.get_float_field("exit_speed").unwrap()
        );
        assert_eq!(gate.radius, *inst.get_float_field("radius").unwrap());
        assert_eq!(
            gate.exit_only,
            inst.get_bool_field("exit_only").copied().unwrap_or(false)
        );
    }

    let mut links: Vec<u32> = gates.iter().map(|(g, _)| g.link_id).collect();
    links.sort_unstable();
    links.dedup();
    assert!(
        links.len() >= 2,
        "Stage 4 has at least two gate pairs, found {links:?}"
    );

    let spans = encounter_spans(&instances);
    assert!(spans.len() >= 3, "two lockdowns and the boss arena");
    for link in links {
        let pair: Vec<RiftGate> = gates
            .iter()
            .map(|&(g, _)| g)
            .filter(|g| g.link_id == link)
            .collect();
        assert_eq!(pair.len(), 2, "link {link} must have exactly two gates");
        for g in &pair {
            assert!(
                (60.0..=1200.0).contains(&g.exit_speed),
                "link {link}: exit speed {} should actually launch Levy",
                g.exit_speed
            );
            assert!(
                aabb_hits_solid(g.center, Vec2::splat(g.radius * 0.5), &solids).is_none(),
                "link {link}: gate at {:?} is buried in a solid",
                g.center
            );
            let exit = g.exit_position(PLAYER_FOOT_HALF_EXTENTS);
            if let Some(s) = aabb_hits_solid(exit, PLAYER_FOOT_HALF_EXTENTS, &solids) {
                panic!("link {link}: exit at {exit:?} is inside the solid {s:?}");
            }
        }
        assert!(
            same_side_of_every_lockdown(&spans, &[pair[0].center.x, pair[1].center.x]),
            "link {link} ({:?} <-> {:?}) reaches across a lockdown arena",
            pair[0].center,
            pair[1].center
        );
    }
}

/// Every trip through every Stage 4 gate, in both eras, ends with Levy standing on solid ground
/// (no pit, no wall) on the same side of every lockdown as the gates. Hands off, a trip is exactly
/// one pass with no ping-pong. Steering hard left or right for the whole flight may carry him
/// off the landing spot (even back into a gate), but never into a pit or past a lockdown.
/// An `exit_only` arrival ring starts no trip at all: dropped into one, Levy goes nowhere.
#[test]
fn test_stage4_rift_trips_land_safely() {
    let instances = stage4_instances();
    let spans = encounter_spans(&instances);
    // Everything that shapes a flight path, plus the blast zone; no enemies, pickups or story
    // triggers.
    const MOVEMENT: [&str; 11] = [
        "BlastZone",
        "SolidBlock",
        "Slope",
        "OneWayPlatform",
        "RiftGate",
        "LowGZone",
        "SingularityWell",
        "GravityFlipGate",
        "MagRail",
        "BoostPad",
        "JumpPad",
    ];

    let (mut app, player) = physics_test_app(Vec2::new(-3000.0, 2000.0));
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in instances
        .iter()
        .filter(|i| MOVEMENT.contains(&i.identifier.as_str()))
    {
        app.world_mut().spawn(inst.clone());
    }
    app.update();
    let gates: Vec<RiftGate> = {
        let world = app.world_mut();
        world.query::<&RiftGate>().iter(world).copied().collect()
    };
    assert!(gates.len() >= 4);

    let mut failures = Vec::new();
    for era in [WorldEraKind::Era2085, WorldEraKind::Era1700] {
        for entry in &gates {
            for steer in [0.0, -1.0, 1.0] {
                let partner = gates
                    .iter()
                    .find(|g| g.link_id == entry.link_id && g.center != entry.center)
                    .expect("partner");
                let trip = format!(
                    "{era:?}: link {} from {:?} out of {:?}, steering {steer}",
                    entry.link_id, entry.center, partner.center
                );
                app.world_mut().resource_mut::<WorldEra>().active = era;
                app.world_mut()
                    .resource_mut::<Messages<MovementEvent>>()
                    .clear();
                *app.world_mut()
                    .get_mut::<PlayerRespawnState>(player)
                    .unwrap() = PlayerRespawnState::default();
                place(&mut app, player, entry.center);
                if entry.role(Some(partner)) == RiftGateRole::Exit {
                    step_fixed_ticks(&mut app, 60);
                    if !rift_events(&app, MovementFxKind::RiftEnter).is_empty() {
                        failures.push(format!("{trip}: the exit-only ring sent Levy somewhere"));
                    }
                    continue;
                }

                let mut landed = None;
                let mut ko_at = None;
                let mut grounded_for = 0;
                let mut steering = true;
                for _ in 0..900 {
                    // Steer from the moment he is fired out until he first touches down (or is
                    // pulled into a gate again), then let go.
                    let b = body(&app, player);
                    let exits = rift_events(&app, MovementFxKind::RiftExit).len();
                    let enters = rift_events(&app, MovementFxKind::RiftEnter).len();
                    if b.state == MovementState::Grounded && exits > 0 || enters > 1 {
                        steering = false;
                    }
                    let axis = if steering && exits > 0 { steer } else { 0.0 };
                    app.world_mut()
                        .get_mut::<PlayerIntent>(player)
                        .unwrap()
                        .move_axis = Vec2::new(axis, 0.0);
                    let before = body(&app, player).position;
                    step_fixed_ticks(&mut app, 1);
                    if app
                        .world()
                        .get::<PlayerRespawnState>(player)
                        .unwrap()
                        .active
                    {
                        ko_at = Some(before);
                        break;
                    }
                    let b = body(&app, player);
                    let out = !rift_events(&app, MovementFxKind::RiftExit).is_empty();
                    if out && b.state == MovementState::Grounded && b.rift_transit.is_none() {
                        grounded_for += 1;
                        if grounded_for >= 20 {
                            landed = Some(b.position);
                            break;
                        }
                    } else {
                        grounded_for = 0;
                    }
                }
                app.world_mut()
                    .get_mut::<PlayerIntent>(player)
                    .unwrap()
                    .move_axis = Vec2::ZERO;

                let enters = rift_events(&app, MovementFxKind::RiftEnter);
                let exits = rift_events(&app, MovementFxKind::RiftExit);
                if let Some(at) = ko_at {
                    failures.push(format!(
                        "{trip}: KO'd (blast zone) at {at:?} after {} trip(s)",
                        exits.len()
                    ));
                    continue;
                }
                let Some(landed) = landed else {
                    let b = body(&app, player);
                    failures.push(format!(
                        "{trip}: never landed; ended at {:?} ({:?}, v {:?}) after {} trip(s)",
                        b.position,
                        b.state,
                        b.velocity,
                        exits.len()
                    ));
                    continue;
                };
                eprintln!("{trip}: landed at {landed:?} after {} trip(s)", exits.len());

                if exits.first().map(|e| e.pos) != Some(partner.center) {
                    failures.push(format!(
                        "{trip}: did not come out of the partner: {exits:?}"
                    ));
                }
                if steer == 0.0 && (enters.len() != 1 || exits.len() != 1) {
                    failures.push(format!(
                        "{trip}: hands off should be one pass, got {} in / {} out",
                        enters.len(),
                        exits.len()
                    ));
                }
                if landed.y <= -40.0 {
                    failures.push(format!("{trip}: landed at {landed:?}, below every floor"));
                }
                if !same_side_of_every_lockdown(
                    &spans,
                    &[entry.center.x, partner.center.x, landed.x],
                ) {
                    failures.push(format!(
                        "{trip}: landed at {landed:?}, past a lockdown arena"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "unsafe rift trips:\n{}",
        failures.join("\n")
    );
}

// -------------------------------------------------------------------------------------------
// One-way progression gates (second playtest)
// -------------------------------------------------------------------------------------------

fn intent_mut(app: &mut App, e: Entity) -> Mut<'_, PlayerIntent> {
    app.world_mut().get_mut::<PlayerIntent>(e).unwrap()
}

fn hold(app: &mut App, e: Entity, axis: Vec2) {
    intent_mut(app, e).move_axis = axis;
}

/// One tick with jump pressed (and held: always a full-height jump).
fn tap_jump(app: &mut App, e: Entity) {
    {
        let mut i = intent_mut(app, e);
        i.jump_just_pressed = true;
        i.jump_held = true;
    }
    step_fixed_ticks(app, 1);
    intent_mut(app, e).jump_just_pressed = false;
}

/// Plasma Blitz (Side-B) toward `dir`: special pressed for one tick with the stick held that way.
fn side_b(app: &mut App, e: Entity, dir: f32) {
    {
        let mut i = intent_mut(app, e);
        i.move_axis = Vec2::new(dir, 0.0);
        i.special_just_pressed = true;
        i.special_held = true;
    }
    step_fixed_ticks(app, 1);
    let mut i = intent_mut(app, e);
    i.special_just_pressed = false;
    i.special_held = false;
}

fn dashing(app: &App, e: Entity) -> bool {
    app.world()
        .get::<AttackState>(e)
        .is_some_and(|a| a.active_move == Some(AttackKind::SideSpecial) && a.active_timer > 0.0)
}

fn stand(app: &mut App, e: Entity, pos: Vec2) {
    place(app, e, pos);
    app.world_mut().get_mut::<KinematicBody>(e).unwrap().state = MovementState::Grounded;
    *intent_mut(app, e) = PlayerIntent::default();
}

/// Steps `ticks` single ticks, failing if Levy is ever pulled into a gate.
fn step_never_captured(app: &mut App, e: Entity, ticks: usize, what: &str) {
    for t in 0..ticks {
        step_fixed_ticks(app, 1);
        let b = body(app, e);
        assert!(
            b.rift_transit.is_none(),
            "{what}: pulled into a gate on tick {t} at {:?}",
            b.position
        );
    }
}

const ENTRY_AT: Vec2 = Vec2::new(100.0, 26.0);
const EXIT_AT: Vec2 = Vec2::new(600.0, 26.0);

/// A one-way pair on a flat floor: the entry vortex at x = 100 and the arrival ring at x = 600,
/// which fires Levy east at 300 px/s.
fn one_way_pair(app: &mut App) -> (RiftGate, RiftGate) {
    let entry = RiftGate::new(11, ENTRY_AT, 24.0, 90.0, 500.0);
    let exit = RiftGate::new(11, EXIT_AT, 24.0, 0.0, 300.0).as_exit_only();
    app.world_mut().spawn(entry);
    app.world_mut().spawn(exit);
    (entry, exit)
}

/// The arrival ring of a one-way pair never sends Levy anywhere: not when he walks through it,
/// stands in it, Plasma Blitzes through it along the ground either way, or jump-dashes through it.
#[test]
fn test_touching_or_dashing_through_an_exit_gate_never_teleports() {
    let (mut app, player) = physics_test_app(Vec2::new(480.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let (entry, exit) = one_way_pair(&mut app);
    assert_eq!(entry.role(Some(&exit)), RiftGateRole::Entry);
    assert_eq!(exit.role(Some(&entry)), RiftGateRole::Exit);
    assert!(RiftGateRole::Entry.captures() && !RiftGateRole::Exit.captures());

    // Walk east through the ring, then back west into it and stand there for two seconds.
    stand(&mut app, player, Vec2::new(480.0, 18.0));
    hold(&mut app, player, Vec2::X);
    step_never_captured(&mut app, player, 60, "walking east through the exit");
    assert!(
        body(&app, player).position.x > EXIT_AT.x + 60.0,
        "walked right through it"
    );
    hold(&mut app, player, Vec2::NEG_X);
    for _ in 0..90 {
        if body(&app, player).position.x <= EXIT_AT.x - 60.0 {
            break;
        }
        step_never_captured(&mut app, player, 1, "walking west through the exit");
    }
    assert!(body(&app, player).position.x <= EXIT_AT.x - 60.0);
    stand(&mut app, player, Vec2::new(EXIT_AT.x, 18.0));
    step_never_captured(&mut app, player, 120, "standing in the exit");
    assert!(
        exit.overlaps(body(&app, player).position, PLAYER_FOOT_HALF_EXTENTS),
        "stood inside the ring"
    );

    // Plasma Blitz straight through it along the ground, both ways.
    for dir in [1.0f32, -1.0] {
        stand(&mut app, player, Vec2::new(EXIT_AT.x - dir * 50.0, 18.0));
        step_never_captured(&mut app, player, 2, "settling before the blitz");
        side_b(&mut app, player, dir);
        assert!(dashing(&app, player), "the Plasma Blitz started");
        step_never_captured(&mut app, player, 40, "Plasma Blitz through the exit");
        assert!(
            (body(&app, player).position.x - EXIT_AT.x) * dir > 30.0,
            "dashed past the ring ({:?})",
            body(&app, player).position
        );
    }

    // Jump, then an aerial Plasma Blitz through the ring.
    stand(&mut app, player, Vec2::new(EXIT_AT.x - 80.0, 18.0));
    step_never_captured(&mut app, player, 2, "settling before the jump");
    hold(&mut app, player, Vec2::X);
    tap_jump(&mut app, player);
    step_never_captured(&mut app, player, 4, "jumping toward the exit");
    side_b(&mut app, player, 1.0);
    hold(&mut app, player, Vec2::X);
    step_never_captured(&mut app, player, 50, "jump-dash through the exit");
    assert!(body(&app, player).position.x > EXIT_AT.x + 40.0);

    assert!(rift_events(&app, MovementFxKind::RiftEnter).is_empty());
    assert!(rift_events(&app, MovementFxKind::RiftExit).is_empty());
}

/// Touching the entry vortex still pulls Levy in and fires him out of the arrival ring at its own
/// exit point and speed, facing the way he is fired. Walking back west through the ring later does
/// nothing: the pair only goes one way.
#[test]
fn test_entry_gate_fires_levy_out_of_its_exit_and_never_back() {
    let (mut app, player) = physics_test_app(Vec2::new(230.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let (entry, exit) = one_way_pair(&mut app);
    stand(&mut app, player, Vec2::new(230.0, 18.0));
    hold(&mut app, player, Vec2::NEG_X);

    let mut out = None;
    for _ in 0..120 {
        step_fixed_ticks(&mut app, 1);
        if body(&app, player).rift_transit.is_some() {
            hold(&mut app, player, Vec2::ZERO);
        }
        if !rift_events(&app, MovementFxKind::RiftExit).is_empty() {
            out = Some(body(&app, player));
            break;
        }
    }
    let out = out.expect("walking west into the entry sends Levy out of the exit");
    let enters = rift_events(&app, MovementFxKind::RiftEnter);
    let exits = rift_events(&app, MovementFxKind::RiftExit);
    assert_eq!(enters.len(), 1);
    assert_eq!(enters[0].pos, entry.center, "pulled into the entry");
    assert_eq!(exits[0].pos, exit.center, "fired out of the exit");
    let launch = exit.exit_velocity();
    let exit_pos = exit.exit_position(PLAYER_FOOT_HALF_EXTENTS);
    assert!(
        out.position.distance(exit_pos + launch * TICK) < 4.0,
        "came out at {:?}, expected near {:?}",
        out.position,
        exit_pos + launch * TICK
    );
    assert!(
        (out.velocity - launch).length() < 25.0,
        "launched at {:?}, expected {launch:?}",
        out.velocity
    );
    assert_eq!(out.state, MovementState::Airborne);
    assert_eq!(out.facing, 1.0, "faces east, the way he is fired");

    // He lands east of the ring, then walks back west through it and on past it.
    step_fixed_ticks(&mut app, 90);
    assert!(body(&app, player).position.x > exit.center.x + 30.0);
    hold(&mut app, player, Vec2::NEG_X);
    for _ in 0..150 {
        if body(&app, player).position.x < exit.center.x - 60.0 {
            break;
        }
        step_never_captured(&mut app, player, 1, "walking back west through the exit");
    }
    assert!(
        body(&app, player).position.x < exit.center.x - 60.0,
        "walked through the ring"
    );
    assert_eq!(rift_events(&app, MovementFxKind::RiftEnter).len(), 1);
    assert_eq!(rift_events(&app, MovementFxKind::RiftExit).len(), 1);
}

/// A pair left two-way is made robust:
/// - after a trip no gate re-arms for `RIFT_TWO_WAY_REARM_SECS` (~1.5 s), even if Levy walks clear
///   of the gate he came out of and straight back in;
/// - he must actually get into a gate (his center inside the disc): brushing its rim does
///   nothing, and neither does a Plasma Blitz through it;
/// - he comes out facing away from the partner, even when fired straight up.
#[test]
fn test_two_way_pair_rearms_late_ignores_grazes_and_dashes_and_faces_away() {
    use crate::physics::RIFT_TWO_WAY_REARM_SECS;

    // Facing and the late re-arm.
    let (mut app, player) = physics_test_app(Vec2::new(70.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let a = RiftGate::new(21, Vec2::new(0.0, 24.0), 24.0, 180.0, 200.0);
    let b = RiftGate::new(21, Vec2::new(600.0, 24.0), 24.0, 90.0, 240.0);
    app.world_mut().spawn(a);
    app.world_mut().spawn(b);
    assert_eq!(a.role(Some(&b)), RiftGateRole::TwoWay);
    stand(&mut app, player, Vec2::new(70.0, 18.0));
    hold(&mut app, player, Vec2::NEG_X);
    let mut tick = 0usize;
    let mut exit_tick = None;
    while exit_tick.is_none() && tick < 120 {
        step_fixed_ticks(&mut app, 1);
        tick += 1;
        if body(&app, player).rift_transit.is_some() {
            hold(&mut app, player, Vec2::ZERO);
        }
        if rift_events(&app, MovementFxKind::RiftExit).len() == 1 {
            exit_tick = Some(tick);
        }
    }
    let exit_tick = exit_tick.expect("walking west into A sends Levy out of B");
    let out = body(&app, player);
    assert_eq!(
        out.facing, 1.0,
        "fired straight up out of B, he faces away from A (west of B)"
    );
    assert!(out.rift_cooldown >= RIFT_TWO_WAY_REARM_SECS - 2.0 * TICK);

    // He drifts clear of B, waits out the old 0.6 s cooldown outside it, and walks straight back
    // in, all inside the re-arm window. B must not send him back yet.
    let step = |app: &mut App, tick: &mut usize| {
        step_fixed_ticks(app, 1);
        *tick += 1;
    };
    let since_exit = |tick: usize| (tick - exit_tick) as f32 * TICK;
    hold(&mut app, player, Vec2::X);
    let clear_x = b.center.x + b.radius + PLAYER_FOOT_HALF_EXTENTS.x + 4.0;
    for _ in 0..60 {
        if body(&app, player).position.x > clear_x {
            break;
        }
        step(&mut app, &mut tick);
    }
    assert!(body(&app, player).position.x > clear_x);
    hold(&mut app, player, Vec2::ZERO);
    while since_exit(tick) < RIFT_REENTRY_COOLDOWN_SECS + 0.1 {
        step(&mut app, &mut tick);
    }
    assert!(
        !b.overlaps(body(&app, player).position, PLAYER_FOOT_HALF_EXTENTS),
        "still clear of B once the old cooldown is over"
    );
    // Let go just inside the disc so he slides to a stop near its middle.
    hold(&mut app, player, Vec2::NEG_X);
    for _ in 0..60 {
        if body(&app, player).position.x <= b.center.x + 30.0 {
            break;
        }
        step(&mut app, &mut tick);
    }
    hold(&mut app, player, Vec2::ZERO);
    let back_in = since_exit(tick);
    assert!(
        back_in < RIFT_TWO_WAY_REARM_SECS - 0.1,
        "the walk out and back took {back_in:.2}s; it must fit inside the re-arm window"
    );
    // He stays in B past the re-arm window: having never left it since, he isn't taken.
    while since_exit(tick) < RIFT_TWO_WAY_REARM_SECS + 0.5 {
        step(&mut app, &mut tick);
        assert_eq!(
            rift_events(&app, MovementFxKind::RiftEnter).len(),
            1,
            "B took Levy back {:.2}s after he arrived, without him leaving it again",
            since_exit(tick)
        );
    }
    assert!(b.overlaps(body(&app, player).position, PLAYER_FOOT_HALF_EXTENTS));
    // Walking out and back in after the window is a fresh, deliberate trip.
    hold(&mut app, player, Vec2::X);
    for _ in 0..60 {
        if body(&app, player).position.x > clear_x {
            break;
        }
        step(&mut app, &mut tick);
    }
    hold(&mut app, player, Vec2::NEG_X);
    for _ in 0..90 {
        step(&mut app, &mut tick);
        if rift_events(&app, MovementFxKind::RiftEnter).len() == 2 {
            break;
        }
    }
    let enters = rift_events(&app, MovementFxKind::RiftEnter);
    assert_eq!(enters.len(), 2, "walking back into B after the window is a trip");
    assert_eq!(enters[1].pos, b.center);

    // Grazes and dashes.
    let (mut app, player) = physics_test_app(Vec2::new(160.0, 18.0));
    floor(&mut app, -400.0, 1400.0);
    // `low` hangs so its disc only brushes the top of Levy's collider as he walks under it.
    let low = RiftGate::new(22, Vec2::new(300.0, 56.0), 24.0, 0.0, 300.0);
    let c = RiftGate::new(23, Vec2::new(700.0, 24.0), 24.0, 0.0, 300.0);
    app.world_mut().spawn(low);
    app.world_mut()
        .spawn(RiftGate::new(22, Vec2::new(1200.0, 300.0), 24.0, 0.0, 300.0));
    app.world_mut().spawn(c);
    app.world_mut()
        .spawn(RiftGate::new(23, Vec2::new(-300.0, 300.0), 24.0, 180.0, 300.0));

    stand(&mut app, player, Vec2::new(160.0, 18.0));
    hold(&mut app, player, Vec2::X);
    let mut brushed = false;
    for _ in 0..80 {
        if body(&app, player).position.x > 360.0 {
            break;
        }
        step_never_captured(&mut app, player, 1, "walking under a two-way gate's rim");
        brushed |= low.overlaps(body(&app, player).position, PLAYER_FOOT_HALF_EXTENTS);
    }
    assert!(brushed, "his collider did brush the gate's disc");

    stand(&mut app, player, Vec2::new(c.center.x - 36.0, 18.0));
    step_never_captured(&mut app, player, 2, "settling before the blitz");
    side_b(&mut app, player, 1.0);
    assert!(dashing(&app, player));
    hold(&mut app, player, Vec2::X);
    step_never_captured(&mut app, player, 30, "Plasma Blitz through a two-way gate");
    assert!(body(&app, player).position.x > c.center.x + 34.0, "dashed through");

    // Walking into it on purpose still works.
    hold(&mut app, player, Vec2::NEG_X);
    for _ in 0..120 {
        step_fixed_ticks(&mut app, 1);
        if !rift_events(&app, MovementFxKind::RiftEnter).is_empty() {
            break;
        }
    }
    let enters = rift_events(&app, MovementFxKind::RiftEnter);
    assert_eq!(enters.len(), 1, "walking into the gate is a trip");
    assert_eq!(enters[0].pos, c.center);
}

/// Risk (d), a Strider's hit just as Levy goes for a gate: while he is in hitstun no gate takes
/// him, so a knockback never flings him through a portal, and the pull resumes once he recovers.
/// Once a gate has him the pull wins: the rift's i-frames shrug off a hit mid-transit and he still
/// comes out of the exit.
#[test]
fn test_hitstun_keeps_levy_out_of_gates_until_he_recovers_then_the_pull_wins() {
    let (mut app, player) = physics_test_app(Vec2::new(ENTRY_AT.x, 18.0));
    floor(&mut app, -400.0, 1400.0);
    let (entry, exit) = one_way_pair(&mut app);
    stand(&mut app, player, Vec2::new(ENTRY_AT.x, 18.0));
    app.world_mut()
        .entity_mut(player)
        .insert(Hitstun::new(0.3));
    let mut captured_at = None;
    for tick in 0..60 {
        let stunned = app
            .world()
            .get::<Hitstun>(player)
            .is_some_and(Hitstun::is_active);
        step_fixed_ticks(&mut app, 1);
        if body(&app, player).rift_transit.is_some() {
            assert!(
                !stunned,
                "pulled into the entry while still in hitstun (tick {tick})"
            );
            captured_at = Some(tick);
            break;
        }
    }
    let captured_at = captured_at.expect("once the stun wears off, the entry takes him");
    assert!(
        captured_at as f32 * TICK >= 0.3 - 2.0 * TICK,
        "captured after {captured_at} ticks, before the 0.3 s stun ended"
    );

    // A hit lands on him inside the rift: no damage, no stun, and the trip completes.
    let striker = app
        .world_mut()
        .spawn((
            Team::Enemy,
            KinematicBody::at(Vec2::new(-200.0, 18.0)),
            Transform::from_xyz(-200.0, 18.0, 0.0),
        ))
        .id();
    let damage_before = app
        .world()
        .get::<DamagePercent>(player)
        .map_or(0.0, |d| d.0);
    let at = body(&app, player).position;
    app.world_mut().spawn((
        Hitbox {
            owner: striker,
            team: Team::Enemy,
            offset: Vec2::ZERO,
            radius: 40.0,
            damage: 14.0,
            base_kb: 260.0,
            kb_scale: 2.0,
            momentum_mult: 0.0,
            angle_deg: 35.0,
            attacker_speed: 0.0,
            facing: -1.0,
            lifetime: Timer::from_seconds(0.1, TimerMode::Once),
            piercing: false,
            despawn_on_expire: true,
            recoil_bounce_vy: None,
            hit_entities: std::collections::HashSet::new(),
            is_charged: false,
            min_hitstop_frames: 4,
        },
        Transform::from_xyz(at.x, at.y, 0.0),
    ));
    assert!(
        app.world()
            .get::<Invulnerable>(player)
            .is_some_and(Invulnerable::is_active),
        "untouchable inside the rift"
    );
    for _ in 0..40 {
        step_fixed_ticks(&mut app, 1);
        if !rift_events(&app, MovementFxKind::RiftExit).is_empty() {
            break;
        }
    }
    let exits = rift_events(&app, MovementFxKind::RiftExit);
    assert_eq!(exits.len(), 1, "the trip completes");
    assert_eq!(exits[0].pos, exit.center);
    assert_eq!(
        rift_events(&app, MovementFxKind::RiftEnter)[0].pos,
        entry.center
    );
    assert_eq!(
        app.world()
            .get::<DamagePercent>(player)
            .map_or(0.0, |d| d.0),
        damage_before,
        "the hit inside the rift did nothing"
    );
    assert!(
        !app.world()
            .get::<Hitstun>(player)
            .is_some_and(Hitstun::is_active),
        "and left no hitstun"
    );
}

// --- Stage 4 -------------------------------------------------------------------------------

/// Everything that shapes a flight path in Stage 4, plus the blast zone (no enemies, pickups or
/// story triggers).
const STAGE4_MOVEMENT: [&str; 11] = [
    "BlastZone",
    "SolidBlock",
    "Slope",
    "OneWayPlatform",
    "RiftGate",
    "LowGZone",
    "SingularityWell",
    "GravityFlipGate",
    "MagRail",
    "BoostPad",
    "JumpPad",
];

struct Stage4 {
    app: App,
    player: Entity,
    /// `(gate, partner)` for every gate, sorted by entity.
    gates: Vec<(RiftGate, RiftGate)>,
    lockdowns: Vec<(f32, f32)>,
    checkpoints_x: Vec<f32>,
    spawn: Vec2,
}

fn stage4_movement_app() -> Stage4 {
    let instances = stage4_instances();
    let (mut app, player) = physics_test_app(Vec2::new(-3000.0, 2000.0));
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in instances
        .iter()
        .filter(|i| STAGE4_MOVEMENT.contains(&i.identifier.as_str()))
    {
        app.world_mut().spawn(inst.clone());
    }
    app.update();
    let mut list: Vec<(Entity, RiftGate)> = {
        let world = app.world_mut();
        world
            .query::<(Entity, &RiftGate)>()
            .iter(world)
            .map(|(e, g)| (e, *g))
            .collect()
    };
    list.sort_by_key(|&(e, _)| e);
    let gates = list
        .iter()
        .map(|&(e, g)| {
            let partner = list
                .iter()
                .find(|&&(pe, p)| pe != e && p.link_id == g.link_id)
                .map(|&(_, p)| p)
                .expect("every Stage 4 gate has a partner");
            (g, partner)
        })
        .collect();
    let center_of = |ident: &str| -> Vec<Vec2> {
        instances
            .iter()
            .filter(|i| i.identifier == ident)
            .map(|i| {
                let (min, max) = ldtk_rect_to_bevy_min_max(i);
                (min + max) * 0.5
            })
            .collect()
    };
    let mut checkpoints_x: Vec<f32> = center_of("CheckpointBeacon").iter().map(|c| c.x).collect();
    checkpoints_x.sort_by(f32::total_cmp);
    let spawn = center_of("PlayerSpawn")[0];
    Stage4 {
        app,
        player,
        gates,
        lockdowns: encounter_spans(&instances),
        checkpoints_x,
        spawn,
    }
}

impl Stage4 {
    fn reset(&mut self, at: Vec2, era: WorldEraKind) {
        let (app, player) = (&mut self.app, self.player);
        app.world_mut().resource_mut::<WorldEra>().active = era;
        app.world_mut()
            .resource_mut::<Messages<MovementEvent>>()
            .clear();
        *app.world_mut()
            .get_mut::<PlayerRespawnState>(player)
            .unwrap() = PlayerRespawnState::default();
        app.world_mut().entity_mut(player).remove::<Hitstun>();
        place(app, player, at);
        *intent_mut(app, player) = PlayerIntent::default();
    }

    fn ko(&self) -> bool {
        self.app
            .world()
            .get::<PlayerRespawnState>(self.player)
            .unwrap()
            .active
    }

    fn body(&self) -> KinematicBody {
        body(&self.app, self.player)
    }

    /// Link ids of the gates Levy has been pulled into so far.
    fn entered_links(&self) -> Vec<u32> {
        rift_events(&self.app, MovementFxKind::RiftEnter)
            .iter()
            .filter_map(|ev| {
                self.gates
                    .iter()
                    .find(|(g, _)| g.center == ev.pos)
                    .map(|(g, _)| g.link_id)
            })
            .collect()
    }

    /// The gate (one that can send Levy somewhere) his collider at `pos` touches, if any.
    fn on_a_capturing_gate(&self, pos: Vec2) -> Option<RiftGate> {
        self.gates
            .iter()
            .find(|(g, p)| g.role(Some(p)).captures() && g.overlaps(pos, PLAYER_FOOT_HALF_EXTENTS))
            .map(|&(g, _)| g)
    }

    fn entries(&self) -> Vec<(RiftGate, RiftGate)> {
        self.gates
            .iter()
            .copied()
            .filter(|(g, p)| g.role(Some(p)).captures())
            .collect()
    }

    fn exits(&self) -> Vec<(RiftGate, RiftGate)> {
        self.gates
            .iter()
            .copied()
            .filter(|(g, p)| g.role(Some(p)) == RiftGateRole::Exit)
            .collect()
    }
}

/// Every Stage 4 pair is one-way: exactly one gate is the `exit_only` arrival ring, the other the
/// entry. Every trip leads east (onward), never back west like the rejoin-deck gate in the
/// playtest video, never skips a checkpoint, and an exit that fires Levy sideways fires him east,
/// away from its entry.
#[test]
fn test_stage4_every_pair_is_one_way_and_leads_onward() {
    let s = stage4_movement_app();
    let mut links: Vec<u32> = s.gates.iter().map(|(g, _)| g.link_id).collect();
    links.sort_unstable();
    links.dedup();
    assert_eq!(links.len(), 3, "the three Stage 4 pairs");
    for link in links {
        let pair: Vec<RiftGate> = s
            .gates
            .iter()
            .filter(|(g, _)| g.link_id == link)
            .map(|&(g, _)| g)
            .collect();
        let exits: Vec<&RiftGate> = pair.iter().filter(|g| g.exit_only).collect();
        assert_eq!(
            exits.len(),
            1,
            "link {link} needs exactly one exit_only arrival ring, has {}",
            exits.len()
        );
        let exit = *exits[0];
        let entry = *pair.iter().find(|g| !g.exit_only).unwrap();
        assert_eq!(entry.role(Some(&exit)), RiftGateRole::Entry);
        assert!(
            exit.center.x > entry.center.x + 40.0,
            "link {link}: the trip from {:?} to {:?} must lead east, not back west",
            entry.center,
            exit.center
        );
        if exit.exit_dir.x.abs() > 0.1 {
            assert!(
                exit.exit_dir.x > 0.0,
                "link {link}: the exit fires Levy back west toward its entry ({:?})",
                exit.exit_dir
            );
        }
        for &cp in &s.checkpoints_x {
            assert!(
                !(entry.center.x < cp && cp < exit.center.x),
                "link {link}: the trip {} -> {} skips the checkpoint at x = {cp}",
                entry.center.x,
                exit.center.x
            );
        }
    }
}

/// Walking, standing, falling or Plasma Blitzing through any Stage 4 arrival ring, in either era,
/// never sends Levy anywhere.
#[test]
fn test_stage4_exit_rings_never_teleport() {
    let mut s = stage4_movement_app();
    let exits = s.exits();
    assert_eq!(exits.len(), 3, "one arrival ring per pair");
    for era in [WorldEraKind::Era2085, WorldEraKind::Era1700] {
        for &(exit, _) in &exits {
            // Dropped into its middle, hands off.
            s.reset(exit.center, era);
            step_never_captured(&mut s.app, s.player, 60, "dropped into a Stage 4 exit ring");
            // Swept through it at Plasma Blitz speed, both ways.
            for dir in [1.0f32, -1.0] {
                let from = exit.center - Vec2::new(dir * 64.0, 0.0);
                s.reset(from, era);
                let player = s.player;
                {
                    let mut b = s.app.world_mut().get_mut::<KinematicBody>(player).unwrap();
                    b.velocity = Vec2::new(dir * 365.0, 0.0);
                    b.state = MovementState::Airborne;
                }
                hold(&mut s.app, player, Vec2::new(dir, 0.0));
                let past = exit.radius + PLAYER_FOOT_HALF_EXTENTS.x + 8.0;
                for _ in 0..40 {
                    if (s.body().position.x - exit.center.x) * dir > past {
                        break;
                    }
                    step_never_captured(&mut s.app, player, 1, "swept through a Stage 4 exit ring");
                }
                assert!(
                    (s.body().position.x - exit.center.x) * dir > past,
                    "{era:?}: swept past the ring at {:?} (at {:?})",
                    exit.center,
                    s.body().position
                );
            }
            assert!(
                rift_events(&s.app, MovementFxKind::RiftEnter).is_empty(),
                "{era:?}: the exit ring at {:?} sent Levy somewhere",
                exit.center
            );
        }
    }
}

/// The playtest video: just past a checkpoint Levy jump-dashed east along the rejoin deck, clipped
/// the gate there and was fired back up to the relic spire. The same input now carries him on east.
#[test]
fn test_stage4_jump_dash_along_the_rejoin_deck_keeps_levy_going_east() {
    let mut s = stage4_movement_app();
    let cp3 = s.checkpoints_x[2];
    for era in [WorldEraKind::Era2085, WorldEraKind::Era1700] {
        for jump_at in [cp3 + 40.0, cp3 + 70.0, cp3 + 100.0] {
            s.reset(Vec2::new(cp3, 158.0), era);
            let player = s.player;
            s.app
                .world_mut()
                .get_mut::<KinematicBody>(player)
                .unwrap()
                .state = MovementState::Grounded;
            hold(&mut s.app, player, Vec2::X);
            let mut jumped = false;
            for _ in 0..150 {
                if !jumped && s.body().position.x >= jump_at {
                    jumped = true;
                    tap_jump(&mut s.app, player);
                    step_fixed_ticks(&mut s.app, 5);
                    side_b(&mut s.app, player, 1.0);
                    hold(&mut s.app, player, Vec2::X);
                }
                step_fixed_ticks(&mut s.app, 1);
            }
            let b = s.body();
            assert!(
                rift_events(&s.app, MovementFxKind::RiftEnter).is_empty(),
                "{era:?}: a jump-dash from x = {jump_at} along the rejoin deck went through a gate \
                 and came out at {:?}",
                b.position
            );
            assert!(
                b.position.x > jump_at + 150.0,
                "{era:?}: kept going east (at {:?})",
                b.position
            );
        }
    }
}

/// Risk (a): holding left from the spawn walks Levy into pair 1's street gate, which fires him up
/// into the Cores cache. Holding left the whole way (with or without a double jump at the top of
/// that flight) must leave him in the cache, not drop him back into the street gate for another
/// trip, forever.
#[test]
fn test_holding_left_after_pair_1_does_not_loop() {
    let mut s = stage4_movement_app();
    for era in [WorldEraKind::Era2085, WorldEraKind::Era1700] {
        for double_jump in [false, true] {
            let spawn = s.spawn;
            s.reset(spawn, era);
            let player = s.player;
            hold(&mut s.app, player, Vec2::NEG_X);
            let mut jumped = false;
            for _ in 0..600 {
                let b = s.body();
                let out = !rift_events(&s.app, MovementFxKind::RiftExit).is_empty();
                if double_jump && out && !jumped && b.velocity.y <= 0.0 {
                    jumped = true;
                    tap_jump(&mut s.app, player);
                    continue;
                }
                step_fixed_ticks(&mut s.app, 1);
                assert!(
                    !s.ko(),
                    "{era:?}: KO'd at {:?} holding left",
                    s.body().position
                );
            }
            let enters = rift_events(&s.app, MovementFxKind::RiftEnter);
            let b = s.body();
            assert_eq!(
                enters.len(),
                1,
                "{era:?}, double jump {double_jump}: holding left looped through pair 1 {} times, \
                 ending at {:?}",
                enters.len(),
                b.position
            );
            assert_eq!(
                b.state,
                MovementState::Grounded,
                "{era:?}: standing at {:?}",
                b.position
            );
            assert!(
                s.on_a_capturing_gate(b.position).is_none(),
                "{era:?}: ended up standing in a gate at {:?}",
                b.position
            );
        }
    }
}

/// Input scripts tried from a landing spot to show Levy can move on from it.
#[derive(Debug, Clone, Copy)]
enum Escape {
    Walk(f32),
    /// Walk, jumping and double-jumping every 24 ticks.
    Hop(f32),
    /// Drop through a one-way platform, then walk.
    Drop(f32),
}

/// Whether some simple input script gets Levy at least 160 px from where he stands (or into
/// another pair's entry) within 4 s, without a KO or another trip through `link`.
fn can_move_on(s: &mut Stage4, from: &KinematicBody, link: u32, era: WorldEraKind) -> bool {
    let scripts = [
        Escape::Walk(1.0),
        Escape::Walk(-1.0),
        Escape::Hop(1.0),
        Escape::Hop(-1.0),
        Escape::Drop(1.0),
        Escape::Drop(-1.0),
    ];
    for script in scripts {
        s.reset(from.position, era);
        let player = s.player;
        *s.app.world_mut().get_mut::<KinematicBody>(player).unwrap() = from.clone();
        for t in 0..240usize {
            let (dir, jump, down) = match script {
                Escape::Walk(d) => (d, false, false),
                Escape::Hop(d) => (d, t % 24 == 0 || t % 24 == 12, false),
                Escape::Drop(d) => (if t < 14 { 0.0 } else { d }, false, t < 14),
            };
            {
                let mut i = intent_mut(&mut s.app, player);
                i.move_axis = Vec2::new(dir, if down { -1.0 } else { 0.0 });
                i.jump_just_pressed = jump;
                i.jump_held = jump;
            }
            step_fixed_ticks(&mut s.app, 1);
            if s.ko() {
                break;
            }
            let links = s.entered_links();
            if links.contains(&link) {
                break;
            }
            if !links.is_empty() || s.body().position.distance(from.position) >= 160.0 {
                return true;
            }
        }
    }
    false
}

/// Every trip through every Stage 4 entry, in both eras, hands off or steering either way, with
/// or without a double jump at the top of the flight (risk b):
/// - lands on solid ground, with no KO, on the same side of every lockdown, after exactly one
///   pass (never back into a gate);
/// - lands somewhere Levy can walk, jump or drop away from (no softlock);
/// - hands off, lands no further east than the next checkpoint, so none is skipped.
///
/// Holding a direction the whole way for six seconds after coming out never loops him back
/// through the same pair.
#[test]
fn test_stage4_exits_land_where_levy_can_move_on() {
    let mut s = stage4_movement_app();
    let entries = s.entries();
    assert_eq!(entries.len(), 3, "one entry per pair");
    let mut failures = Vec::new();
    for era in [WorldEraKind::Era2085, WorldEraKind::Era1700] {
        for &(entry, exit) in &entries {
            for steer in [0.0f32, -1.0, 1.0] {
                for double_jump in [false, true] {
                    let trip = format!(
                        "{era:?}: link {} from {:?} out of {:?}, steering {steer}, double jump \
                         {double_jump}",
                        entry.link_id, entry.center, exit.center
                    );
                    s.reset(entry.center, era);
                    let player = s.player;
                    let mut steering = true;
                    let mut jumped = false;
                    let mut grounded_for = 0;
                    let mut landed = None;
                    let mut ko_at = None;
                    for _ in 0..900 {
                        let b = s.body();
                        let out = !rift_events(&s.app, MovementFxKind::RiftExit).is_empty();
                        if out && b.state == MovementState::Grounded {
                            steering = false;
                        }
                        let axis = if steering && out { steer } else { 0.0 };
                        hold(&mut s.app, player, Vec2::new(axis, 0.0));
                        if double_jump && out && !jumped && b.velocity.y <= 0.0 && steering {
                            jumped = true;
                            tap_jump(&mut s.app, player);
                            continue;
                        }
                        let before = b.position;
                        step_fixed_ticks(&mut s.app, 1);
                        if s.ko() {
                            ko_at = Some(before);
                            break;
                        }
                        let b = s.body();
                        if out && b.state == MovementState::Grounded && b.rift_transit.is_none() {
                            grounded_for += 1;
                            if grounded_for >= 20 {
                                landed = Some(b);
                                break;
                            }
                        } else {
                            grounded_for = 0;
                        }
                    }
                    let enters = rift_events(&s.app, MovementFxKind::RiftEnter).len();
                    if let Some(at) = ko_at {
                        failures.push(format!("{trip}: KO'd at {at:?} after {enters} trip(s)"));
                        continue;
                    }
                    let Some(landed) = landed else {
                        failures.push(format!(
                            "{trip}: never landed (at {:?})",
                            s.body().position
                        ));
                        continue;
                    };
                    let at = landed.position;
                    if enters != 1 {
                        failures.push(format!("{trip}: {enters} trips before landing at {at:?}"));
                    }
                    if let Some(g) = s.on_a_capturing_gate(at) {
                        failures.push(format!(
                            "{trip}: landed at {at:?} on the gate at {:?}",
                            g.center
                        ));
                    }
                    if at.y <= -40.0 {
                        failures.push(format!("{trip}: landed at {at:?}, below every floor"));
                    }
                    if !same_side_of_every_lockdown(
                        &s.lockdowns,
                        &[entry.center.x, exit.center.x, at.x],
                    ) {
                        failures.push(format!("{trip}: landed at {at:?}, past a lockdown arena"));
                    }
                    if steer == 0.0
                        && !double_jump
                        && let Some(&cp) = s
                            .checkpoints_x
                            .iter()
                            .find(|&&cp| cp > entry.center.x && at.x > cp + 10.0)
                    {
                        failures.push(format!(
                            "{trip}: landed at {at:?}, past the checkpoint at x = {cp}"
                        ));
                    }
                    if !can_move_on(&mut s, &landed, entry.link_id, era) {
                        failures.push(format!("{trip}: stuck at {at:?}, no way on from there"));
                    }
                }
            }

            // Hold a direction the whole way for six seconds after coming out. (Walking on into
            // one of the stage's own pits ends the run; it is not a loop.)
            for steer in [-1.0f32, 1.0] {
                s.reset(entry.center, era);
                let player = s.player;
                for _ in 0..(RIFT_TRANSIT_SECS / TICK) as usize + 360 {
                    let out = !rift_events(&s.app, MovementFxKind::RiftExit).is_empty();
                    hold(
                        &mut s.app,
                        player,
                        Vec2::new(if out { steer } else { 0.0 }, 0.0),
                    );
                    step_fixed_ticks(&mut s.app, 1);
                    if s.ko() {
                        break;
                    }
                }
                let same = s
                    .entered_links()
                    .iter()
                    .filter(|&&l| l == entry.link_id)
                    .count();
                if same != 1 {
                    failures.push(format!(
                        "{era:?}: link {} holding {steer} for 6 s went through it {same} times \
                         (ended at {:?})",
                        entry.link_id,
                        s.body().position
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "unsafe Stage 4 rift trips:\n{}",
        failures.join("\n")
    );
}
