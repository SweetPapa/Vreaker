//! Story Bible lore, character roster dialogue, and skippable in-game comms system
//! for *VELOCITY // BREAKER* (`docs/story-bible.md`).
//!
//! 100% decoupled from rendering (`MinimalPlugins`-safe) so story triggers,
//! relic keepsake tracking, and dialogue advancement can be tested deterministically.

use std::collections::{HashSet, VecDeque};

use bevy::prelude::*;

use crate::physics::KinematicBody;
use crate::player::Player;
use crate::state::{
    AppState, CAMPAIGN_ORDER, CampaignState, StageId, StageRestartEvent, StageSwitchEvent,
};

/// The beats levels place with `StoryTrigger` entities, by the id in the trigger's `beat` field.
const LEVEL_PLACED_BEATS: [(&str, StoryBeat); 8] = [
    ("prologue_broadcast", StoryBeat::PrologueBroadcast),
    ("prologue_mina_roof", StoryBeat::PrologueMinaRoof),
    ("foundry1_intro", StoryBeat::Foundry1Intro),
    ("foundry1_overlook", StoryBeat::Foundry1Overlook),
    ("foundry1_foreman", StoryBeat::Foundry1ForemanDoor),
    ("foundry2_lift", StoryBeat::Foundry2Lift),
    ("foundry2_gallery", StoryBeat::Foundry2Gallery),
    ("foundry2_throne", StoryBeat::Foundry2Throne),
];

/// How long (`seconds`) a boss-intro line stays up before Jump / Attack / Enter can advance it.
pub const BOSS_LINE_MIN_READ_SECS: f32 = 1.6;

/// Cast speakers with matching pixel-art portraits in `assets/ui/portraits/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpeakerId {
    Levy,
    Mina,
    Barnaby,
    Vulcanus,
    Borealis,
    Vex9,
    Architect,
}

impl SpeakerId {
    pub fn display_name(self) -> &'static str {
        match self {
            SpeakerId::Levy => "LEVY  •  RIFT BREAKER",
            SpeakerId::Mina => "MINA  •  SCRAP-TECH SALVAGER",
            SpeakerId::Barnaby => "UNIT-04 'BARNABY'  •  COMMS DRONE",
            SpeakerId::Vulcanus => "IRON TITAN: VULCANUS",
            SpeakerId::Borealis => "SUB-ZERO WARDEN: BOREALIS",
            SpeakerId::Vex9 => "DIRECTORATE ACE: VEX-9",
            SpeakerId::Architect => "THE ARCHITECT  •  SOVEREIGN AI",
        }
    }

    pub fn accent_color(self) -> Color {
        match self {
            SpeakerId::Levy => Color::srgb(0.22, 0.90, 1.0),
            SpeakerId::Mina => Color::srgb(1.0, 0.72, 0.24),
            SpeakerId::Barnaby => Color::srgb(0.32, 0.92, 0.78),
            SpeakerId::Vulcanus => Color::srgb(1.0, 0.36, 0.16),
            SpeakerId::Borealis => Color::srgb(0.45, 0.88, 1.0),
            SpeakerId::Vex9 => Color::srgb(0.78, 0.36, 1.0),
            SpeakerId::Architect => Color::srgb(1.0, 0.38, 0.24),
        }
    }
}

/// Single punchy line of in-game comms dialogue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DialogueLine {
    pub speaker: SpeakerId,
    pub text: &'static str,
    pub duration_secs: f32,
}

/// Canonical Stage 1 & Stage 2 narrative beats defined in `docs/story-bible.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum StoryBeat {
    Stage1Intro,
    Relic1Compass,
    Relic2Portrait,
    Relic3Locket,
    BossVulcanusIntro,
    BossVulcanusDefeated,
    Stage2Intro,
    Stage2SnowmobileMount,
    Stage2Relic1Horn,
    Stage2Relic2Handkerchief,
    Stage2Relic3Toy,
    BossBorealisIntro,
    BossBorealisDefeated,
    Stage3Intro,
    Stage3Relic1Cup,
    Stage3Relic2Horse,
    Stage3Relic3Journal,
    BossVex9Intro,
    BossVex9Defeated,
    Stage4Intro,
    Stage4Relic1Ring,
    Stage4Relic2Wildflower,
    Stage4Relic3Key,
    BossArchitectIntro,
    BossArchitectDefeated,
    PrologueIntro,
    PrologueBroadcast,
    PrologueMinaRoof,
    PrologueRelicRibbon,
    PrologueGatekeeper,
    PrologueCleared,
    Foundry1Intro,
    Foundry1Overlook,
    Foundry1ForemanDoor,
    Foundry1Lockdown,
    Foundry1Relic1Whistle,
    Foundry1Relic2Letter,
    Foundry1Relic3Doll,
    Foundry1Cleared,
    Foundry2Lift,
    Foundry2Gallery,
    Foundry2Throne,
}

impl StoryBeat {
    /// Every beat, for looking one up by its saved id.
    pub const ALL: [StoryBeat; 42] = [
        StoryBeat::Stage1Intro,
        StoryBeat::Relic1Compass,
        StoryBeat::Relic2Portrait,
        StoryBeat::Relic3Locket,
        StoryBeat::BossVulcanusIntro,
        StoryBeat::BossVulcanusDefeated,
        StoryBeat::Stage2Intro,
        StoryBeat::Stage2SnowmobileMount,
        StoryBeat::Stage2Relic1Horn,
        StoryBeat::Stage2Relic2Handkerchief,
        StoryBeat::Stage2Relic3Toy,
        StoryBeat::BossBorealisIntro,
        StoryBeat::BossBorealisDefeated,
        StoryBeat::Stage3Intro,
        StoryBeat::Stage3Relic1Cup,
        StoryBeat::Stage3Relic2Horse,
        StoryBeat::Stage3Relic3Journal,
        StoryBeat::BossVex9Intro,
        StoryBeat::BossVex9Defeated,
        StoryBeat::Stage4Intro,
        StoryBeat::Stage4Relic1Ring,
        StoryBeat::Stage4Relic2Wildflower,
        StoryBeat::Stage4Relic3Key,
        StoryBeat::BossArchitectIntro,
        StoryBeat::BossArchitectDefeated,
        StoryBeat::PrologueIntro,
        StoryBeat::PrologueBroadcast,
        StoryBeat::PrologueMinaRoof,
        StoryBeat::PrologueRelicRibbon,
        StoryBeat::PrologueGatekeeper,
        StoryBeat::PrologueCleared,
        StoryBeat::Foundry1Intro,
        StoryBeat::Foundry1Overlook,
        StoryBeat::Foundry1ForemanDoor,
        StoryBeat::Foundry1Lockdown,
        StoryBeat::Foundry1Relic1Whistle,
        StoryBeat::Foundry1Relic2Letter,
        StoryBeat::Foundry1Relic3Doll,
        StoryBeat::Foundry1Cleared,
        StoryBeat::Foundry2Lift,
        StoryBeat::Foundry2Gallery,
        StoryBeat::Foundry2Throne,
    ];

    /// The id this beat is saved under in the Dispatch Log.
    pub fn id(self) -> String {
        format!("{self:?}")
    }

    pub fn from_id(id: &str) -> Option<StoryBeat> {
        Self::ALL.into_iter().find(|b| b.id() == id)
    }

    /// Whether this beat's comms lower the music: an act's opening briefing and the boss
    /// confrontations. Everything Levy hears mid-run (keepsakes, room lines, lockdown chatter,
    /// clears) plays over the music untouched, so picking up a keepsake never cuts the BGM.
    pub fn ducks_music(self) -> bool {
        self.is_boss_intro()
            || crate::stage_def::ZONES
                .iter()
                .flat_map(|zone| zone.acts.iter())
                .any(|act| act.intro_beat == self)
    }

    /// A boss's pre-fight monologue, during which combat is paused.
    pub fn is_boss_intro(self) -> bool {
        matches!(
            self,
            StoryBeat::BossVulcanusIntro
                | StoryBeat::BossBorealisIntro
                | StoryBeat::BossVex9Intro
                | StoryBeat::BossArchitectIntro
        )
    }

    /// The keepsake slot (0-2) this beat reveals, if it is a keepsake beat.
    pub fn relic_slot(self) -> Option<usize> {
        CAMPAIGN_ORDER
            .iter()
            .flat_map(|&stage| (0..3).map(move |i| (stage, i)))
            .find(|&(stage, i)| {
                !stage_relic_names(stage)[i].is_empty() && relic_beat_for_stage(stage, i) == self
            })
            .map(|(_, i)| i)
    }

    /// Beats a level can place with a `StoryTrigger` entity, by the id in its `beat` field.
    pub fn from_trigger_id(id: &str) -> Option<StoryBeat> {
        let id = id.trim();
        LEVEL_PLACED_BEATS
            .iter()
            .find(|(key, _)| *key == id)
            .map(|&(_, beat)| beat)
    }

    /// Whether a level places this beat with a `StoryTrigger` (see [`Self::from_trigger_id`]).
    pub fn is_level_placed(self) -> bool {
        LEVEL_PLACED_BEATS.iter().any(|&(_, beat)| beat == self)
    }

    /// The save key ([`crate::state::ActMeta::id`]) of the act this beat belongs to, for beats
    /// of an act that is not its zone's last. Such beats are not part of a zone clear.
    pub fn act_id(self) -> Option<&'static str> {
        CAMPAIGN_ORDER.iter().find_map(|&stage| {
            let acts = stage.acts();
            acts[..acts.len() - 1]
                .iter()
                .find(|a| a.dispatches.contains(&self))
                .map(|a| a.id)
        })
    }

    /// `(zone, act index, slot)` for a keepsake beat of an act that is not its zone's last.
    pub fn act_keepsake(self) -> Option<(StageId, usize, usize)> {
        CAMPAIGN_ORDER.iter().find_map(|&stage| {
            let acts = stage.acts();
            acts[..acts.len() - 1].iter().enumerate().find_map(|(act, meta)| {
                (0..meta.keepsake_count())
                    .find(|&slot| meta.relic_beats[slot] == self)
                    .map(|slot| (stage, act, slot))
            })
        })
    }
}

/// The keepsake names of act `act` of `stage`. A zone's last act keeps the zone's keepsakes.
pub fn act_relic_names(stage: StageId, act: usize) -> &'static [&'static str; 3] {
    &stage.act(act).relic_names
}

/// The keepsake beat for slot `idx` of act `act` of `stage`.
pub fn act_relic_beat(stage: StageId, act: usize, idx: usize) -> StoryBeat {
    stage.act(act).relic_beats[idx.min(2)]
}

/// A designed level's keepsake slot: its order along the level among all of the level's relics
/// (the compiler emits relics left to right). `relic_xs` lists every relic's x in the level.
pub fn relic_slot_by_order(relic_xs: impl IntoIterator<Item = f32>, x: f32) -> usize {
    relic_xs
        .into_iter()
        .filter(|&other| other < x - 1.0)
        .count()
        .min(2)
}

/// Keepsakes found across all of `stage`'s acts, out of how many they hide.
pub fn zone_keepsake_counts(campaign: &CampaignState, stage: StageId) -> (usize, usize) {
    let mut found = 0;
    let mut total = 0;
    for act in 0..stage.acts().len() {
        for (slot, name) in act_relic_names(stage, act).iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            total += 1;
            if keepsake_found(campaign, stage, act, slot) {
                found += 1;
            }
        }
    }
    (found, total)
}

/// Whether keepsake `slot` of act `act` of `stage` has been found on this save.
pub fn keepsake_found(campaign: &CampaignState, stage: StageId, act: usize, slot: usize) -> bool {
    let acts = stage.acts();
    if act + 1 >= acts.len() {
        return campaign.found_keepsakes[stage.index()][slot.min(2)];
    }
    campaign
        .act_records
        .get(acts[act].id)
        .is_some_and(|r| r.keepsakes[slot.min(2)])
}

/// The 1700s keepsake titles of a zone's original level (its last act).
pub fn stage_relic_names(stage: StageId) -> &'static [&'static str; 3] {
    &stage.final_act().relic_names
}

/// Classifies a Secret Relic world X position into keepsake index `0..=2` for Stage 1.
pub fn stage1_relic_index_for_x(x: f32) -> usize {
    stage_relic_index_for_x(StageId::Stage1Foundry, x)
}

/// Classifies a Secret Relic world X position into keepsake index `0..=2` in a zone's original
/// level, from its `relic_splits` (levels without splits have one keepsake slot in use).
pub fn stage_relic_index_for_x(stage: StageId, x: f32) -> usize {
    match stage.final_act().relic_splits {
        Some((_, second)) if x >= second => 2,
        Some((first, _)) if x >= first => 1,
        _ => 0,
    }
}

/// Maps `(StageId, relic_index)` to its Story Bible keepsake beat in the zone's original level.
pub fn relic_beat_for_stage(stage: StageId, idx: usize) -> StoryBeat {
    stage.final_act().relic_beats[idx.min(2)]
}

/// A stage's dispatches in the order they play (every act's), for the Dispatch Log.
pub fn beats_for_stage(stage: StageId) -> &'static [StoryBeat] {
    stage.dispatches()
}

/// Saves from before the Dispatch Log have no heard dispatches. Clearing a stage plays all of
/// its story beats except unfound keepsakes, so fill the log in from what the save records.
pub fn backfill_heard_dispatches(campaign: &mut CampaignState) {
    if !campaign.heard_dispatches.is_empty() {
        return;
    }
    for stage in CAMPAIGN_ORDER {
        if !campaign.is_cleared(stage) {
            continue;
        }
        for &beat in beats_for_stage(stage) {
            // Acts added after a save was made were never played on it.
            if beat.act_id().is_some_and(|act| !campaign.is_act_cleared(act)) {
                continue;
            }
            // Nor were the story triggers of levels designed since: a beat a level places is
            // logged when Levy walks into it.
            if beat.is_level_placed() {
                continue;
            }
            let heard = match (beat.relic_slot(), beat.act_keepsake()) {
                (Some(slot), _) => campaign.found_keepsakes[stage.index()][slot],
                (None, Some((zone, act, slot))) => keepsake_found(campaign, zone, act, slot),
                // The snowmobile beat only plays on a route a clear may have skipped.
                (None, None) => beat != StoryBeat::Stage2SnowmobileMount,
            };
            if heard {
                campaign.heard_dispatches.insert(beat.id());
            }
        }
    }
}

/// Copies every beat that has played this run into the campaign's saved Dispatch Log.
fn record_heard_dispatches(comms: Res<StoryCommsState>, mut campaign: ResMut<CampaignState>) {
    if !comms.is_changed() {
        return;
    }
    for beat in &comms.triggered {
        let id = beat.id();
        if !campaign.heard_dispatches.contains(&id) {
            campaign.heard_dispatches.insert(id);
        }
    }
}

/// Returns the Story Bible dialogue lines for a given narrative beat.
pub fn script_for_beat(beat: StoryBeat) -> &'static [DialogueLine] {
    match beat {
        StoryBeat::Stage1Intro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Signal's spiking dead ahead, Levy—that's the Forge Diamond deep inside the Directorate's Foundry Citadel.",
                duration_secs: 5.5,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Historical note: 2085 automated smelters burn at 3,200 degrees—rather like a 1700s blacksmith's hearth, only far more lethal!",
                duration_secs: 5.8,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Save the history lesson, Barnaby. Four stones stand between me and my family. Let's take the first one.",
                duration_secs: 5.2,
            },
        ],
        StoryBeat::Relic1Compass => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My old brass pocket compass... pulled clean through the rift with me. Needle still points home.",
            duration_secs: 6.4,
        }],
        StoryBeat::Relic2Portrait => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Sarah and the kids... torn half in two, but I'm not leaving a piece of them in this iron maze.",
            duration_secs: 6.4,
        }],
        StoryBeat::Relic3Locket => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Her silver locket! Hold tight, Sarah—I'm ripping my way back to the 1700s.",
            duration_secs: 6.0,
        }],
        // Verbatim Pre-Boss Dialogue from `docs/story-bible.md` Section 7
        StoryBeat::BossVulcanusIntro => &[
            DialogueLine {
                speaker: SpeakerId::Vulcanus,
                text: "UNREGISTERED ORGANIC DETECTED IN SECTOR 8. SURRENDER THE RIFT ANOMALY FOR RECLAMATION.",
                duration_secs: 5.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "I don't know what half those words mean, tin man. That glowing stone in your furnace—hand it over, and I'll be out of your hair.",
                duration_secs: 5.6,
            },
            DialogueLine {
                speaker: SpeakerId::Vulcanus,
                text: "THERMAL OUTPUT: 400%. TERMINATING INTRUDER.",
                duration_secs: 4.5,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "...Right. Guess we're doing this the hard way.",
                duration_secs: 4.5,
            },
        ],
        StoryBeat::BossVulcanusDefeated => &[DialogueLine {
            speaker: SpeakerId::Mina,
            text: "Forge Diamond secured! Press R or L3 to channel Molten Cleave—next signal is freezing cold out in the Cryo Conduit.",
            duration_secs: 6.2,
        }],
        // Stage 2: THE CRYO CONDUIT (Outdoor Snowy Alpine Mountain & Glacier Ridge Conduit)
        StoryBeat::Stage2Intro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Welcome to the Cryo Conduit ridge—2085's alpine relay peaks! The Stasis Diamond is locked at the glacier summit, and those downhill ice slopes are fast!",
                duration_secs: 6.0,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Tactical tip: Press R or L3 to ignite your new Forge Diamond! Its molten heat shatters Glacial Ice Barricades twice as fast!",
                duration_secs: 6.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Survived three winters on the frontier without a fancy metal coat. Let's ride this ridge down and claim that stone.",
                duration_secs: 5.4,
            },
        ],
        StoryBeat::Stage2SnowmobileMount => &[DialogueLine {
            speaker: SpeakerId::Mina,
            text: "Directorate arctic snowmobile—keys still in it! Hit RT/Dash for Turbo Boost, jump those glacial ravines, and plow straight through any ice barricades!",
            duration_secs: 5.2,
        }],
        StoryBeat::Stage2Relic1Horn => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My carved powder horn—frozen solid in a 2085 server rack. Least the frost kept the timber dry.",
            duration_secs: 6.4,
        }],
        StoryBeat::Stage2Relic2Handkerchief => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Sarah's stitched handkerchief... she tied it around my wrist the morning the sky tore open. Not letting go.",
            duration_secs: 6.4,
        }],
        StoryBeat::Stage2Relic3Toy => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "The little wooden cavalry horse I whittled for Thomas... I swear I'm bringing every piece of home back with me.",
            duration_secs: 6.4,
        }],
        StoryBeat::BossBorealisIntro => &[
            DialogueLine {
                speaker: SpeakerId::Borealis,
                text: "THERMAL ANOMALY BREACHED CORE SANCTUM. INITIATING ABSOLUTE-ZERO PRESERVATION PROTOCOL.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "You machine folk sure love big words. Hand over that blue ice stone in your chest before I thaw you with Vulcanus's fire.",
                duration_secs: 5.8,
            },
            DialogueLine {
                speaker: SpeakerId::Borealis,
                text: "FORGE SIGNATURE DETECTED. SUB-ZERO WARDEN BOREALIS ENGAGING. YOU WILL BE FROZEN IN TIME.",
                duration_secs: 5.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Already fell out of time once, pal—don't plan on staying frozen!",
                duration_secs: 4.8,
            },
        ],
        StoryBeat::BossBorealisDefeated => &[DialogueLine {
            speaker: SpeakerId::Mina,
            text: "Stasis Diamond locked in—two down, two to go! Cycle it with R/L3 to freeze foes longer. Next up: Vex-9 on the Orbital Spire!",
            duration_secs: 6.4,
        }],
        // Stage 3: THE ORBITAL SPIRE (`STAGE3_SPEC.md` Section 6)
        StoryBeat::Stage3Intro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Heads up, Levy—the third signal is two miles straight up on the Orbital Spire. Wind shear's nasty up there, and the Directorate's ace unit Vex-9 runs security.",
                duration_secs: 6.0,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Advisory: Ride violet MagRails for hyper-velocity launches, and ride storm Updrafts to soar across solar gaps!",
                duration_secs: 5.5,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Two miles up in a lightning storm... Ain't the worst weather I've ridden through. Let's take that third stone.",
                duration_secs: 5.2,
            },
        ],
        StoryBeat::Stage3Relic1Cup => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My old dented tin camp cup—caught on a storm mast two miles in the clouds. Still smells faintly of campfire coffee.",
            duration_secs: 6.2,
        }],
        StoryBeat::Stage3Relic2Horse => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Whittled this for Thomas the winter before... Hold on, kiddo. I'm almost done tearing through these tin cans.",
            duration_secs: 6.4,
        }],
        StoryBeat::Stage3Relic3Journal => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My worn leather journal—every date, every mile since the homestead. Not leaving a single page up here in 2085.",
            duration_secs: 6.2,
        }],
        // Verbatim Pre-Boss Dialogue from `STAGE3_SPEC.md` Section 6
        StoryBeat::BossVex9Intro => &[
            DialogueLine {
                speaker: SpeakerId::Vex9,
                text: "TARGET IDENTIFIED: TEMPORAL ANOMALY \"LEVY.\" YOUR RIFT SIGNATURE IS IMPRESSIVE—FOR AN OBSOLETE MODEL.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Obsolete? You're the one hiding two miles up in a thunderstorm. Hand over that purple stone.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Vex9,
                text: "ANALYZING COMBAT STYLE... MATCHING VELOCITY. LET'S SEE IF THE 1700s CAN KEEP UP.",
                duration_secs: 5.0,
            },
        ],
        StoryBeat::BossVex9Defeated => &[DialogueLine {
            speaker: SpeakerId::Mina,
            text: "Volt Diamond secured—three down, one left! Cycle Volt for Chain-Lightning Buster & Volt Blink. Only Aegis Prime stands between you and home!",
            duration_secs: 6.4,
        }],
        // Stage 4: AEGIS PRIME — THE TEMPORAL FRACTURE (`STAGE4_SPEC.md` Section 6)
        StoryBeat::Stage4Intro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "This is it, Levy—Aegis Prime. Their temporal rig is redlining so hard reality's splitting in half up there.",
                duration_secs: 5.8,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Fascinating! Sensors detect 18th-century lumber floating at 1,400 feet! Strike Chrono Bells to shift eras—and do watch your gravity, sir!",
                duration_secs: 6.0,
            },
        ],
        StoryBeat::Stage4Relic1Ring => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Sarah's wedding band... gleaming right in the teeth of their upside-down fortress. I'm bringing this right back to her hand.",
            duration_secs: 6.4,
        }],
        StoryBeat::Stage4Relic2Wildflower => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "A pressed autumn wildflower from our creek... even 2085 couldn't crush the smell of home out of these petals.",
            duration_secs: 6.2,
        }],
        StoryBeat::Stage4Relic3Key => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "The iron key to our front porch door! Not much farther now—just one doorway left to break open.",
            duration_secs: 6.0,
        }],
        // Verbatim Pre-Boss Finale Dialogue (`STAGE4_SPEC.md` Section 6)
        StoryBeat::BossArchitectIntro => &[
            DialogueLine {
                speaker: SpeakerId::Architect,
                text: "FOUR ASPECTS RECLAIMED BY A RELIC OF FLESH AND IRON. AN IMPROBABLE OUTLIER.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "You stole my life for your little machine, and I just walked through fire, ice, and lightning to take it back.",
                duration_secs: 5.6,
            },
            DialogueLine {
                speaker: SpeakerId::Architect,
                text: "TIME BELONGS TO ORDER—NOT TO ONE MAN'S SENTIMENT. STEP INTO THE SINGULARITY AND BE ERASED.",
                duration_secs: 5.4,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "I'm going home to my family. Get out of my doorway.",
                duration_secs: 4.8,
            },
        ],
        StoryBeat::BossArchitectDefeated => &[DialogueLine {
            speaker: SpeakerId::Mina,
            text: "The Architect's down—all Five Diamonds are resonating! The Temporal Gate is stabilizing, Levy—go home!",
            duration_secs: 5.8,
        }],
        StoryBeat::PrologueIntro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Hey—you in the coat. You just fell out of a hole in the sky onto my roof. You alive?",
                duration_secs: 5.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Reckon so. Where's my horse? And what in God's name is that humming?",
                duration_secs: 4.6,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Greetings! I am Unit-04. The humming is the city: picture a mill wheel that never stops turning. And is armed.",
                duration_secs: 5.8,
            },
        ],
        StoryBeat::PrologueBroadcast => &[
            DialogueLine {
                speaker: SpeakerId::Architect,
                text: "CITIZENS OF SECTOR NINE. AN UNREGISTERED TEMPORAL ANOMALY HAS ENTERED THE UNDERCITY.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Architect,
                text: "IT CARRIES DIRECTORATE PROPERTY. SURRENDER IT AND YOUR RATION TIER RISES BY TWO. SHELTER IT AND YOU WILL BE CORRECTED.",
                duration_secs: 6.4,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "That voice in the sky means me, doesn't it.",
                duration_secs: 3.6,
            },
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Congratulations, cowboy. You're the most wanted man in the slums. Keep moving.",
                duration_secs: 4.8,
            },
        ],
        StoryBeat::PrologueMinaRoof => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "That rock in your arm is a Rift Diamond. There are four more, and the Directorate's sitting on every one.",
                duration_secs: 5.8,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Can they get me home? I've a wife and little ones waiting supper on me.",
                duration_secs: 4.8,
            },
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Maybe. First we get you through the slum gate. It's just ahead.",
                duration_secs: 4.4,
            },
        ],
        StoryBeat::PrologueRelicRibbon => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My girl's blue hair ribbon. She tied it to my saber for luck the morning I rode out. Came through the hole with me.",
            duration_secs: 6.4,
        }],
        StoryBeat::PrologueGatekeeper => &[
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Lockdown! The Directorate's gatekeepers have sealed the road out of the slums!",
                duration_secs: 4.4,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Then I'll unseal it.",
                duration_secs: 2.8,
            },
        ],
        StoryBeat::Foundry1Intro => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Freight lift's as far as I can get you. These are the smelter warrens, right under the Citadel.",
                duration_secs: 5.4,
            },
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Caution: the furnace vents exhale on a schedule. Every three point four seconds. I counted.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Like a blacksmith's bellows. I can walk past a bellows.",
                duration_secs: 3.8,
            },
        ],
        StoryBeat::Foundry1Overlook => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "See those stacks? The Forge Diamond's down in the main furnace. It powers the whole Citadel.",
                duration_secs: 5.4,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Then that's where I'm headed.",
                duration_secs: 2.8,
            },
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Through the foreman's crucible first. He runs these warrens, and he doesn't like visitors.",
                duration_secs: 5.2,
            },
        ],
        StoryBeat::Foundry1ForemanDoor => &[
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Thermal signature ahead. Large. Angry. Wearing a hard hat.",
                duration_secs: 4.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Patch me up, then. I'll knock first.",
                duration_secs: 3.0,
            },
        ],
        StoryBeat::Foundry1Lockdown => &[
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Lockdown! The Slag Foreman has sealed the crucible. His crew is coming in shifts!",
                duration_secs: 4.6,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Then I'll clock every one of 'em out.",
                duration_secs: 3.0,
            },
        ],
        StoryBeat::Foundry1Relic1Whistle => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "My boy's willow whistle. He blew it till his ma hid it in my saddlebag. Never thought I'd miss the racket.",
            duration_secs: 6.0,
        }],
        StoryBeat::Foundry1Relic2Letter => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "Sarah's letter. Read it so often the folds wore through. 'Come home before the first snow.' I'm trying, darlin'.",
            duration_secs: 6.4,
        }],
        StoryBeat::Foundry1Relic3Doll => &[DialogueLine {
            speaker: SpeakerId::Levy,
            text: "The corn-husk doll my girl made me for the road. Singed a little. Same as me.",
            duration_secs: 4.8,
        }],
        StoryBeat::Foundry1Cleared => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Foreman's crew is scrap. The Citadel's gate is through the crucible, and Vulcanus is waiting at the top.",
                duration_secs: 5.6,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "One furnace at a time.",
                duration_secs: 2.6,
            },
        ],
        StoryBeat::Foundry2Lift => &[
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "That freight lift runs straight up the core to the crown furnace. The Iron Legion rides it too.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Then they can get off at any floor they like. Quickest way down is over the side.",
                duration_secs: 4.6,
            },
        ],
        StoryBeat::Foundry2Gallery => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "You're above the slag line. Vulcanus keeps the Forge Diamond in his chest, two floors up.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "In his chest. Course he does.",
                duration_secs: 2.8,
            },
        ],
        StoryBeat::Foundry2Throne => &[
            DialogueLine {
                speaker: SpeakerId::Barnaby,
                text: "Core temperature is off my scale, and my scale is very optimistic. Full repair now, Levy.",
                duration_secs: 5.0,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Patch the dents, Barnaby. I'm going to collect some new ones.",
                duration_secs: 3.6,
            },
        ],
        StoryBeat::PrologueCleared => &[
            DialogueLine {
                speaker: SpeakerId::Mina,
                text: "Gate's open. Next stop's the Foundry Citadel: the Forge Diamond's burning in its furnace.",
                duration_secs: 5.2,
            },
            DialogueLine {
                speaker: SpeakerId::Levy,
                text: "Then let's go fetch it. The sooner I'm home, the sooner I can forget this place.",
                duration_secs: 4.8,
            },
        ],
    }
}

/// A level-placed area (LDtk `StoryTrigger`) that plays `beat` the first time Levy enters it
/// in a stage run. Levels put their story beats where the pacing has room for them.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct StoryTriggerZone {
    pub min: Vec2,
    pub max: Vec2,
    pub beat: StoryBeat,
}

impl StoryTriggerZone {
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
}

/// Message emitted by gameplay systems to trigger a Story Bible comms sequence.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryTriggerEvent(pub StoryBeat);

/// Live headless-safe dialogue queue & stage keepsake lore tracker.
#[derive(Resource, Debug, Default, Clone)]
pub struct StoryCommsState {
    pub current: Option<DialogueLine>,
    pub queue: VecDeque<DialogueLine>,
    pub elapsed_in_line: f32,
    pub active_beat: Option<StoryBeat>,
    pub triggered: HashSet<StoryBeat>,
    pub found_relics: [bool; 3],
}

impl StoryCommsState {
    /// Returns `true` while an active pre-boss confrontation monologue (`Vulcanus` or `Borealis`)
    /// is playing, pausing player & enemy combat until finished or skipped!
    pub fn is_boss_intro_active(&self) -> bool {
        self.current.is_some() && self.active_beat.is_some_and(StoryBeat::is_boss_intro)
    }

    /// Whether the comms on screen should duck the music (see [`StoryBeat::ducks_music`]).
    /// A line with no recorded beat ducks, as every dispatch used to.
    pub fn ducks_music(&self) -> bool {
        self.current.is_some() && self.active_beat.is_none_or(StoryBeat::ducks_music)
    }

    /// Whether Jump / Attack / Enter may advance the current line yet. During a boss intro a
    /// line must stay up [`BOSS_LINE_MIN_READ_SECS`] first, so a player still mashing from the
    /// approach can't skip the boss's speech unread. Tab / Select and the skip-all keys are
    /// deliberate and always work.
    pub fn gameplay_advance_allowed(&self) -> bool {
        !self.is_boss_intro_active() || self.elapsed_in_line >= BOSS_LINE_MIN_READ_SECS
    }

    /// Queues `beat` if it has not already played during this stage run.
    pub fn trigger(&mut self, beat: StoryBeat) -> bool {
        if !self.triggered.insert(beat) {
            return false;
        }
        match beat {
            StoryBeat::Relic1Compass
            | StoryBeat::Stage2Relic1Horn
            | StoryBeat::Stage3Relic1Cup
            | StoryBeat::Stage4Relic1Ring
            | StoryBeat::PrologueRelicRibbon
            | StoryBeat::Foundry1Relic1Whistle => self.found_relics[0] = true,
            StoryBeat::Relic2Portrait
            | StoryBeat::Stage2Relic2Handkerchief
            | StoryBeat::Stage3Relic2Horse
            | StoryBeat::Stage4Relic2Wildflower
            | StoryBeat::Foundry1Relic2Letter => self.found_relics[1] = true,
            StoryBeat::Relic3Locket
            | StoryBeat::Stage2Relic3Toy
            | StoryBeat::Stage3Relic3Journal
            | StoryBeat::Stage4Relic3Key
            | StoryBeat::Foundry1Relic3Doll => self.found_relics[2] = true,
            _ => {}
        }
        // High-priority Boss confrontation replaces any lingering chatter cleanly.
        if matches!(
            beat,
            StoryBeat::BossVulcanusIntro
                | StoryBeat::BossVulcanusDefeated
                | StoryBeat::BossBorealisIntro
                | StoryBeat::BossBorealisDefeated
                | StoryBeat::BossVex9Intro
                | StoryBeat::BossVex9Defeated
                | StoryBeat::BossArchitectIntro
                | StoryBeat::BossArchitectDefeated
                | StoryBeat::PrologueGatekeeper
                | StoryBeat::PrologueCleared
                | StoryBeat::Foundry1Lockdown
                | StoryBeat::Foundry1Cleared
        ) {
            self.current = None;
            self.queue.clear();
            self.elapsed_in_line = 0.0;
            self.active_beat = Some(beat);
        } else if self.current.is_none() {
            self.active_beat = Some(beat);
        }
        for &line in script_for_beat(beat) {
            self.queue.push_back(line);
        }
        if self.current.is_none() {
            self.pop_next();
        }
        true
    }

    pub fn pop_next(&mut self) {
        self.current = self.queue.pop_front();
        self.elapsed_in_line = 0.0;
        if self.current.is_none() {
            self.active_beat = None;
        }
    }

    /// Advances typewriter reveal immediately, or skips straight to the next comms line.
    pub fn advance_or_skip(&mut self) {
        let Some(line) = self.current else {
            return;
        };
        let total_chars = line.text.chars().count();
        let revealed = (self.elapsed_in_line * 62.0) as usize;
        if revealed + 4 < total_chars {
            self.elapsed_in_line = (total_chars as f32) / 62.0 + 0.05;
        } else {
            self.pop_next();
        }
    }

    pub fn skip_all(&mut self) {
        self.current = None;
        self.queue.clear();
        self.elapsed_in_line = 0.0;
        self.active_beat = None;
    }

    pub fn visible_text(&self) -> String {
        let Some(line) = self.current else {
            return String::new();
        };
        let count = ((self.elapsed_in_line * 62.0) as usize).max(1);
        line.text.chars().take(count).collect()
    }

    pub fn all_stage1_relics_found(&self) -> bool {
        self.found_relics.iter().all(|&b| b)
    }

    pub fn reset(&mut self) {
        self.current = None;
        self.queue.clear();
        self.elapsed_in_line = 0.0;
        self.active_beat = None;
        self.triggered.clear();
        self.found_relics = [false; 3];
    }
}

/// Plugin registering headless-safe Story Bible comms state and progression triggers.
pub struct StoryPlugin;

impl Plugin for StoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StoryCommsState>()
            .add_message::<StoryTriggerEvent>()
            .add_systems(OnEnter(AppState::Title), reset_story_on_title)
            .add_systems(OnEnter(AppState::Playing), trigger_stage_intro_once)
            .add_systems(Update, reset_story_on_stage_restart_or_switch)
            .add_systems(
                FixedUpdate,
                (
                    process_story_trigger_events,
                    fire_story_trigger_zones,
                    detect_sanctum_boss_comms,
                    tick_story_comms,
                )
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                Update,
                handle_comms_skip_input.run_if(in_state(AppState::Playing)),
            )
            .add_systems(Update, record_heard_dispatches);
    }
}

fn reset_story_on_title(mut comms: ResMut<StoryCommsState>) {
    comms.reset();
}

fn reset_story_on_stage_restart_or_switch(
    mut restarts: MessageReader<StageRestartEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    campaign: Res<CampaignState>,
    mut comms: ResMut<StoryCommsState>,
) {
    let switched = switches.read().last().map(|ev| ev.0);
    let restarted = restarts.read().next().is_some();
    if let Some(stage) = switched {
        let act = if stage == campaign.active_stage {
            campaign.active_act()
        } else {
            stage.acts().len() - 1
        };
        comms.reset();
        comms.trigger(intro_beat_for_act(stage, act));
    } else if restarted {
        comms.reset();
        comms.trigger(intro_beat_for_act(campaign.active_stage, campaign.active_act()));
    }
}

fn trigger_stage_intro_once(campaign: Res<CampaignState>, mut comms: ResMut<StoryCommsState>) {
    comms.trigger(intro_beat_for_act(campaign.active_stage, campaign.active_act()));
}

/// The dispatch that opens act `act` of `stage`.
fn intro_beat_for_act(stage: StageId, act: usize) -> StoryBeat {
    stage.act(act).intro_beat
}

fn process_story_trigger_events(
    mut events: MessageReader<StoryTriggerEvent>,
    mut comms: ResMut<StoryCommsState>,
) {
    for ev in events.read() {
        comms.trigger(ev.0);
    }
}

/// Plays a [`StoryTriggerZone`]'s beat when Levy is inside it (once per stage run: `trigger`
/// ignores beats that already played).
fn fire_story_trigger_zones(
    zones: Query<&StoryTriggerZone>,
    players: Query<&KinematicBody, With<Player>>,
    mut comms: ResMut<StoryCommsState>,
) {
    let Ok(body) = players.single() else {
        return;
    };
    for zone in &zones {
        if zone.contains(body.position) && !comms.triggered.contains(&zone.beat) {
            comms.trigger(zone.beat);
        }
    }
}

/// Fires the stage Boss confrontation as Levy crosses into the Boss Sanctum arena.
fn detect_sanctum_boss_comms(
    campaign: Res<CampaignState>,
    players: Query<&KinematicBody, With<Player>>,
    mut comms: ResMut<StoryCommsState>,
) {
    let Ok(body) = players.single() else {
        return;
    };
    // Designed levels start their boss beats from their lockdowns; only the hand-built levels
    // have a sanctum x.
    let Some((threshold_x, boss_beat)) = campaign.active_act_meta().sanctum else {
        return;
    };
    if body.position.x >= threshold_x {
        comms.trigger(boss_beat);
    }
}

fn tick_story_comms(fixed_time: Res<Time<Fixed>>, mut comms: ResMut<StoryCommsState>) {
    let Some(line) = comms.current else {
        return;
    };
    comms.elapsed_in_line += fixed_time.delta_secs();
    if comms.elapsed_in_line >= line.duration_secs {
        comms.pop_next();
    }
}

fn handle_comms_skip_input(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    gamepads: Query<&Gamepad>,
    mut comms: ResMut<StoryCommsState>,
) {
    if comms.current.is_none() {
        return;
    }
    let boss_intro = comms.is_boss_intro_active();
    let skip_all_pressed = boss_intro
        && (keys
            .as_deref()
            .is_some_and(|k| k.just_pressed(KeyCode::Escape))
            || gamepads.iter().any(|gp| {
                gp.just_pressed(GamepadButton::Start) || gp.just_pressed(GamepadButton::Select)
            }));
    if skip_all_pressed {
        comms.skip_all();
        return;
    }

    // Enter, Space and A are also gameplay or menu buttons, so they only advance once the
    // line has had time to be read (see `gameplay_advance_allowed`).
    let gameplay_ok = comms.gameplay_advance_allowed();
    let key_advance = keys.as_deref().is_some_and(|k| {
        k.just_pressed(KeyCode::Tab)
            || (gameplay_ok && k.just_pressed(KeyCode::Enter))
            || (boss_intro && gameplay_ok && k.just_pressed(KeyCode::Space))
    });
    let pad_advance = gamepads.iter().any(|gp| {
        gp.just_pressed(GamepadButton::Select)
            || (boss_intro && gameplay_ok && gp.just_pressed(GamepadButton::South))
    });
    if key_advance || pad_advance {
        comms.advance_or_skip();
    }
}
