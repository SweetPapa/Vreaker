//! Zones with two acts (PRODUCTION_PLAN P3). The Foundry now opens with Act 1, the designed
//! smelter warrens (`levels/foundry_act1.toml`) that end at the Slag Foreman's lockdown, and
//! continues into Act 2, the designed Citadel core climb to Vulcanus (`levels/foundry_act2.toml`,
//! which replaced the recycled hand-built Citadel). An act clear shows its own results and saves
//! its own keepsakes; only the last act clears the zone and awards its Diamond.

use bevy::prelude::*;

use super::{physics_test_app, step_fixed_ticks};
use crate::enemies::{
    EncounterPhase, EncounterStatus, EnemyArchetype, EnemyFighter, LockdownEncounter,
    PlayerCheckpoint,
};
use crate::level::{StageDynamicSpawns, act_ldtk_path, stage_ldtk_path};
use crate::physics::{CollectibleItem, CollectibleKind, KinematicBody, MovementState, SolidRect};
use crate::state::{
    ActRecord, AppState, CampaignSaveData, CampaignState, FOUNDRY_ACTS, GameStateCommand, StageId,
    parse_campaign_save,
};
use crate::story::{
    StoryBeat, StoryCommsState, backfill_heard_dispatches, relic_slot_by_order,
    zone_keepsake_counts,
};
use crate::ui::dispatch_log::{RowKind, build_dispatch_page};

fn app_state(app: &App) -> AppState {
    *app.world().resource::<State<AppState>>().get()
}

/// A headless game playing act `act` of the Foundry, Levy standing at `at`.
fn foundry_act_app(act: usize, at: Vec2) -> (App, Entity) {
    stage_act_app(StageId::Stage1Foundry, act, at)
}

/// A headless game playing act `act` of `stage`, Levy standing at `at`.
fn stage_act_app(stage: StageId, act: usize, at: Vec2) -> (App, Entity) {
    let (mut app, player) = physics_test_app(at);
    app.world_mut()
        .write_message(GameStateCommand::SelectStageActAndPlay(stage, act));
    app.update();
    app.world_mut()
        .entity_mut(player)
        .insert(KinematicBody::at(at));
    (app, player)
}

#[test]
fn test_the_foundry_plays_two_acts_and_ends_in_the_citadel() {
    let acts = StageId::Stage1Foundry.acts();
    assert_eq!(acts.len(), 2);
    assert_eq!(acts[0].id, "foundry_act1");
    assert!(acts[0].designed);
    assert_eq!(acts[0].boss_title, "SLAG FOREMAN");
    assert!(
        std::path::Path::new("assets").join(acts[0].ldtk_path).exists(),
        "Act 1 must be compiled: python3 tools/level_designer/vbl.py build levels/foundry_act1.toml"
    );
    // The zone's last act is the level every stage-level path names. Act 2 is designed too
    // now: the Citadel core climb replaced the recycled hand-built Citadel.
    assert_eq!(acts[1].ldtk_path, StageId::Stage1Foundry.ldtk_asset_path());
    assert_eq!(acts[1].id, "foundry_act2");
    assert!(acts[1].designed);
    assert_eq!(acts[1].boss_title, "IRON TITAN: VULCANUS");
    assert!(
        std::path::Path::new("assets")
            .join(acts[1].ldtk_path)
            .exists(),
        "Act 2 must be compiled: python3 tools/level_designer/vbl.py build levels/foundry_act2.toml"
    );

    let mut ids = Vec::new();
    for stage in crate::state::CAMPAIGN_ORDER {
        let last = stage.acts().last().unwrap();
        assert_eq!(last.ldtk_path, stage.ldtk_asset_path(), "{stage:?}");
        assert_eq!(last.spawn, stage.default_spawn(), "{stage:?}");
        ids.extend(stage.acts().iter().map(|a| a.id));
    }
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "act ids are save keys and must be unique");
}

#[test]
fn test_menus_start_a_zone_at_act_one_and_the_default_is_its_original_level() {
    // Code and saves that know nothing of acts keep meaning the zone's last act (the Citadel,
    // a designed level since it was rebuilt).
    let campaign = CampaignState::default();
    assert_eq!(campaign.active_stage, StageId::Stage1Foundry);
    assert_eq!(campaign.active_act(), 1);
    assert!(campaign.is_final_act());
    assert!(campaign.playing_designed_level());
    assert_eq!(campaign.active_default_spawn(), FOUNDRY_ACTS[1].spawn);

    let mut campaign = CampaignState::default();
    campaign.select_stage(StageId::Stage1Foundry);
    assert_eq!(campaign.active_act(), 0, "choosing the Foundry starts at Act 1");
    assert!(!campaign.is_final_act());
    assert!(campaign.playing_designed_level());
    assert_eq!(campaign.active_default_spawn(), FOUNDRY_ACTS[0].spawn);
    assert!(campaign.advance_act());
    assert_eq!(campaign.active_act(), 1);
    assert!(!campaign.advance_act(), "there is no Act 3");
    assert_eq!(campaign.active_act(), 1);

    campaign.select_stage(StageId::Stage2Cryo);
    assert_eq!(campaign.active_act(), 0);
    assert!(campaign.is_final_act(), "a one-act zone's first act is its last");
    campaign.select_stage_act(StageId::Stage1Foundry, 9);
    assert_eq!(campaign.active_act(), 1, "act numbers clamp to the zone");
}

#[test]
fn test_level_override_replaces_a_zones_first_act() {
    let custom = Some("levels/designed/test.ldtk");
    let foundry = StageId::Stage1Foundry;
    assert_eq!(act_ldtk_path(foundry, 0, custom, None), "levels/designed/test.ldtk");
    assert_eq!(act_ldtk_path(foundry, 1, custom, None), foundry.ldtk_asset_path());
    assert_eq!(act_ldtk_path(foundry, 0, None, None), FOUNDRY_ACTS[0].ldtk_path);
    assert_eq!(act_ldtk_path(foundry, 1, None, None), FOUNDRY_ACTS[1].ldtk_path);
    assert_eq!(
        act_ldtk_path(StageId::Stage2Cryo, 0, custom, Some("2")),
        stage_ldtk_path(StageId::Stage2Cryo, custom, Some("2"))
    );
}

#[test]
fn test_act_one_spawn_matches_its_compiled_player_spawn() {
    use bevy_ecs_ldtk::EntityInstance;
    use bevy_ecs_ldtk::ldtk::LdtkJson;

    use crate::player::PlayerSpawnPoint;

    let path = format!("assets/{}", FOUNDRY_ACTS[0].ldtk_path);
    let raw = std::fs::read_to_string(&path).unwrap();
    let project: LdtkJson = serde_json::from_str(&raw).unwrap();
    let instances: Vec<EntityInstance> = project.levels[0].layer_instances.as_ref().unwrap()[0]
        .entity_instances
        .clone();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    crate::level::add_ldtk_hydration_for_tests(&mut app);
    for inst in instances {
        app.world_mut().spawn(inst);
    }
    app.update();
    let spawn = app.world().resource::<PlayerSpawnPoint>().0;
    assert!(
        spawn.distance(FOUNDRY_ACTS[0].spawn) <= 16.0,
        "FOUNDRY_ACTS[0].spawn {:?} must match the compiled PlayerSpawn {spawn:?}",
        FOUNDRY_ACTS[0].spawn
    );
}

/// A hand-built level's x-position checkpoint table must not fire inside a designed act, whose
/// checkpoints are real beacons at different places. (Both Foundry acts are designed now, so
/// Cryo stands in as the hand-built level whose table must still work.)
#[test]
fn test_designed_acts_ignore_the_citadels_checkpoint_table() {
    let standing_at = Vec2::new(700.0, 40.0);
    let floor = |app: &mut App| {
        app.world_mut().spawn(SolidRect::from_min_max(
            Vec2::new(500.0, -40.0),
            Vec2::new(900.0, 20.0),
        ));
    };

    let (mut act1, _) = foundry_act_app(0, standing_at);
    floor(&mut act1);
    let before = act1.world().resource::<PlayerCheckpoint>().0;
    step_fixed_ticks(&mut act1, 20);
    assert_eq!(
        act1.world().resource::<PlayerCheckpoint>().0,
        before,
        "no Citadel checkpoint inside the warrens"
    );

    let (mut act2, _) = foundry_act_app(1, standing_at);
    floor(&mut act2);
    let before = act2.world().resource::<PlayerCheckpoint>().0;
    step_fixed_ticks(&mut act2, 20);
    assert_eq!(
        act2.world().resource::<PlayerCheckpoint>().0,
        before,
        "the rebuilt Citadel places beacons, not a table"
    );

    let past_cryo_first = Vec2::new(1300.0, 40.0);
    let (mut cryo, player) = stage_act_app(StageId::Stage2Cryo, 0, past_cryo_first);
    cryo.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(1100.0, -40.0),
        Vec2::new(1500.0, 20.0),
    ));
    step_fixed_ticks(&mut cryo, 20);
    assert_eq!(
        cryo.world().get::<KinematicBody>(player).unwrap().state,
        MovementState::Grounded
    );
    assert_eq!(
        cryo.world().resource::<PlayerCheckpoint>().0,
        Vec2::new(1205.0, 68.0),
        "a hand-built level keeps its table"
    );
}

#[test]
fn test_designed_keepsakes_number_left_to_right() {
    let xs = [300.0, 2400.0, 5100.0];
    assert_eq!(relic_slot_by_order(xs, 300.0), 0);
    assert_eq!(relic_slot_by_order(xs, 2400.0), 1);
    assert_eq!(relic_slot_by_order(xs, 5100.0), 2);
    assert_eq!(relic_slot_by_order([10.0, 20.0, 30.0, 40.0], 40.0), 2, "clamped to 3 slots");

    // Picking up the middle keepsake of Act 1 finds Sarah's letter, even after the first one
    // has been collected and despawned.
    let at = Vec2::new(2400.0, 60.0);
    let (mut app, _) = foundry_act_app(0, at);
    let mut spawns = StageDynamicSpawns::default();
    for x in xs {
        spawns
            .collectibles
            .push((CollectibleKind::SecretRelic, Vec2::new(x, 60.0)));
    }
    app.insert_resource(spawns);
    app.world_mut()
        .spawn(CollectibleItem::new(CollectibleKind::SecretRelic, at));
    step_fixed_ticks(&mut app, 2);

    let comms = app.world().resource::<StoryCommsState>();
    assert_eq!(comms.found_relics, [false, true, false]);
    assert!(comms.triggered.contains(&StoryBeat::Foundry1Relic2Letter));
    let banner = &app.world().resource::<EncounterStatus>().banner_text;
    assert!(banner.contains("SARAH'S FOLDED LETTER"), "{banner}");
}

/// Clearing the Slag Foreman's lockdown ends Act 1 with its own results: the act's record is
/// saved, the zone is not cleared and no Diamond is awarded. CONTINUE then loads Act 2.
#[test]
fn test_act_one_lockdown_opens_act_results_then_continue_loads_act_two() {
    let (mut app, player) = foundry_act_app(0, Vec2::new(820.0, 240.0));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(780.0, 196.0),
        Vec2::new(1500.0, 220.0),
    ));
    let enc = app
        .world_mut()
        .spawn(LockdownEncounter {
            id: 7,
            title: "SLAG FOREMAN".to_string(),
            is_boss: true,
            trigger_x: 920.0,
            min_x: 840.0,
            max_x: 1460.0,
            floor_y: 220.0,
            arena_center: Vec2::new(1150.0, 312.0),
            spawn_right_gate: false,
            waves: vec![vec![(EnemyArchetype::HeavyBrawler, Vec2::new(1240.0, 250.0))]],
            current_wave: 0,
            phase: EncounterPhase::Idle,
            active_enemies: Vec::new(),
            gate_entities: Vec::new(),
        })
        .id();

    app.world_mut()
        .get_mut::<KinematicBody>(player)
        .unwrap()
        .position = Vec2::new(960.0, 240.0);
    step_fixed_ticks(&mut app, 2);
    assert_eq!(app.world().get::<LockdownEncounter>(enc).unwrap().phase, EncounterPhase::Active);
    assert!(
        app.world()
            .resource::<StoryCommsState>()
            .triggered
            .contains(&StoryBeat::Foundry1Lockdown),
        "an act's lockdown plays its own line, not Vulcanus's"
    );
    assert!(
        !app.world()
            .resource::<StoryCommsState>()
            .triggered
            .contains(&StoryBeat::BossVulcanusIntro)
    );

    let crew: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<EnemyFighter>>()
        .iter(app.world())
        .collect();
    for e in crew {
        app.world_mut().entity_mut(e).despawn();
    }
    step_fixed_ticks(&mut app, 2);
    let banner = app.world().resource::<EncounterStatus>().banner_text.clone();
    assert!(banner.contains("SLAG FOREMAN DOWN") && banner.contains("ACT 1 CLEAR"), "{banner}");

    // The victory delay runs out: the act's results, not the zone's.
    step_fixed_ticks(&mut app, 90);
    app.update();
    assert_eq!(app_state(&app), AppState::Victory);
    {
        let campaign = app.world().resource::<CampaignState>();
        assert!(campaign.is_act_cleared("foundry_act1"));
        assert!(!campaign.stage1_cleared, "Act 1 does not clear the Foundry");
        assert!(campaign.stage_best_ranks[StageId::Stage1Foundry.index()].is_none());
        assert!(campaign.act_records["foundry_act1"].best_rank.is_some());
        assert_eq!(campaign.active_act(), 0, "still on Act 1 while its results show");
    }

    app.world_mut()
        .write_message(GameStateCommand::ContinueToNextAct);
    app.update();
    app.update();
    assert_eq!(app_state(&app), AppState::Playing);
    let campaign = app.world().resource::<CampaignState>();
    assert_eq!(campaign.active_act(), 1);
    assert!(campaign.is_final_act());
    let comms = app.world().resource::<StoryCommsState>();
    assert!(comms.triggered.contains(&StoryBeat::Stage1Intro), "Act 2 opens with the Citadel's intro");
    assert!(!comms.triggered.contains(&StoryBeat::Foundry1Lockdown), "story state resets per act");
    assert_eq!(comms.found_relics, [false; 3]);
}

#[test]
fn test_act_records_round_trip_and_old_saves_still_load() {
    let legacy = "(stage1_cleared: true, found_keepsakes: ((true, false, true), (false, false, false), (false, false, false), (false, false, false), (false, false, false)))";
    let save = parse_campaign_save(legacy).expect("a save from before acts still loads");
    assert!(save.act_records.is_empty());

    let mut data = CampaignSaveData {
        stage1_cleared: true,
        ..Default::default()
    };
    data.act_records.insert(
        "foundry_act1".to_string(),
        ActRecord {
            cleared: true,
            best_rank: Some("A".to_string()),
            keepsakes: [true, false, true],
        },
    );
    let text = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default()).unwrap();
    assert_eq!(parse_campaign_save(&text), Some(data));

    // A later act clear only ever improves the record.
    let mut campaign = CampaignState::default();
    campaign.record_act_clear("foundry_act1", "A", 300.0, [true, false, false]);
    campaign.record_act_clear("foundry_act1", "C", 200.0, [false, true, false]);
    let record = &campaign.act_records["foundry_act1"];
    assert_eq!(record.best_rank.as_deref(), Some("A"));
    assert_eq!(record.keepsakes, [true, true, false]);
    assert!((campaign.total_playtime_secs - 500.0).abs() < 1e-3);
}

#[test]
fn test_keepsakes_and_dispatches_span_both_acts() {
    let mut campaign = CampaignState {
        stage1_cleared: true,
        ..Default::default()
    };
    campaign.found_keepsakes[StageId::Stage1Foundry.index()] = [true, true, true];
    assert_eq!(zone_keepsake_counts(&campaign, StageId::Stage1Foundry), (3, 6));
    campaign.record_act_clear("foundry_act1", "B", 400.0, [false, true, false]);
    assert_eq!(zone_keepsake_counts(&campaign, StageId::Stage1Foundry), (4, 6));
    assert_eq!(zone_keepsake_counts(&campaign, StageId::Stage2Cryo).1, 3, "one-act zones unchanged");

    let page = build_dispatch_page(StageId::Stage1Foundry, &campaign);
    let keepsakes: Vec<_> = page
        .rows
        .iter()
        .filter(|r| matches!(r.kind, RowKind::Keepsake { .. }))
        .collect();
    assert_eq!(keepsakes.len(), 6);
    assert_eq!(keepsakes[0].kind, RowKind::Keepsake { found: false });
    assert!(keepsakes[0].text.contains("SMELTER WARRENS"), "{}", keepsakes[0].text);
    assert!(keepsakes[1].text.contains("SARAH'S FOLDED LETTER"), "{}", keepsakes[1].text);
    assert!(page.summary.contains("KEEPSAKES 4/6"), "{}", page.summary);
}

/// Saves from before the Dispatch Log are backfilled from their clears. An act added after
/// the save was made was never played on it, so none of its dispatches count as heard.
#[test]
fn test_backfill_never_marks_unplayed_act_dispatches_heard() {
    let mut campaign = CampaignState {
        stage1_cleared: true,
        ..Default::default()
    };
    backfill_heard_dispatches(&mut campaign);
    assert!(campaign.heard_dispatches.contains(&StoryBeat::Stage1Intro.id()));
    assert!(!campaign.heard_dispatches.contains(&StoryBeat::Foundry1Intro.id()));
    assert!(!campaign.heard_dispatches.contains(&StoryBeat::Foundry1Cleared.id()));

    let mut campaign = CampaignState {
        stage1_cleared: true,
        ..Default::default()
    };
    campaign.record_act_clear("foundry_act1", "B", 400.0, [true, false, false]);
    backfill_heard_dispatches(&mut campaign);
    assert!(campaign.heard_dispatches.contains(&StoryBeat::Foundry1Cleared.id()));
    assert!(campaign.heard_dispatches.contains(&StoryBeat::Foundry1Relic1Whistle.id()));
    assert!(!campaign.heard_dispatches.contains(&StoryBeat::Foundry1Relic2Letter.id()));
}

/// Act 1 runs past x = 8605, where the old Citadel's sanctum started Vulcanus's intro (which
/// also freezes combat). Found in an Act 1 capture: Vulcanus speaks only when his own lockdown
/// in Act 2 closes.
#[test]
fn test_vulcanus_intro_never_plays_inside_act_one() {
    let deep = Vec2::new(10_400.0, 60.0);
    let (mut act1, _) = foundry_act_app(0, deep);
    step_fixed_ticks(&mut act1, 4);
    let comms = act1.world().resource::<StoryCommsState>();
    assert!(!comms.triggered.contains(&StoryBeat::BossVulcanusIntro));
    assert!(!comms.is_boss_intro_active());

    let (mut act2, _) = foundry_act_app(1, deep);
    step_fixed_ticks(&mut act2, 4);
    assert!(
        !act2
            .world()
            .resource::<StoryCommsState>()
            .triggered
            .contains(&StoryBeat::BossVulcanusIntro),
        "no position table plays it in the rebuilt Citadel either"
    );

    // Vulcanus's lockdown closing behind Levy opens the fight. (The test app has no level
    // blast zone, so the arena sits below the fallback ceiling at y = 560.)
    let arena = Vec2::new(2940.0, 240.0);
    let (mut act2, _) = foundry_act_app(1, arena);
    // The act's briefing is long over by the time Levy reaches the throne.
    act2.world_mut()
        .resource_mut::<StoryCommsState>()
        .skip_all();
    act2.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(2800.0, 196.0),
        Vec2::new(3500.0, 220.0),
    ));
    act2.world_mut().spawn(LockdownEncounter {
        id: 4,
        title: "IRON TITAN: VULCANUS".to_string(),
        is_boss: true,
        trigger_x: 2900.0,
        min_x: 2820.0,
        max_x: 3460.0,
        floor_y: 220.0,
        arena_center: Vec2::new(3140.0, 312.0),
        spawn_right_gate: false,
        waves: vec![vec![(
            EnemyArchetype::FoundryBoss,
            Vec2::new(3300.0, 254.0),
        )]],
        current_wave: 0,
        phase: EncounterPhase::Idle,
        active_enemies: Vec::new(),
        gate_entities: Vec::new(),
    });
    step_fixed_ticks(&mut act2, 4);
    let comms = act2.world().resource::<StoryCommsState>();
    assert!(
        comms.triggered.contains(&StoryBeat::BossVulcanusIntro),
        "the boss lockdown opens the Vulcanus fight"
    );
    assert!(comms.is_boss_intro_active());
}
