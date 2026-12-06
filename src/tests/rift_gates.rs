//! Paired Rift Gates: the playtest note "it'd be cool if the portals like sucked you in and shot
//! you out through the other one". Gates sharing a link id pull Levy in, hold him for a moment,
//! and fire him out of the partner along that gate's exit direction. Enemies ignore them, and a
//! pair can never bounce Levy back and forth on its own.

use bevy::prelude::*;
use bevy_ecs_ldtk::EntityInstance;
use bevy_ecs_ldtk::ldtk::LdtkJson;
use bevy_ecs_ldtk::prelude::LdtkFields;

use super::{physics_test_app, step_fixed_ticks};
use crate::enemies::{EnemyArchetype, spawn_stage_enemy};
use crate::level::ldtk_rect_to_bevy_min_max;
use crate::physics::{
    KinematicBody, MovementEvent, MovementFxKind, MovementState, PLAYER_FOOT_HALF_EXTENTS,
    PlayerIntent, RIFT_REENTRY_COOLDOWN_SECS, RIFT_TRANSIT_SECS, RiftGate, SolidRect, WorldEra,
    WorldEraKind,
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
