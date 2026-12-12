//! Zone and act data, read from `assets/stages/stages.ron` (PRODUCTION_PLAN P2: data-driven
//! stages). The file is embedded at compile time, so it can never be missing at run time, and
//! `cargo test` checks that it parses and lists the campaign.
//!
//! [`crate::state::StageMeta`] and [`crate::state::ActMeta`] are built from these definitions;
//! gameplay, story and UI read stage data through them instead of per-stage `match` arms.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::state::{AspectDiamond, StageId};
use crate::story::StoryBeat;

/// The stage data compiled into the game.
pub const STAGES_RON: &str = include_str!("../assets/stages/stages.ron");

/// One zone of the campaign (a Diamond's stage) and its acts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ZoneDef {
    pub id: StageId,
    pub number: u8,
    /// Index into the save's per-stage fields.
    pub save_slot: usize,
    pub short_name: String,
    pub full_title: String,
    pub boss_title: String,
    pub reward_diamond: AspectDiamond,
    /// The zone whose art, lighting and backdrop this zone uses.
    pub art_stage: StageId,
    /// Optional animated/custom backdrop id under `assets/textures/backdrops/<id>/`.
    /// Falls back to the biome id for [`Self::art_stage`] when omitted.
    #[serde(default)]
    pub backdrop: Option<String>,
    pub gate_ring_rgb: (f32, f32, f32),
    pub clear_header: String,
    pub victory_subtitle: String,
    pub next_label: Option<String>,
    pub next_stage: Option<StageId>,
    pub replay_label: String,
    /// Clearing this zone plays the ending instead of the results screen.
    pub ends_campaign: bool,
    pub acts: Vec<ActDef>,
}

/// One playable level of a zone.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ActDef {
    pub id: String,
    pub number: u8,
    pub title: String,
    pub ldtk_path: String,
    pub boss_title: String,
    pub designed: bool,
    /// Optional per-act backdrop override under `assets/textures/backdrops/<id>/`.
    #[serde(default)]
    pub backdrop: Option<String>,
    pub spawn: (f32, f32),
    pub intro_beat: StoryBeat,
    /// Plays when the act's boss lockdown closes.
    pub lockdown_beat: StoryBeat,
    /// Plays when the act's boss lockdown is cleared.
    pub clear_beat: StoryBeat,
    pub clear_banner: String,
    /// Seconds between the last enemy falling and the results screen.
    pub victory_delay: f32,
    pub epilogue_all_keepsakes: String,
    pub epilogue_default: String,
    /// `(name, beat)` for each keepsake slot in order (at most 3).
    pub keepsakes: Vec<(String, StoryBeat)>,
    /// Hand-built levels: the x positions dividing keepsake slots 0|1 and 1|2.
    pub relic_splits: Option<(f32, f32)>,
    /// Hand-built levels: the x where the boss's sanctum starts, and the beat it plays.
    pub sanctum: Option<(f32, StoryBeat)>,
    /// Hand-built levels: heal canisters at or past this x fully repair Levy.
    pub final_heal_x: Option<f32>,
    /// Hand-built levels: `(threshold x, checkpoint, snowmobile)` fallback checkpoints.
    pub checkpoints: Vec<(f32, (f32, f32), bool)>,
    /// The act's beats in Dispatch Log order.
    pub dispatches: Vec<StoryBeat>,
}

/// Parses stage data; `Err` names what is wrong.
pub fn parse_stage_defs(text: &str) -> Result<Vec<ZoneDef>, String> {
    let zones: Vec<ZoneDef> = ron::from_str(text).map_err(|e| e.to_string())?;
    for zone in &zones {
        if zone.acts.is_empty() {
            return Err(format!("{:?} has no acts", zone.id));
        }
        for act in &zone.acts {
            if act.keepsakes.len() > 3 {
                return Err(format!("{}: at most 3 keepsakes", act.id));
            }
        }
    }
    Ok(zones)
}

/// Every zone, in the order of the data file.
pub static ZONES: LazyLock<Vec<ZoneDef>> = LazyLock::new(|| {
    // Embedded at compile time and checked by `cargo test`; a failure here is a build bug.
    parse_stage_defs(STAGES_RON).unwrap_or_else(|e| panic!("assets/stages/stages.ron: {e}"))
});

/// The definition of `stage`.
pub fn zone(stage: StageId) -> &'static ZoneDef {
    ZONES
        .iter()
        .find(|z| z.id == stage)
        .unwrap_or_else(|| panic!("assets/stages/stages.ron has no {stage:?}"))
}
