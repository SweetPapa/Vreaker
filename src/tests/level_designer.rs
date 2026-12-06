//! Headless tests for the level-designer hooks in `src/level`: designer-authored encounter
//! waves and the `VB_LEVEL_OVERRIDE` playtest path.

use bevy::prelude::*;

use crate::enemies::EnemyArchetype;
use crate::level::{parse_encounter_waves, stage_ldtk_path};
use crate::state::StageId;

#[test]
fn test_designer_encounter_waves_parse() {
    let waves = parse_encounter_waves("light@120,24; mage@400,90 | heavy@260,24").unwrap();
    assert_eq!(waves.len(), 2);
    assert_eq!(
        waves[0],
        vec![
            (EnemyArchetype::LightStriker, Vec2::new(120.0, 24.0)),
            (EnemyArchetype::ArcaneZoner, Vec2::new(400.0, 90.0)),
        ]
    );
    assert_eq!(
        waves[1],
        vec![(EnemyArchetype::HeavyBrawler, Vec2::new(260.0, 24.0))]
    );

    assert!(parse_encounter_waves("").is_none(), "empty means use the preset");
    assert!(parse_encounter_waves("light@abc,2").is_none(), "bad numbers are rejected");
    assert!(parse_encounter_waves("light 120,24").is_none(), "a spawn needs '@'");
    assert!(parse_encounter_waves("light@1,2||heavy@3,4").is_none(), "no empty waves");
}

#[test]
fn test_level_override_replaces_only_the_target_stage() {
    let custom = Some("levels/designed/test.ldtk");
    assert_eq!(
        stage_ldtk_path(StageId::Stage1Foundry, custom, None),
        "levels/designed/test.ldtk",
        "the override defaults to Stage 1"
    );
    assert_eq!(
        stage_ldtk_path(StageId::Stage2Cryo, custom, None),
        StageId::Stage2Cryo.ldtk_asset_path()
    );
    assert_eq!(
        stage_ldtk_path(StageId::Stage2Cryo, custom, Some("2")),
        "levels/designed/test.ldtk"
    );
    assert_eq!(
        stage_ldtk_path(StageId::Stage1Foundry, None, Some("1")),
        StageId::Stage1Foundry.ldtk_asset_path()
    );
    assert_eq!(
        stage_ldtk_path(StageId::Stage1Foundry, Some("  "), None),
        StageId::Stage1Foundry.ldtk_asset_path(),
        "a blank override is ignored"
    );
}

/// Every level compiled by `tools/level_designer` must parse as LDtk and hydrate through the
/// game's own loader into a stage that can start and end: the spawn stands on ground, everything
/// sits inside the blast zone, checkpoints stand on floors, and exactly one boss lockdown ends it
/// with every wave spawning inside its arena.
#[test]
fn test_every_designed_level_hydrates_into_a_playable_stage() {
    use bevy_ecs_ldtk::EntityInstance;
    use bevy_ecs_ldtk::ldtk::LdtkJson;

    use crate::enemies::{ArenaScore, BlastZone, LockdownEncounter};
    use crate::physics::{CheckpointBeacon, SolidRect};
    use crate::player::PlayerSpawnPoint;

    let dir = std::path::Path::new("assets/levels/designed");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .expect("assets/levels/designed must exist (run tools/level_designer/vbl.py build)")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ldtk"))
        .collect();
    paths.sort();
    assert!(
        paths.iter().any(|p| p.ends_with("prologue.ldtk")),
        "the Prologue must be compiled into assets/levels/designed"
    );

    for path in paths {
        let name = path.display().to_string();
        let raw = std::fs::read_to_string(&path).unwrap();
        let project: LdtkJson =
            serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: not valid LDtk JSON: {e}"));
        let instances: Vec<EntityInstance> = project.levels[0]
            .layer_instances
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: level has no layers"))[0]
            .entity_instances
            .clone();

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::level::add_ldtk_hydration_for_tests(&mut app);
        for inst in instances {
            app.world_mut().spawn(inst);
        }
        app.update();
        let world = app.world_mut();

        let spawn = world.resource::<PlayerSpawnPoint>().0;
        let solids: Vec<SolidRect> = world.query::<&SolidRect>().iter(world).copied().collect();
        let stands_on_solid = |p: Vec2, max_gap: f32| {
            solids.iter().any(|s| {
                let top = s.center.y + s.half_extents.y;
                (p.x - s.center.x).abs() <= s.half_extents.x && p.y >= top && p.y - top <= max_gap
            })
        };
        assert!(
            stands_on_solid(spawn - Vec2::new(0.0, 18.0), 4.0),
            "{name}: the player spawn {spawn:?} must stand on a solid"
        );

        let zones: Vec<BlastZone> = world.query::<&BlastZone>().iter(world).copied().collect();
        assert_eq!(zones.len(), 1, "{name}: exactly one blast zone");
        let zone = zones[0];
        let inside = |p: Vec2| p.cmpge(zone.min).all() && p.cmple(zone.max).all();
        assert!(inside(spawn), "{name}: the spawn must be inside the blast zone");
        for s in &solids {
            assert!(
                inside(s.center),
                "{name}: solid at {:?} lies outside the blast zone",
                s.center
            );
        }

        let checkpoints: Vec<CheckpointBeacon> =
            world.query::<&CheckpointBeacon>().iter(world).copied().collect();
        assert!(!checkpoints.is_empty(), "{name}: needs at least one checkpoint");
        for cp in &checkpoints {
            assert!(
                stands_on_solid(cp.pos, 1.0),
                "{name}: checkpoint {} at {:?} must stand on a floor",
                cp.id,
                cp.pos
            );
            assert!(inside(cp.pos), "{name}: checkpoint {} outside the blast zone", cp.id);
        }

        let encounters: Vec<LockdownEncounter> = world
            .query::<&LockdownEncounter>()
            .iter(world)
            .cloned()
            .collect();
        assert_eq!(
            encounters.iter().filter(|e| e.is_boss).count(),
            1,
            "{name}: exactly one boss lockdown, whose clear ends the stage"
        );
        for enc in &encounters {
            assert!(!enc.waves.is_empty(), "{name}: encounter {} has no waves", enc.id);
            assert!(
                enc.trigger_x > enc.min_x && enc.trigger_x < enc.max_x,
                "{name}: encounter {} trigger must be inside its arena",
                enc.id
            );
            for (w, wave) in enc.waves.iter().enumerate() {
                assert!(!wave.is_empty(), "{name}: encounter {} wave {} is empty", enc.id, w + 1);
                for (_, pos) in wave {
                    assert!(
                        pos.x > enc.min_x && pos.x < enc.max_x && pos.y > enc.floor_y,
                        "{name}: encounter {} wave {} spawn {pos:?} is outside the arena",
                        enc.id,
                        w + 1
                    );
                }
            }
        }

        let score = world.resource::<ArenaScore>();
        assert!(score.cores_total > 0, "{name}: no energy cores to collect");
    }
}
