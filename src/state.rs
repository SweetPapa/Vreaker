//! Application state machine (`Title -> Playing -> Paused -> Victory`), multi-stage
//! campaign progression (`Stage 1: Iron Foundry` -> `Stage 2: Cryo Conduit`), and
//! unlocked Aspect Diamond powers (`Rift` -> `Forge` -> `Stasis`).
//!
//! Decoupled from rendering so state transitions can be tested deterministically
//! with `MinimalPlugins`.

use std::path::Path;
use std::sync::LazyLock;

use bevy::app::AppExit;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::story::StoryBeat;

/// Disk path where unlocked stages & Aspect Diamonds are saved between runs.
pub const CAMPAIGN_SAVE_PATH: &str = "assets/config/campaign_save.ron";

/// High-level application state governing menus, simulation, and overlays.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Title,
    Playing,
    Paused,
    Victory,
    GameOver,
    Ending,
}

/// Live progression state for the 4-beat illustrated True Ending epilogue (`AppState::Ending`).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct EndingState {
    /// Active epilogue beat (`0..=3`: 0=Diamonds Stabilize Gate, 1=Mina & Barnaby Sign-Off,
    /// 2=Homecoming Key-Art, 3=Campaign Complete Summary Card).
    pub beat: u8,
    pub beat_elapsed: f32,
    pub just_unlocked_core: bool,
}

impl EndingState {
    pub const TOTAL_BEATS: u8 = 4;

    pub fn reset(&mut self, just_unlocked_core: bool) {
        self.beat = 0;
        self.beat_elapsed = 0.0;
        self.just_unlocked_core = just_unlocked_core;
    }

    pub fn advance(&mut self) -> bool {
        if self.beat + 1 < Self::TOTAL_BEATS {
            self.beat += 1;
            self.beat_elapsed = 0.0;
            true
        } else {
            false
        }
    }
}

/// Starting Smash Stocks per stage run (real stakes: losing all 3 triggers `AppState::GameOver`!).
pub const STARTING_PLAYER_STOCKS: u32 = 3;

/// Live Smash Stock counter & continue tracker for the active stage run.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerStocks {
    pub remaining: u32,
    pub max: u32,
    pub continues_used: u32,
}

impl Default for PlayerStocks {
    fn default() -> Self {
        Self {
            remaining: STARTING_PLAYER_STOCKS,
            max: STARTING_PLAYER_STOCKS,
            continues_used: 0,
        }
    }
}

impl PlayerStocks {
    /// Restores full stocks for a fresh stage attempt (clears continue penalty).
    pub fn reset_fresh(&mut self) {
        self.max = STARTING_PLAYER_STOCKS;
        self.remaining = self.max;
        self.continues_used = 0;
    }

    /// Restores full stocks at the last checkpoint (records a continue, capping max rank at `A`).
    pub fn continue_from_checkpoint(&mut self) {
        self.max = STARTING_PLAYER_STOCKS;
        self.remaining = self.max;
        self.continues_used = self.continues_used.saturating_add(1);
    }

    /// Decrements 1 stock on blast-zone / pit KO; returns remaining stock count.
    pub fn lose_stock(&mut self) -> u32 {
        self.remaining = self.remaining.saturating_sub(1);
        self.remaining
    }
}

/// Playable campaign stages matching `docs/story-bible.md`, `STAGE3_SPEC.md` & `STAGE4_SPEC.md`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StageId {
    #[default]
    Stage1Foundry,
    Stage2Cryo,
    Stage3OrbitalSpire,
    Stage4AegisPrime,
    /// The tutorial level in Mina's undercity, played before Stage 1. It is built with the level
    /// designer (`levels/prologue.toml`) and borrows the Foundry's art until the slum has its own.
    Prologue,
}

/// Save-file slots per stage: Stages 1-4, then the Prologue (see [`StageId::index`]).
pub const STAGE_SLOTS: usize = 5;

/// The campaign in play order.
pub const CAMPAIGN_ORDER: [StageId; 5] = [
    StageId::Prologue,
    StageId::Stage1Foundry,
    StageId::Stage2Cryo,
    StageId::Stage3OrbitalSpire,
    StageId::Stage4AegisPrime,
];

/// A campaign zone's metadata, built from `assets/stages/stages.ron` (see [`crate::stage_def`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageMeta {
    pub id: StageId,
    pub number: u8,
    pub short_name: &'static str,
    pub full_title: &'static str,
    pub boss_title: &'static str,
    /// The zone's original level: its last act.
    pub ldtk_path: &'static str,
    pub reward_diamond: AspectDiamond,
    /// Index into the save's per-stage fields.
    pub save_slot: usize,
    /// The zone whose art, lighting and backdrop this zone uses.
    pub art_stage: StageId,
    /// Optional backdrop id under `assets/textures/backdrops/<id>/` (defaults to `art_stage`).
    pub backdrop: Option<&'static str>,
    pub gate_ring_rgb: [f32; 3],
    pub clear_header: &'static str,
    pub victory_subtitle: &'static str,
    pub next_label: Option<&'static str>,
    pub next_stage: Option<StageId>,
    pub replay_label: &'static str,
    /// Clearing this zone plays the ending instead of the results screen.
    pub ends_campaign: bool,
}

/// One playable level of a zone, built from `assets/stages/stages.ron`. A zone's acts play
/// back to back: clearing an act moves on to the next, and clearing the last act clears the zone
/// (and awards its Diamond).
#[derive(Debug, Clone, PartialEq)]
pub struct ActMeta {
    /// Stable id: the save key for this act's record, and the designed level's id.
    pub id: &'static str,
    pub number: u8,
    pub title: &'static str,
    pub ldtk_path: &'static str,
    /// The lockdown that ends the act.
    pub boss_title: &'static str,
    /// Compiled by `tools/level_designer`: it places its own checkpoints, relics and final
    /// heal, so the hand-built stages' x-position tables do not apply.
    pub designed: bool,
    /// Optional per-act backdrop id under `assets/textures/backdrops/<id>/`.
    pub backdrop: Option<&'static str>,
    /// Where Levy starts (matches the level's `PlayerSpawn`, which corrects it once loaded).
    pub spawn: Vec2,
    pub intro_beat: StoryBeat,
    pub lockdown_beat: StoryBeat,
    pub clear_beat: StoryBeat,
    pub clear_banner: &'static str,
    pub victory_delay: f32,
    pub epilogue_all_keepsakes: &'static str,
    pub epilogue_default: &'static str,
    /// Keepsake names by slot (`""` for an empty slot).
    pub relic_names: [&'static str; 3],
    /// Keepsake beats by slot (an empty slot repeats the act's first keepsake beat).
    pub relic_beats: [StoryBeat; 3],
    pub relic_splits: Option<(f32, f32)>,
    pub sanctum: Option<(f32, StoryBeat)>,
    pub final_heal_x: Option<f32>,
    pub checkpoints: Vec<(f32, Vec2, bool)>,
    pub dispatches: &'static [StoryBeat],
}

impl ActMeta {
    fn from_def(def: &'static crate::stage_def::ActDef) -> Self {
        let mut relic_names = [""; 3];
        let first_beat = def
            .keepsakes
            .first()
            .map_or(def.clear_beat, |(_, beat)| *beat);
        let mut relic_beats = [first_beat; 3];
        for (slot, (name, beat)) in def.keepsakes.iter().enumerate().take(3) {
            relic_names[slot] = name.as_str();
            relic_beats[slot] = *beat;
        }
        Self {
            id: &def.id,
            number: def.number,
            title: &def.title,
            ldtk_path: &def.ldtk_path,
            boss_title: &def.boss_title,
            designed: def.designed,
            backdrop: def.backdrop.as_deref(),
            spawn: Vec2::new(def.spawn.0, def.spawn.1),
            intro_beat: def.intro_beat,
            lockdown_beat: def.lockdown_beat,
            clear_beat: def.clear_beat,
            clear_banner: &def.clear_banner,
            victory_delay: def.victory_delay,
            epilogue_all_keepsakes: &def.epilogue_all_keepsakes,
            epilogue_default: &def.epilogue_default,
            relic_names,
            relic_beats,
            relic_splits: def.relic_splits,
            sanctum: def.sanctum,
            final_heal_x: def.final_heal_x,
            checkpoints: def
                .checkpoints
                .iter()
                .map(|&(x, (cx, cy), snow)| (x, Vec2::new(cx, cy), snow))
                .collect(),
            dispatches: &def.dispatches,
        }
    }

    /// How many keepsakes the act hides.
    pub fn keepsake_count(&self) -> usize {
        self.relic_names.iter().filter(|n| !n.is_empty()).count()
    }
}

struct ZoneView {
    meta: StageMeta,
    acts: Vec<ActMeta>,
    dispatches: Vec<StoryBeat>,
}

static ZONE_VIEWS: LazyLock<Vec<ZoneView>> = LazyLock::new(|| {
    crate::stage_def::ZONES
        .iter()
        .map(|z| {
            let acts: Vec<ActMeta> = z.acts.iter().map(ActMeta::from_def).collect();
            let last = z.acts.last().expect("checked by parse_stage_defs");
            ZoneView {
                meta: StageMeta {
                    id: z.id,
                    number: z.number,
                    short_name: &z.short_name,
                    full_title: &z.full_title,
                    boss_title: &z.boss_title,
                    ldtk_path: &last.ldtk_path,
                    reward_diamond: z.reward_diamond,
                    save_slot: z.save_slot,
                    art_stage: z.art_stage,
                    backdrop: z.backdrop.as_deref(),
                    gate_ring_rgb: [z.gate_ring_rgb.0, z.gate_ring_rgb.1, z.gate_ring_rgb.2],
                    clear_header: &z.clear_header,
                    victory_subtitle: &z.victory_subtitle,
                    next_label: z.next_label.as_deref(),
                    next_stage: z.next_stage,
                    replay_label: &z.replay_label,
                    ends_campaign: z.ends_campaign,
                },
                dispatches: z.acts.iter().flat_map(|a| a.dispatches.iter().copied()).collect(),
                acts,
            }
        })
        .collect()
});

fn zone_view(stage: StageId) -> &'static ZoneView {
    ZONE_VIEWS
        .iter()
        .find(|z| z.meta.id == stage)
        .unwrap_or_else(|| panic!("assets/stages/stages.ron has no {stage:?}"))
}

/// The Prologue's metadata. It sits outside [`STAGE_REGISTRY`], which lists the four Diamond
/// stages. It awards no Diamond (Levy arrives with the Rift Diamond).
pub static PROLOGUE_META: LazyLock<StageMeta> = LazyLock::new(|| zone_view(StageId::Prologue).meta);

/// The four Diamond stages, Stage 1 to Stage 4, for Stage Select, LDtk routing, music & rewards.
pub static STAGE_REGISTRY: LazyLock<[StageMeta; 4]> = LazyLock::new(|| {
    [
        StageId::Stage1Foundry,
        StageId::Stage2Cryo,
        StageId::Stage3OrbitalSpire,
        StageId::Stage4AegisPrime,
    ]
    .map(|s| zone_view(s).meta)
});

/// The Foundry's acts: the designed smelter warrens, then the hand-built Citadel and Vulcanus.
pub static FOUNDRY_ACTS: LazyLock<&'static [ActMeta]> =
    LazyLock::new(|| StageId::Stage1Foundry.acts());

/// Saved result of an act that is not its zone's last (the last act's result is the zone's).
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActRecord {
    #[serde(default)]
    pub cleared: bool,
    #[serde(default)]
    pub best_rank: Option<String>,
    #[serde(default)]
    pub keepsakes: [bool; 3],
}

impl StageId {
    /// The zone's acts in play order. The last one is the zone's original level.
    pub fn acts(self) -> &'static [ActMeta] {
        &zone_view(self).acts
    }

    /// Act `index` of this zone, clamped to its last act.
    pub fn act(self, index: usize) -> &'static ActMeta {
        let acts = self.acts();
        &acts[index.min(acts.len() - 1)]
    }

    /// The zone's last act: its original level.
    pub fn final_act(self) -> &'static ActMeta {
        let acts = self.acts();
        &acts[acts.len() - 1]
    }

    /// Every act's dispatches, in play order.
    pub fn dispatches(self) -> &'static [StoryBeat] {
        &zone_view(self).dispatches
    }

    pub fn meta(self) -> &'static StageMeta {
        &zone_view(self).meta
    }

    /// Save-file slot. Stages 1-4 keep slots 0-3 from before the Prologue existed; the Prologue
    /// is slot 4. For play order use [`CAMPAIGN_ORDER`].
    pub fn index(self) -> usize {
        self.meta().save_slot
    }

    /// The stage whose art, lighting and backdrop this stage uses. The Prologue borrows the
    /// Foundry's until the undercity has a tileset of its own.
    pub fn art_stage(self) -> StageId {
        self.meta().art_stage
    }

    /// Default backdrop directory name under `assets/textures/backdrops/<id>/`.
    pub fn default_backdrop_id(self) -> &'static str {
        match self.art_stage() {
            StageId::Prologue | StageId::Stage1Foundry => "foundry",
            StageId::Stage2Cryo => "cryo",
            StageId::Stage3OrbitalSpire => "spire",
            StageId::Stage4AegisPrime => "aegis",
        }
    }

    /// The stage that follows this one in the campaign, if any.
    pub fn next_in_campaign(self) -> Option<StageId> {
        let pos = CAMPAIGN_ORDER.iter().position(|&s| s == self)?;
        CAMPAIGN_ORDER.get(pos + 1).copied()
    }

    pub fn ldtk_asset_path(self) -> &'static str {
        self.meta().ldtk_path
    }

    pub fn short_name(self) -> &'static str {
        self.meta().short_name
    }

    pub fn full_title(self) -> &'static str {
        self.meta().full_title
    }

    pub fn number(self) -> u8 {
        self.meta().number
    }

    /// Where Levy starts the zone's original level (applied immediately on stage switch so the
    /// player & camera never fall or drift while the new LDtk file loads).
    pub fn default_spawn(self) -> Vec2 {
        self.final_act().spawn
    }
}

/// Five Aspect Diamonds recovered across the campaign (`docs/story-bible.md`).
/// Cycling unlocked Aspects empowers Levy's Rift Saber, Buster, Neutral-B wave, and Specials!
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AspectDiamond {
    /// Starting Cyan Diamond: balanced Rift Saber + Breaker Wave + Rising Cyclone.
    #[default]
    Rift,
    /// Stage 1 Boss Reward (Vulcanus): Molten Amber thermal surge (+25% heavy/wave damage,
    /// 2x thermal melt damage against Breakable Bulkheads & Cryo Ice Walls!).
    Forge,
    /// Stage 2 Boss Reward (Borealis): Glacial Blue frost resonance (+25% freeze hitstun
    /// extension on struck regular enemies + glacial saber arcs!).
    Stasis,
    /// Stage 3 Boss Reward (Vex-9): Electric Violet hyper-voltage (Chain-Lightning Charged
    /// Buster & Neutral-B arcing to up to 2 foes within 180px + projectile-phasing Volt Blink!).
    Volt,
    /// Stage 4 Final Campaign Reward (The Architect): Blazing Crimson-Gold Singularity Power
    /// (Singularity Nova gravity-pull detonation orb + Gravity Snap radial meteor shockwave!).
    Core,
}

impl AspectDiamond {
    pub fn display_name(self) -> &'static str {
        match self {
            AspectDiamond::Rift => "RIFT DIAMOND",
            AspectDiamond::Forge => "FORGE DIAMOND",
            AspectDiamond::Stasis => "STASIS DIAMOND",
            AspectDiamond::Volt => "VOLT DIAMOND",
            AspectDiamond::Core => "CORE DIAMOND",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            AspectDiamond::Rift => "RIFT [CYAN]",
            AspectDiamond::Forge => "FORGE [MOLTEN]",
            AspectDiamond::Stasis => "STASIS [CRYO]",
            AspectDiamond::Volt => "VOLT [VIOLET]",
            AspectDiamond::Core => "CORE [CRIMSON-GOLD]",
        }
    }

    /// Concise 2-move signature ability callout flashed on HUD whenever switching Aspects.
    pub fn move_hint(self) -> &'static str {
        match self {
            AspectDiamond::Rift => {
                "RIFT DIAMOND  •  [B] BREAKER WAVE   |   [UP+B] RISING CYCLONE"
            }
            AspectDiamond::Forge => {
                "FORGE DIAMOND  •  [B] MOLTEN WAVE (+25%)   |   [SABER] 2x WALL MELT"
            }
            AspectDiamond::Stasis => {
                "STASIS DIAMOND  •  [B] FROST LANCE   |   [SABER] +25% FREEZE STUN"
            }
            AspectDiamond::Volt => {
                "VOLT DIAMOND  •  [B / CHG] CHAIN LIGHTNING   |   [SIDE+B] VOLT BLINK"
            }
            AspectDiamond::Core => {
                "CORE DIAMOND  •  [B / CHG] SINGULARITY NOVA   |   [AIR DOWN+B] GRAVITY SNAP"
            }
        }
    }

    /// HDR linear RGB glow signature for Levy's saber arcs, waves, and shockwaves.
    pub fn vfx_rgb(self) -> [f32; 3] {
        match self {
            AspectDiamond::Rift => [0.32, 3.9, 5.4],
            AspectDiamond::Forge => [5.2, 2.35, 0.35],
            AspectDiamond::Stasis => [0.45, 3.4, 5.6],
            AspectDiamond::Volt => [3.8, 0.65, 5.8],
            AspectDiamond::Core => [5.5, 1.55, 0.55],
        }
    }

    /// UI accent color matching the equipped Aspect Diamond.
    pub fn ui_color(self) -> Color {
        match self {
            AspectDiamond::Rift => Color::srgb(0.20, 0.88, 1.0),
            AspectDiamond::Forge => Color::srgb(1.0, 0.56, 0.16),
            AspectDiamond::Stasis => Color::srgb(0.45, 0.86, 1.0),
            AspectDiamond::Volt => Color::srgb(0.78, 0.36, 1.0),
            AspectDiamond::Core => Color::srgb(1.0, 0.38, 0.24),
        }
    }
}

/// Disk-persisted campaign unlocks, ranks, keepsakes, and playtime stored in `assets/config/campaign_save.ron`.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct CampaignSaveData {
    #[serde(default)]
    pub stage1_cleared: bool,
    #[serde(default)]
    pub stage2_cleared: bool,
    #[serde(default)]
    pub stage3_cleared: bool,
    #[serde(default)]
    pub stage4_cleared: bool,
    #[serde(default)]
    pub prologue_cleared: bool,
    #[serde(default)]
    pub last_diamond: AspectDiamond,
    #[serde(default, deserialize_with = "stage_slots")]
    pub stage_best_ranks: [Option<String>; STAGE_SLOTS],
    #[serde(default, deserialize_with = "stage_slots")]
    pub found_keepsakes: [[bool; 3]; STAGE_SLOTS],
    #[serde(default)]
    pub total_playtime_secs: f32,
    /// Ids of every story dispatch heard (`StoryBeat::id`), for the Dispatch Log.
    #[serde(default)]
    pub heard_dispatches: Vec<String>,
    /// Results of acts that come before their zone's last, keyed by [`ActMeta::id`].
    #[serde(default)]
    pub act_records: std::collections::BTreeMap<String, ActRecord>,
}

/// Reads a per-stage save field. Saves written before the Prologue existed hold 4 slots
/// (Stages 1-4); they load into slots 0-3 and the Prologue's slot starts empty.
fn stage_slots<'de, D, T>(deserializer: D) -> Result<[T; STAGE_SLOTS], D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Slots<T> {
        Current([T; STAGE_SLOTS]),
        Legacy([T; 4]),
    }
    Ok(match Slots::<T>::deserialize(deserializer)? {
        Slots::Current(all) => all,
        Slots::Legacy([s1, s2, s3, s4]) => [s1, s2, s3, s4, T::default()],
    })
}

/// Parses save-file text (see [`CampaignSaveData`]); `None` if it is unreadable.
pub fn parse_campaign_save(text: &str) -> Option<CampaignSaveData> {
    ron::from_str::<CampaignSaveData>(text).ok()
}

fn rank_tier(rank: &str) -> u8 {
    match rank {
        "S" => 4,
        "A" => 3,
        "B" => 2,
        "C" => 1,
        _ => 0,
    }
}

/// Persistent in-session & on-disk campaign progression tracking active stage, ranks, keepsakes,
/// and unlocked Aspect Diamonds.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct CampaignState {
    pub active_stage: StageId,
    pub stage1_cleared: bool,
    pub stage2_cleared: bool,
    pub stage3_cleared: bool,
    pub stage4_cleared: bool,
    pub prologue_cleared: bool,
    pub active_diamond: AspectDiamond,
    pub stage_best_ranks: [Option<String>; STAGE_SLOTS],
    pub found_keepsakes: [[bool; 3]; STAGE_SLOTS],
    pub total_playtime_secs: f32,
    /// Ids of every story dispatch heard (`StoryBeat::id`), for the Dispatch Log.
    pub heard_dispatches: std::collections::BTreeSet<String>,
    /// How many of the active zone's acts come after the one being played. Not saved. The
    /// default, 0, is the zone's last act (its original level); choosing a zone from a menu
    /// starts at its first act. Read the act through [`CampaignState::active_act`].
    pub acts_ahead: usize,
    /// Results of acts that come before their zone's last, keyed by [`ActMeta::id`].
    pub act_records: std::collections::BTreeMap<String, ActRecord>,
}

impl CampaignState {
    /// Loads saved Aspect Diamond unlocks & campaign stats from `assets/config/campaign_save.ron` if present.
    pub fn load_from_disk() -> Self {
        let path = Path::new(CAMPAIGN_SAVE_PATH);
        if let Ok(text) = std::fs::read_to_string(path)
            && let Some(save) = parse_campaign_save(&text)
        {
            let mut state = Self {
                active_stage: StageId::Stage1Foundry,
                stage1_cleared: save.stage1_cleared,
                stage2_cleared: save.stage2_cleared,
                stage3_cleared: save.stage3_cleared,
                stage4_cleared: save.stage4_cleared,
                prologue_cleared: save.prologue_cleared,
                active_diamond: save.last_diamond,
                stage_best_ranks: save.stage_best_ranks,
                found_keepsakes: save.found_keepsakes,
                total_playtime_secs: save.total_playtime_secs,
                heard_dispatches: save.heard_dispatches.into_iter().collect(),
                acts_ahead: 0,
                act_records: save.act_records,
            };
            if !state.is_diamond_unlocked(state.active_diamond) {
                state.active_diamond = AspectDiamond::Rift;
            }
            // Here rather than in a Startup system: the title screen is built before Startup.
            crate::story::backfill_heard_dispatches(&mut state);
            return state;
        }
        Self::default()
    }

    /// Persists stage clears, ranks, keepsakes, playtime, and unlocked Aspect Diamonds to disk.
    pub fn save_to_disk(&self) {
        let path = Path::new(CAMPAIGN_SAVE_PATH);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let data = CampaignSaveData {
            stage1_cleared: self.stage1_cleared,
            stage2_cleared: self.stage2_cleared,
            stage3_cleared: self.stage3_cleared,
            stage4_cleared: self.stage4_cleared,
            prologue_cleared: self.prologue_cleared,
            last_diamond: self.active_diamond,
            stage_best_ranks: self.stage_best_ranks.clone(),
            found_keepsakes: self.found_keepsakes,
            total_playtime_secs: self.total_playtime_secs,
            heard_dispatches: self.heard_dispatches.iter().cloned().collect(),
            act_records: self.act_records.clone(),
        };
        if let Ok(pretty) = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default()) {
            let _ = std::fs::write(path, pretty);
        }
    }

    /// Returns whether `diamond` is currently unlocked and equippable.
    ///
    /// Entering Stage 2/3/4 directly from Stage Select grants prior stage Aspect Diamonds so
    /// playtesting any stage immediately showcases its intended elemental toolkit!
    pub fn is_diamond_unlocked(&self, diamond: AspectDiamond) -> bool {
        match diamond {
            AspectDiamond::Rift => true,
            AspectDiamond::Forge => {
                self.stage1_cleared
                    || matches!(
                        self.active_stage,
                        StageId::Stage2Cryo
                            | StageId::Stage3OrbitalSpire
                            | StageId::Stage4AegisPrime
                    )
            }
            AspectDiamond::Stasis => {
                self.stage2_cleared
                    || matches!(
                        self.active_stage,
                        StageId::Stage3OrbitalSpire | StageId::Stage4AegisPrime
                    )
            }
            AspectDiamond::Volt => {
                self.stage3_cleared || self.active_stage == StageId::Stage4AegisPrime
            }
            AspectDiamond::Core => self.stage4_cleared,
        }
    }

    pub fn unlocked_diamonds(&self) -> Vec<AspectDiamond> {
        [
            AspectDiamond::Rift,
            AspectDiamond::Forge,
            AspectDiamond::Stasis,
            AspectDiamond::Volt,
            AspectDiamond::Core,
        ]
        .into_iter()
        .filter(|&d| self.is_diamond_unlocked(d))
        .collect()
    }

    /// Cycles forward to the next unlocked Aspect Diamond; returns `Some(new)` if changed.
    pub fn cycle_diamond(&mut self) -> Option<AspectDiamond> {
        let unlocked = self.unlocked_diamonds();
        if unlocked.len() <= 1 {
            return None;
        }
        let idx = unlocked
            .iter()
            .position(|&d| d == self.active_diamond)
            .unwrap_or(0);
        let next = unlocked[(idx + 1) % unlocked.len()];
        self.active_diamond = next;
        Some(next)
    }

    /// Cycles backward to the previous unlocked Aspect Diamond; returns `Some(new)` if changed.
    pub fn cycle_diamond_prev(&mut self) -> Option<AspectDiamond> {
        let unlocked = self.unlocked_diamonds();
        if unlocked.len() <= 1 {
            return None;
        }
        let idx = unlocked
            .iter()
            .position(|&d| d == self.active_diamond)
            .unwrap_or(0);
        let prev = unlocked[(idx + unlocked.len() - 1) % unlocked.len()];
        self.active_diamond = prev;
        Some(prev)
    }

    /// Whether `stage` has been cleared on this save.
    pub fn is_cleared(&self, stage: StageId) -> bool {
        match stage {
            StageId::Prologue => self.prologue_cleared,
            StageId::Stage1Foundry => self.stage1_cleared,
            StageId::Stage2Cryo => self.stage2_cleared,
            StageId::Stage3OrbitalSpire => self.stage3_cleared,
            StageId::Stage4AegisPrime => self.stage4_cleared,
        }
    }

    /// Marks `stage` cleared and unlocks its boss's Aspect Diamond!
    pub fn mark_stage_cleared(&mut self, stage: StageId) {
        match stage {
            StageId::Prologue => {
                self.prologue_cleared = true;
            }
            StageId::Stage1Foundry => {
                self.stage1_cleared = true;
            }
            StageId::Stage2Cryo => {
                self.stage1_cleared = true;
                self.stage2_cleared = true;
            }
            StageId::Stage3OrbitalSpire => {
                self.stage1_cleared = true;
                self.stage2_cleared = true;
                self.stage3_cleared = true;
                self.active_diamond = AspectDiamond::Volt;
            }
            StageId::Stage4AegisPrime => {
                self.stage1_cleared = true;
                self.stage2_cleared = true;
                self.stage3_cleared = true;
                self.stage4_cleared = true;
                self.active_diamond = AspectDiamond::Core;
            }
        }
    }

    /// Records best rank, newly discovered 1700s keepsakes, and run playtime for `stage`.
    pub fn record_stage_stats(
        &mut self,
        stage: StageId,
        rank: &str,
        elapsed_secs: f32,
        found_relics: [bool; 3],
    ) {
        let idx = stage.index();
        let better = self.stage_best_ranks[idx]
            .as_deref()
            .is_none_or(|prev| rank_tier(rank) > rank_tier(prev));
        if better {
            self.stage_best_ranks[idx] = Some(rank.to_string());
        }
        for (slot, &found) in self.found_keepsakes[idx].iter_mut().zip(found_relics.iter()) {
            *slot |= found;
        }
        self.total_playtime_secs += elapsed_secs.max(0.0);
    }

    pub fn total_keepsakes_found(&self) -> u32 {
        self.found_keepsakes
            .iter()
            .flatten()
            .filter(|&&b| b)
            .count() as u32
    }

    /// Index of the act being played in [`StageId::acts`].
    pub fn active_act(&self) -> usize {
        let len = self.active_stage.acts().len();
        len - 1 - self.acts_ahead.min(len - 1)
    }

    /// The act being played.
    pub fn active_act_meta(&self) -> &'static ActMeta {
        self.active_stage.act(self.active_act())
    }

    /// Backdrop id (`assets/textures/backdrops/<id>/`) for the active stage and act.
    /// Precedence: act override -> zone override -> biome default for `art_stage`.
    pub fn active_backdrop_id(&self) -> &'static str {
        self.active_act_meta()
            .backdrop
            .or(self.active_stage.meta().backdrop)
            .unwrap_or_else(|| self.active_stage.default_backdrop_id())
    }

    /// Whether the act being played is its zone's last, so clearing it clears the zone.
    pub fn is_final_act(&self) -> bool {
        self.active_act() + 1 >= self.active_stage.acts().len()
    }

    /// Moves on to the zone's next act; `false` if this is already its last.
    pub fn advance_act(&mut self) -> bool {
        if self.is_final_act() {
            return false;
        }
        self.acts_ahead = (self.active_stage.acts().len() - 1 - self.active_act()) - 1;
        true
    }

    /// Where Levy starts the act being played.
    pub fn active_default_spawn(&self) -> Vec2 {
        self.active_act_meta().spawn
    }

    /// Whether the level being played was compiled by the level designer (see
    /// [`ActMeta::designed`]).
    pub fn playing_designed_level(&self) -> bool {
        self.active_act_meta().designed
    }

    /// Whether the act with save key `act_id` has been cleared.
    pub fn is_act_cleared(&self, act_id: &str) -> bool {
        self.act_records.get(act_id).is_some_and(|r| r.cleared)
    }

    /// Records a cleared act that is not its zone's last: best rank and keepsakes found.
    pub fn record_act_clear(&mut self, act_id: &str, rank: &str, elapsed_secs: f32, found: [bool; 3]) {
        let record = self.act_records.entry(act_id.to_string()).or_default();
        record.cleared = true;
        let better = record
            .best_rank
            .as_deref()
            .is_none_or(|prev| rank_tier(rank) > rank_tier(prev));
        if better {
            record.best_rank = Some(rank.to_string());
        }
        for (slot, &f) in record.keepsakes.iter_mut().zip(found.iter()) {
            *slot |= f;
        }
        self.total_playtime_secs += elapsed_secs.max(0.0);
    }

    /// Selects act `act` of `stage` (see [`CampaignState::select_stage`]).
    pub fn select_stage_act(&mut self, stage: StageId, act: usize) {
        self.select_stage(stage);
        let last = stage.acts().len() - 1;
        self.acts_ahead = last - act.min(last);
    }

    /// Selects `stage` as active, auto-equipping newly relevant Aspects on direct entry if needed.
    /// Play starts at the zone's first act.
    pub fn select_stage(&mut self, stage: StageId) {
        self.active_stage = stage;
        self.acts_ahead = stage.acts().len() - 1;
        if stage == StageId::Stage2Cryo && self.active_diamond == AspectDiamond::Rift {
            self.active_diamond = AspectDiamond::Forge;
        } else if stage == StageId::Stage3OrbitalSpire && self.active_diamond == AspectDiamond::Rift
        {
            self.active_diamond = if self.stage3_cleared {
                AspectDiamond::Volt
            } else {
                AspectDiamond::Stasis
            };
        } else if stage == StageId::Stage4AegisPrime && self.active_diamond == AspectDiamond::Rift {
            self.active_diamond = if self.stage4_cleared {
                AspectDiamond::Core
            } else {
                AspectDiamond::Volt
            };
        } else if !self.is_diamond_unlocked(self.active_diamond) {
            self.active_diamond = AspectDiamond::Rift;
        }
    }
}

/// Commands requesting a transition between [`AppState`] variants, stage switching, or app exit.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStateCommand {
    StartGame,
    SelectStageAndPlay(StageId),
    TogglePause,
    ResumeGame,
    RestartStage,
    RetryCheckpoint,
    TriggerGameOver,
    StageCleared,
    /// An act that is not its zone's last was cleared: show its results.
    ActCleared,
    /// From an act's results: load the zone's next act.
    ContinueToNextAct,
    /// Start a specific act of a zone (Stage Select).
    SelectStageActAndPlay(StageId, usize),
    EnterEnding,
    ReturnToTitle,
    QuitGame,
}

/// Message emitted whenever the player requests a full stage restart from Pause/Title.
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct StageRestartEvent;

/// Message emitted when the player chooses `RETRY CHECKPOINT` from the `GameOver` screen.
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct CheckpointRetryEvent;

/// Message emitted whenever the active campaign [`StageId`] changes and must hot-swap LDtk + biome assets.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageSwitchEvent(pub StageId);

/// Marker attached to every stage-specific world geometry, prop, and decoration entity so
/// switching between Stage 1 and Stage 2 despawns the previous stage with zero leftovers.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct StageWorldEntity;

/// System set for applying queued [`GameStateCommand`] messages.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StateTransitionSet;

/// Plugin registering [`AppState`], [`CampaignState`], [`PlayerStocks`], and [`GameStateCommand`] handling.
pub struct GameStatePlugin;

impl Plugin for GameStatePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(test))]
        let initial_campaign = CampaignState::load_from_disk();
        #[cfg(test)]
        let initial_campaign = CampaignState::default();

        app.init_state::<AppState>()
            .insert_resource(initial_campaign)
            .init_resource::<PlayerStocks>()
            .init_resource::<EndingState>()
            .add_message::<GameStateCommand>()
            .add_message::<StageRestartEvent>()
            .add_message::<CheckpointRetryEvent>()
            .add_message::<StageSwitchEvent>()
            .add_systems(
                PreUpdate,
                apply_game_state_commands.in_set(StateTransitionSet),
            );
    }
}

/// Processes queued [`GameStateCommand`] messages and schedules `NextState` transitions.
#[allow(clippy::too_many_arguments)]
pub fn apply_game_state_commands(
    mut commands_reader: MessageReader<GameStateCommand>,
    current_state: Res<State<AppState>>,
    mut campaign: ResMut<CampaignState>,
    mut stocks: ResMut<PlayerStocks>,
    mut ending: ResMut<EndingState>,
    mut next_state: ResMut<NextState<AppState>>,
    mut restart_writer: MessageWriter<StageRestartEvent>,
    mut retry_writer: MessageWriter<CheckpointRetryEvent>,
    mut switch_writer: MessageWriter<StageSwitchEvent>,
    mut exit_writer: MessageWriter<AppExit>,
) {
    let mut logical_state = *current_state.get();
    let mut changed = false;

    for command in commands_reader.read() {
        match *command {
            GameStateCommand::StartGame => {
                if logical_state != AppState::Playing {
                    stocks.reset_fresh();
                }
                logical_state = AppState::Playing;
                changed = true;
            }
            GameStateCommand::SelectStageAndPlay(stage) => {
                let stage_changed = campaign.active_stage != stage || campaign.active_act() != 0;
                campaign.select_stage(stage);
                stocks.reset_fresh();
                if stage_changed {
                    switch_writer.write(StageSwitchEvent(stage));
                } else {
                    restart_writer.write(StageRestartEvent);
                }
                logical_state = AppState::Playing;
                changed = true;
            }
            GameStateCommand::TogglePause => match logical_state {
                AppState::Playing => {
                    logical_state = AppState::Paused;
                    changed = true;
                }
                AppState::Paused => {
                    logical_state = AppState::Playing;
                    changed = true;
                }
                AppState::Title | AppState::Victory | AppState::GameOver | AppState::Ending => {}
            },
            GameStateCommand::ResumeGame => {
                if logical_state == AppState::Paused {
                    logical_state = AppState::Playing;
                    changed = true;
                }
            }
            GameStateCommand::RestartStage => {
                stocks.reset_fresh();
                restart_writer.write(StageRestartEvent);
                logical_state = AppState::Playing;
                changed = true;
            }
            GameStateCommand::RetryCheckpoint => {
                stocks.continue_from_checkpoint();
                retry_writer.write(CheckpointRetryEvent);
                logical_state = AppState::Playing;
                changed = true;
            }
            GameStateCommand::TriggerGameOver => {
                // Keep the dispatches heard on a failed run.
                #[cfg(not(test))]
                campaign.save_to_disk();
                logical_state = AppState::GameOver;
                changed = true;
            }
            GameStateCommand::StageCleared => {
                let cleared_stage = campaign.active_stage;
                campaign.mark_stage_cleared(cleared_stage);
                #[cfg(not(test))]
                campaign.save_to_disk();
                logical_state = AppState::Victory;
                changed = true;
            }
            GameStateCommand::SelectStageActAndPlay(stage, act) => {
                let act = act.min(stage.acts().len() - 1);
                let changed_level = campaign.active_stage != stage || campaign.active_act() != act;
                campaign.select_stage_act(stage, act);
                stocks.reset_fresh();
                if changed_level {
                    switch_writer.write(StageSwitchEvent(stage));
                } else {
                    restart_writer.write(StageRestartEvent);
                }
                logical_state = AppState::Playing;
                changed = true;
            }
            GameStateCommand::ActCleared => {
                // The act's record was written when its lockdown fell; keep it on disk.
                #[cfg(not(test))]
                campaign.save_to_disk();
                logical_state = AppState::Victory;
                changed = true;
            }
            GameStateCommand::ContinueToNextAct => {
                if campaign.advance_act() {
                    stocks.reset_fresh();
                    switch_writer.write(StageSwitchEvent(campaign.active_stage));
                    logical_state = AppState::Playing;
                    changed = true;
                }
            }
            GameStateCommand::EnterEnding => {
                let was_cleared = campaign.stage4_cleared;
                campaign.mark_stage_cleared(StageId::Stage4AegisPrime);
                ending.reset(!was_cleared);
                #[cfg(not(test))]
                campaign.save_to_disk();
                logical_state = AppState::Ending;
                changed = true;
            }
            GameStateCommand::ReturnToTitle => {
                #[cfg(not(test))]
                campaign.save_to_disk();
                stocks.reset_fresh();
                restart_writer.write(StageRestartEvent);
                logical_state = AppState::Title;
                changed = true;
            }
            GameStateCommand::QuitGame => {
                exit_writer.write(AppExit::Success);
            }
        }
    }

    if changed {
        next_state.set(logical_state);
    }
}
