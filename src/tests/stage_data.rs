//! Data-driven stages (PRODUCTION_PLAN P2). Zones and acts come from `assets/stages/stages.ron`
//! instead of per-stage `match` arms in state, story, enemies, level and UI code. These tests
//! hold the data to the campaign, keep the values the hand-built levels were tuned with, and
//! check the results screen it drives.

use bevy::prelude::*;

use crate::stage_def::{STAGES_RON, ZONES, parse_stage_defs};
use crate::state::{AppState, CAMPAIGN_ORDER, CampaignState, StageId};
use crate::story::{StoryBeat, stage_relic_index_for_x};

#[test]
fn test_stage_data_parses_and_lists_the_campaign() {
    let zones = parse_stage_defs(STAGES_RON).expect("assets/stages/stages.ron parses");
    assert_eq!(zones.len(), CAMPAIGN_ORDER.len());
    for stage in CAMPAIGN_ORDER {
        assert_eq!(zones.iter().filter(|z| z.id == stage).count(), 1, "{stage:?} listed once");
    }

    let mut slots: Vec<usize> = zones.iter().map(|z| z.save_slot).collect();
    slots.sort_unstable();
    assert_eq!(slots, vec![0, 1, 2, 3, 4], "save slots are the save file's five per-stage slots");
    assert_eq!(StageId::Stage1Foundry.index(), 0, "existing saves keep their slots");
    assert_eq!(StageId::Prologue.index(), 4);

    let mut act_ids = std::collections::BTreeSet::new();
    for zone in ZONES.iter() {
        for act in &zone.acts {
            assert!(act_ids.insert(act.id.clone()), "act id {} is a save key: unique", act.id);
            assert!(
                std::path::Path::new("assets").join(&act.ldtk_path).exists(),
                "{}: {} is missing",
                act.id,
                act.ldtk_path
            );
            if act.designed {
                assert!(
                    act.checkpoints.is_empty()
                        && act.relic_splits.is_none()
                        && act.sanctum.is_none()
                        && act.final_heal_x.is_none(),
                    "{}: designed levels place their own checkpoints, keepsakes and heals",
                    act.id
                );
            }
        }
        if let Some(next) = zone.next_stage {
            assert!(CAMPAIGN_ORDER.contains(&next));
        }
    }
    let enders: Vec<StageId> = ZONES.iter().filter(|z| z.ends_campaign).map(|z| z.id).collect();
    assert_eq!(enders, vec![StageId::Stage4AegisPrime], "only Aegis Prime plays the ending");
}

#[test]
fn test_every_story_beat_plays_in_exactly_one_act() {
    for beat in StoryBeat::ALL {
        let homes: Vec<&str> = ZONES
            .iter()
            .flat_map(|z| z.acts.iter())
            .filter(|a| a.dispatches.contains(&beat))
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(homes.len(), 1, "{beat:?} is in the Dispatch Log of {homes:?}");
    }
}

/// The hand-built levels were tuned with these numbers when they lived in `match` arms.
#[test]
fn test_stage_data_keeps_the_hand_built_levels_tuning() {
    // The Foundry's hand-built Citadel (8 checkpoints, sanctum at x = 8605, heal at 8100,
    // keepsake splits at 2000 / 5000) was replaced by the designed `foundry_act2`, which places
    // all of that in the level, so none of its tables may linger in the data.
    let citadel = StageId::Stage1Foundry.final_act();
    assert!(citadel.designed);
    assert!(citadel.checkpoints.is_empty());
    assert_eq!(citadel.sanctum, None);
    assert_eq!(citadel.final_heal_x, None);
    assert_eq!(citadel.relic_splits, None);
    assert_eq!(citadel.lockdown_beat, StoryBeat::BossVulcanusIntro);
    for x in [1999.0, 2000.0, 5000.0] {
        assert_eq!(
            stage_relic_index_for_x(StageId::Stage1Foundry, x),
            0,
            "no splits at {x}"
        );
    }

    let cryo = StageId::Stage2Cryo.final_act();
    assert_eq!(cryo.checkpoints.len(), 9);
    assert!(cryo.checkpoints[2].2 && cryo.checkpoints[3].2, "the snowmobile checkpoints");
    assert_eq!(cryo.sanctum, Some((19160.0, StoryBeat::BossBorealisIntro)));
    assert_eq!(StageId::Stage2Cryo.meta().gate_ring_rgb, [0.45, 3.8, 5.6]);

    assert_eq!(StageId::Stage3OrbitalSpire.final_act().checkpoints.len(), 6);
    let aegis = StageId::Stage4AegisPrime.final_act();
    assert_eq!(aegis.checkpoints.len(), 5);
    assert_eq!(aegis.victory_delay, 1.65, "the finale lingers a little longer");
    assert_eq!(StageId::Stage3OrbitalSpire.final_act().victory_delay, 1.15);
    assert_eq!(StageId::Prologue.art_stage(), StageId::Stage1Foundry);
    assert_eq!(StageId::Stage2Cryo.art_stage(), StageId::Stage2Cryo);
    assert_eq!(StageId::Prologue.final_act().relic_names, ["DAUGHTER'S BLUE HAIR RIBBON", "", ""]);
    assert_eq!(StageId::Prologue.final_act().keepsake_count(), 1);
}

#[test]
fn test_bad_stage_data_is_rejected_with_a_reason() {
    assert!(parse_stage_defs("not ron").is_err());
    let no_acts = STAGES_RON.replacen("acts: [", "acts: [], unused_acts: [", 1);
    assert!(parse_stage_defs(&no_acts).is_err());
}

fn results_screen_texts(act: usize) -> Vec<String> {
    use bevy::asset::AssetPlugin;
    use bevy::input::InputPlugin;
    use bevy::state::app::StatesPlugin;

    use crate::CoreLogicPlugin;
    use crate::audio::GameAudioPlugin;
    use crate::ui::GameUiPlugin;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        StatesPlugin,
        InputPlugin,
        CoreLogicPlugin,
        GameAudioPlugin,
        GameUiPlugin,
    ));
    app.init_asset::<Image>()
        .init_asset::<AudioSource>()
        .add_message::<bevy::window::WindowResized>();
    app.finish();
    app.cleanup();
    app.update();
    app.world_mut()
        .resource_mut::<CampaignState>()
        .select_stage_act(StageId::Stage1Foundry, act);
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Victory);
    app.update();
    app.update();
    let world = app.world_mut();
    world.query::<&Text>().iter(world).map(|t| t.0.clone()).collect()
}

#[test]
fn test_results_screen_after_an_act_continues_and_after_a_zone_moves_on() {
    let act1 = results_screen_texts(0);
    let has = |texts: &[String], needle: &str| texts.iter().any(|t| t.contains(needle));
    assert!(has(&act1, "ACT 1 CLEAR!"), "{act1:#?}");
    assert!(has(&act1, "SLAG FOREMAN DOWN"), "{act1:#?}");
    assert!(has(&act1, "CONTINUE: ACT 2: THE FOUNDRY CITADEL"), "{act1:#?}");
    assert!(has(&act1, "REPLAY ACT 1: THE SMELTER WARRENS"), "{act1:#?}");
    assert!(!has(&act1, "FORGE DIAMOND UNLOCKED"), "no Diamond for an act");
    assert!(has(&act1, "Warrens are behind me"), "Act 1's own epilogue: {act1:#?}");

    let citadel = results_screen_texts(1);
    assert!(has(&citadel, "STAGE 1 CLEAR!"), "{citadel:#?}");
    assert!(has(&citadel, "FORGE DIAMOND UNLOCKED"), "{citadel:#?}");
    assert!(has(&citadel, "NEXT STAGE: CRYO CONDUIT"), "{citadel:#?}");
    assert!(has(&citadel, "REPLAY STAGE 1 (WITH FORGE DIAMOND!)"), "{citadel:#?}");
    assert!(!has(&citadel, "CONTINUE:"));
}
