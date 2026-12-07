//! Enemy AI roster (Rogue Striker, Iron Brawler, Plasma Arcanist, Shadow Assassin,
//! and End-of-Level Boss *IRON TITAN: VULCANUS*), Lockdown Ambush Arenas with laser
//! energy gates, Wall Turrets, spike hazards, Smash Blast-Zone KOs, and Enemy HP KOs.
//!
//! Completely decoupled from rendering (`MinimalPlugins`-safe).

use std::collections::HashSet;
use std::time::Duration;

use bevy::prelude::*;

use crate::combat::{
    AttachedHitbox, CombatHitEvent, CombatPostPhysicsSystems, CombatPrePhysicsSystems,
    CombatVisualEvent, ComboTracker, DamagePercent, DualSidedHitbox, Hitbox, Hitstop, Hitstun,
    Hurtbox, Invulnerable, KnockbackWeight, LaunchTrail, LaunchTumble, OverdriveResonance,
    StageRunTimer, StunImmunity, SuperArmor, Team,
};
use crate::combat::{BreakerArtState, BreakerGauge, Grabbed, moveset::GAUGE_PER_KO};
use crate::physics::{
    ArenaTransitHazard, BossGravityOverride, BreakableWall, CheckpointBeacon, CollectibleItem,
    CollectibleKind, DynamicBossPlatform, ElevatorShaft, HazardBeamPhase, KinematicBody,
    LOCKDOWN_SLAM_KO_SPEED, LightningStrikeHazard, LightningStrikePhase, LockdownBarrier,
    MovementEvent, MovementFxKind, MovementState, OneWayPlatform, PhaseEra, PhysicsSystems,
    PlayerIntent, RunawaySnowmobile, SingularityWell, SlopeSegment, SnowmobileCheckpointState,
    SnowmobileDismountZone, SnowmobileRider, SnowmobileSpawn, SolidRect, SpikeHazard,
    TimedHazardBeam, WallSlamKillEvent, WorldEra,
};
use crate::player::{DEFAULT_PLAYER_SPAWN, Player};
use crate::state::{
    AppState, AspectDiamond, CampaignState, CheckpointRetryEvent, GameStateCommand, PlayerStocks,
    StageId, StageRestartEvent, StageSwitchEvent,
};
use crate::story::{
    StoryBeat, StoryCommsState, StoryTriggerEvent, act_relic_beat, act_relic_names,
    relic_slot_by_order, stage_relic_index_for_x,
};

/// Respawn delay in seconds after knocking an endless arena fighter into a Smash blast zone.
pub const ENEMY_KO_RESPAWN_SECS: f32 = 3.0;

/// Enemy fighter archetype (4 regular enemy kits + towering End-of-Level Titan Boss).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyArchetype {
    /// Agile fast-mover rendered with baked Rogue sprite sheets.
    LightStriker,
    /// Heavy bruiser rendered with baked Barbarian sprite sheets (cleave + seismic ground stomp).
    HeavyBrawler,
    /// Ranged arcane zoner rendered with baked Mage sprite sheets (aimed plasma orbs + phase blink).
    ArcaneZoner,
    /// High-speed ambush hunter rendered with baked Hooded Rogue sprite sheets (shadow dash-through + dive).
    ShadowAssassin,
    /// Towering 144px Stage 1 Boss (*IRON TITAN: VULCANUS*) with 2-phase melee & shockwave kit.
    FoundryBoss,
    /// Towering 144px Stage 2 Boss (*SUB-ZERO WARDEN: BOREALIS*) guarding the Stasis Diamond.
    CryoBoss,
    /// Sleek hyper-agile Stage 3 Rival Boss (*DIRECTORATE ACE: VEX-9*) guarding the Volt Diamond.
    VoltBoss,
    /// Towering 144px Final Campaign Boss (*THE ARCHITECT*) commanding 3 phases & Boss Echoes!
    ArchitectBoss,
}

impl EnemyArchetype {
    pub fn is_boss(self) -> bool {
        matches!(
            self,
            EnemyArchetype::FoundryBoss
                | EnemyArchetype::CryoBoss
                | EnemyArchetype::VoltBoss
                | EnemyArchetype::ArchitectBoss
        )
    }

    pub fn display_name(self) -> &'static str {
        match self {
            EnemyArchetype::LightStriker => "STRIDER DRONE (MK-II)",
            EnemyArchetype::HeavyBrawler => "SLAG ENFORCER",
            EnemyArchetype::ArcaneZoner => "ARC WEAVER",
            EnemyArchetype::ShadowAssassin => "PHANTOM INTERCEPTOR",
            EnemyArchetype::FoundryBoss => "IRON TITAN: VULCANUS",
            EnemyArchetype::CryoBoss => "SUB-ZERO WARDEN: BOREALIS",
            EnemyArchetype::VoltBoss => "DIRECTORATE ACE: VEX-9",
            EnemyArchetype::ArchitectBoss => "THE ARCHITECT",
        }
    }

    pub fn move_speed(self) -> f32 {
        match self {
            EnemyArchetype::LightStriker => 185.0,
            EnemyArchetype::HeavyBrawler => 105.0,
            EnemyArchetype::ArcaneZoner => 118.0,
            EnemyArchetype::ShadowAssassin => 215.0,
            EnemyArchetype::FoundryBoss => 126.0,
            EnemyArchetype::CryoBoss => 148.0,
            EnemyArchetype::VoltBoss => 235.0,
            EnemyArchetype::ArchitectBoss => 165.0,
        }
    }

    pub fn attack_range(self) -> f32 {
        match self {
            EnemyArchetype::LightStriker => 42.0,
            EnemyArchetype::HeavyBrawler => 54.0,
            EnemyArchetype::ArcaneZoner => 260.0,
            EnemyArchetype::ShadowAssassin => 165.0,
            EnemyArchetype::FoundryBoss => 78.0,
            EnemyArchetype::CryoBoss => 86.0,
            EnemyArchetype::VoltBoss => 92.0,
            EnemyArchetype::ArchitectBoss => 104.0,
        }
    }

    pub fn telegraph_secs(self) -> f32 {
        match self {
            EnemyArchetype::LightStriker => 0.34,
            EnemyArchetype::HeavyBrawler => 0.52,
            EnemyArchetype::ArcaneZoner => 0.48,
            EnemyArchetype::ShadowAssassin => 0.30,
            EnemyArchetype::FoundryBoss => 0.48,
            EnemyArchetype::CryoBoss => 0.44,
            EnemyArchetype::VoltBoss => 0.40,
            EnemyArchetype::ArchitectBoss => 0.45,
        }
    }

    pub fn half_extents(self) -> Vec2 {
        match self {
            EnemyArchetype::LightStriker => Vec2::new(10.0, 18.0),
            EnemyArchetype::HeavyBrawler => Vec2::new(12.0, 19.0),
            EnemyArchetype::ArcaneZoner => Vec2::new(10.0, 18.0),
            EnemyArchetype::ShadowAssassin => Vec2::new(10.0, 18.0),
            EnemyArchetype::FoundryBoss | EnemyArchetype::CryoBoss => Vec2::new(20.0, 30.0),
            EnemyArchetype::ArchitectBoss => Vec2::new(20.0, 32.0),
            EnemyArchetype::VoltBoss => Vec2::new(12.0, 20.0),
        }
    }

    pub fn max_hp(self) -> f32 {
        match self {
            EnemyArchetype::LightStriker => 42.0,
            EnemyArchetype::HeavyBrawler => 78.0,
            EnemyArchetype::ArcaneZoner => 38.0,
            EnemyArchetype::ShadowAssassin => 44.0,
            EnemyArchetype::FoundryBoss => 240.0,
            EnemyArchetype::CryoBoss => 320.0,
            EnemyArchetype::VoltBoss => 300.0,
            EnemyArchetype::ArchitectBoss => 420.0,
        }
    }
}

/// Finite state machine for stage, ambush, and boss AI fighters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnemyAiState {
    Patrol,
    Chase,
    /// Clear visual telegraph before striking so the player can punish/counter.
    Telegraph {
        remaining: f32,
    },
    Attacking {
        remaining: f32,
    },
    Recovery {
        remaining: f32,
    },
}

/// Real combat health bar for enemies & the End Boss (runs alongside Smash `%` knockback scaling!).
#[derive(Component, Debug, Clone, Copy)]
pub struct EnemyHealth {
    pub current: f32,
    pub max: f32,
}

impl EnemyHealth {
    pub fn new(max: f32) -> Self {
        Self { current: max, max }
    }

    pub fn ratio(&self) -> f32 {
        (self.current / self.max.max(1.0)).clamp(0.0, 1.0)
    }
}

/// End-of-Level Boss state tracking 2-phase (Stages 1–3) & 3-phase (Stage 4 Architect)
/// progression, locked laser aim, arena containment, gravity cycles, and Boss Echoes!
///
/// Every boss is [`SuperArmor`]ed: it can't be grabbed, launched by the Up-tilt or juggled.
#[derive(Component, Debug, Clone, Copy)]
#[require(SuperArmor)]
pub struct BossState {
    pub phase: u8,
    pub enraged_triggered: bool,
    pub phase3_triggered: bool,
    pub pattern_step: u8,
    pub arena_min_x: f32,
    pub arena_max_x: f32,
    pub slam_pending: bool,
    /// Aiming vector locked when Phase 2 laser/volley telegraph begins so dodging warning lines is 100% fair!
    pub locked_aim_dir: Vec2,
    /// Remaining hits in VEX-9's Phase 2 Triple Blink-Strike sequence (`3 -> 0`).
    pub blink_combo_remaining: u8,
    /// Architect Phase 1 periodic arena era-shift timer (`6.0s` -> `0.6s` warning chime -> flip!).
    pub era_snap_timer: f32,
    pub era_warn_timer: f32,
    /// Architect Phase 2 periodic Gravity Inversion cycle (`10.0s` interval + `0.7s` golden wave warning).
    pub gravity_cycle_timer: f32,
    pub gravity_warn_timer: f32,
    pub gravity_inverted_active: bool,
    /// Architect Phase 2 Boss Hologram Echo rotation index (`0=Vulcanus, 1=Borealis, 2=Vex-9`).
    pub echo_index: u8,
    /// Count of Boss Hologram Echoes summoned during this encounter.
    pub echoes_spawned: u32,
    /// Rapid combo hit counter within `< 1.2s` continuous hit window (triggers breakout at `>= 7`).
    pub combo_hits: u32,
    /// Accumulated combo damage within `< 1.2s` continuous hit window (triggers breakout at `>= 45%`).
    pub combo_damage: f32,
    /// Remaining continuous combo window (`1.2s` refreshed on each hit; resets counters on expiry).
    pub combo_window_timer: f32,
    /// Visual gleaming white-gold Super-Armor Breakout flash timer.
    pub breakout_flash_timer: f32,
    /// Cooldown preventing back-to-back Super-Armor Breakouts.
    pub breakout_cooldown: f32,
    /// VEX-9 multi-angle blink selector (`0=Back-Slash`, `1=Overhead Dive-Kick`, `2=Cross-Arena Dash`).
    pub blink_angle_mode: u8,
    /// Locked target position flashed by VEX-9's `0.28s` BlinkReticle before teleporting.
    pub blink_target_pos: Vec2,
    /// Continuous levitation weave phase for Stage 4 Boss *THE ARCHITECT*.
    pub hover_phase: f32,
    /// Interval timer spawning [`FreezingFloorZone`] trails during *BOREALIS*'s Frost-Dash.
    pub frost_trail_timer: f32,
}

impl BossState {
    pub fn new(arena_min_x: f32, arena_max_x: f32) -> Self {
        Self {
            phase: 1,
            enraged_triggered: false,
            phase3_triggered: false,
            pattern_step: 0,
            arena_min_x,
            arena_max_x,
            slam_pending: false,
            locked_aim_dir: -Vec2::X,
            blink_combo_remaining: 0,
            era_snap_timer: 5.5,
            era_warn_timer: 0.0,
            gravity_cycle_timer: 10.0,
            gravity_warn_timer: 0.0,
            gravity_inverted_active: false,
            echo_index: 0,
            echoes_spawned: 0,
            combo_hits: 0,
            combo_damage: 0.0,
            combo_window_timer: 0.0,
            breakout_flash_timer: 0.0,
            breakout_cooldown: 0.0,
            blink_angle_mode: 0,
            blink_target_pos: Vec2::ZERO,
            hover_phase: 0.0,
            frost_trail_timer: 0.0,
        }
    }
}

/// Seconds a boss spawned by its lockdown stands its ground, facing Levy, before its first
/// attack (counted after its intro monologue): time for the BOSS LOCKDOWN banner to land.
pub const BOSS_ENGAGE_HOLD_SECS: f32 = 1.6;

/// A boss that has just been spawned by its lockdown and is still squaring up to Levy (see
/// [`BOSS_ENGAGE_HOLD_SECS`]). It can be hit, but does not move or attack until this runs out.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BossEngageHold {
    pub remaining: f32,
}

/// A level's own roster for an [`ElevatorShaft`] ride, read from the LDtk entity's `title`,
/// `wave1` and `wave2` fields. A shaft without one plays the Orbital Spire's original ambush.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct LiftAmbushPlan {
    /// Banner name for the ride, e.g. `CORE LIFT`.
    pub title: String,
    /// Up to three enemies per wave, spawned at 16 % and 56 % of the climb.
    pub waves: [Vec<EnemyArchetype>; 2],
}

impl LiftAmbushPlan {
    /// Where the `i`th enemy of a wave appears, relative to the deck's centre and top: on the
    /// left shelf, the right shelf (`shelf_x` from the centre), then the deck itself.
    pub fn slot_offset(i: usize, shelf_x: f32) -> Vec2 {
        match i % 3 {
            0 => Vec2::new(-shelf_x, 98.0),
            1 => Vec2::new(shelf_x, 98.0),
            _ => Vec2::new(0.0, 28.0),
        }
    }
}

/// An enemy spawned by a lift ambush, so a ride that is reset (Levy lost a stock mid-climb)
/// can clear the riders it brought before boarding again.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiftAmbusher {
    pub shaft: Entity,
}

/// Rapid hits inside one combo window that make a boss break out of a combo (Super-Armor Breakout).
pub const BOSS_BREAKOUT_HITS: u32 = 7;
/// Combo damage inside one combo window that makes a boss break out of a combo.
pub const BOSS_BREAKOUT_DAMAGE: f32 = 45.0;
/// Rolling combo window: refreshed by every hit, the combo counters reset once it runs out.
pub const BOSS_COMBO_WINDOW_SECS: f32 = 1.2;
/// Breakout pressure at which the armor-strain telegraph appears (steady white-gold rim + ring).
pub const BREAKOUT_WARNING_PRESSURE: f32 = 0.5;
/// Breakout pressure at which the telegraph goes critical: one more solid hit breaks the armor.
pub const BREAKOUT_CRITICAL_PRESSURE: f32 = 0.8;

/// How close a boss is to a Super-Armor Breakout, `0..=1`: the larger of the hit share
/// (`combo_hits / 7`) and the damage share (`combo_damage / 45`) of the current combo window,
/// and `0` once that window has run out (the counters are stale and reset on the next hit).
///
/// `1.0` is exactly where the breakout fires; the telegraph (boss rim, crack ring, HUD meter and
/// critical tick) reads this, so the build-up is visible before the boss blasts Levy away.
pub fn breakout_pressure(boss: &BossState) -> f32 {
    if boss.combo_window_timer <= 0.0 {
        return 0.0;
    }
    let hit_share = boss.combo_hits as f32 / BOSS_BREAKOUT_HITS as f32;
    let damage_share = boss.combo_damage.max(0.0) / BOSS_BREAKOUT_DAMAGE;
    hit_share.max(damage_share).clamp(0.0, 1.0)
}

/// Telegraph band of a boss's [`breakout_pressure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArmorStrainBand {
    /// Below [`BREAKOUT_WARNING_PRESSURE`]: no telegraph.
    Calm,
    /// [`BREAKOUT_WARNING_PRESSURE`] up to [`BREAKOUT_CRITICAL_PRESSURE`]: the armor is straining.
    Warning,
    /// [`BREAKOUT_CRITICAL_PRESSURE`] and above: the next hit will most likely break it.
    Critical,
}

impl ArmorStrainBand {
    pub fn from_pressure(pressure: f32) -> Self {
        if pressure >= BREAKOUT_CRITICAL_PRESSURE {
            Self::Critical
        } else if pressure >= BREAKOUT_WARNING_PRESSURE {
            Self::Warning
        } else {
            Self::Calm
        }
    }
}

/// Sent (in `FixedUpdate`) when a hit pushes a boss into a higher [`ArmorStrainBand`] without
/// breaking out yet. Audio plays the critical tick from it; nothing in the simulation reacts.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct BossArmorStrainEvent {
    pub boss: Entity,
    pub pos: Vec2,
    pub band: ArmorStrainBand,
    pub pressure: f32,
}

/// Tall crystalline ice wall summoned by Stage 2 Boss *BOREALIS*.
/// Blocks movement & uncharged Buster shots (real [`SolidRect`] & Smash wall-bounce surface);
/// shatters explosively into frost shards on Charged Buster, heavy Smash attacks, or Forge Diamond!
#[derive(Component, Debug, Clone, Copy)]
pub struct BreakableIceWall {
    pub owner: Entity,
    pub center: Vec2,
    pub half_extents: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub lifetime: f32,
}

/// Temporary (`3.5s`) freezing ice floor trail left behind by *BOREALIS*'s Sliding Frost-Dash.
/// Enforces low-traction frost physics and deals light frost-tick damage if Levy lingers grounded.
#[derive(Component, Debug, Clone, Copy)]
pub struct FreezingFloorZone {
    pub min_x: f32,
    pub max_x: f32,
    pub floor_y: f32,
    pub lifetime: f32,
    pub tick_timer: f32,
}

/// Telegraphed ceiling icicle spawned by *BOREALIS*'s Ceiling Icicle Barrage (`0.55s` glint
/// telegraph at ceiling before plunging downward to shatter on impact!).
#[derive(Component, Debug, Clone, Copy)]
pub struct FallingIcicle {
    pub owner: Entity,
    pub pos: Vec2,
    pub floor_y: f32,
    pub telegraph_timer: f32,
    pub falling: bool,
    pub velocity_y: f32,
}

/// Translucent electric-violet Holographic Decoy Clone spawned by Stage 3 Boss *VEX-9*.
/// Executes a delayed diagonal slash before dissipating into electric sparks on hit or after `1.4s`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Vex9DecoyClone {
    pub owner: Entity,
    pub pos: Vec2,
    pub facing: f32,
    pub slash_delay: f32,
    pub slashed: bool,
    pub lifetime: f32,
}

/// Translucent crimson-gold Boss Hologram Echo summoned by THE ARCHITECT in Phase 2,
/// reusing existing baked boss sprite sheets (`Vulcanus`, `Borealis`, `Vex-9`) for one signature cameo attack!
#[derive(Component, Debug, Clone, Copy)]
pub struct BossHologramEcho {
    pub source: EnemyArchetype,
    pub owner: Entity,
    pub pos: Vec2,
    pub velocity: Vec2,
    pub facing: f32,
    pub telegraph_timer: f32,
    pub attack_fired: bool,
    pub lifetime: f32,
    pub arena_min_x: f32,
    pub arena_max_x: f32,
}

/// Delayed ground-rune Arcane / Stasis Cryo / Volt Storm-Call Pillar Eruption.
#[derive(Component, Debug, Clone)]
pub struct PendingArcanePillar {
    pub owner: Entity,
    pub pos: Vec2,
    pub timer: f32,
    pub is_cryo: bool,
    pub is_volt: bool,
}

/// Arena / stage AI fighter component.
#[derive(Component, Debug, Clone)]
pub struct EnemyFighter {
    pub archetype: EnemyArchetype,
    pub home_pos: Vec2,
    pub state: EnemyAiState,
    pub jump_cooldown: f32,
    pub special_cooldown: f32,
    /// Distinguishes active attack variants:
    /// - `0` = primary melee slash / cleave
    /// - `1` = seismic stomp / boss tremor slam
    /// - `2` = arcane orb / boss forge volley
    /// - `3` = shadow dash-through / boss bull-rush
    /// - `4` = Rogue Striker 2nd combo cross-slash (`jab_2`)
    /// - `5` = Rogue Striker backstep evade roll (`dodge_back`)
    /// - `6` = Iron Brawler & Vulcanus 360° Whirlwind Greataxe Spin (`sword_spin`)
    /// - `7` = Plasma Arcanist Arcane Pillar Eruption (`up_tilt`)
    /// - `8` = Shadow Assassin Smoke Backflip + Kunai throw (`dodge_back`)
    pub attack_variant: u8,
    /// Alternates signature enemy moves so encounters stay varied & rhythmic.
    pub pattern_counter: u8,
    /// `true` for endless sparring fighters (3s respawn), `false` for stage/ambush/boss progression.
    pub respawns: bool,
    /// Optional explicit horizontal patrol bounds (`(min_x, max_x)`) for lockdown rooms & islands.
    pub leash_bounds: Option<(f32, f32)>,
    /// Seconds a pursuer has been unable to see Levy; it gives up and walks home at
    /// [`PURSUIT_GIVE_UP_SECS`].
    pub lost_sight_timer: f32,
    /// Seconds a pursuer has been pushing forward without moving (wall, lip, missed jump).
    pub stuck_timer: f32,
    /// While positive the pursuer has given up on a blocked route and holds its ground.
    pub hold_timer: f32,
    /// X position at the end of the previous AI tick, for stuck detection.
    pub last_x: f32,
}

impl EnemyFighter {
    pub fn new(archetype: EnemyArchetype, home_pos: Vec2) -> Self {
        Self {
            archetype,
            home_pos,
            state: EnemyAiState::Patrol,
            jump_cooldown: 0.0,
            special_cooldown: 0.75,
            attack_variant: 0,
            pattern_counter: 0,
            respawns: true,
            leash_bounds: None,
            lost_sight_timer: 0.0,
            stuck_timer: 0.0,
            hold_timer: 0.0,
            last_x: home_pos.x,
        }
    }

    /// True while winding up or swinging: the states that hold an attack token.
    pub fn is_attacking(&self) -> bool {
        matches!(
            self.state,
            EnemyAiState::Telegraph { .. } | EnemyAiState::Attacking { .. }
        )
    }

    pub fn is_telegraphing(&self) -> bool {
        matches!(self.state, EnemyAiState::Telegraph { .. })
    }
}

/// Lifecycle phase of a [`LockdownEncounter`] ambush or boss chamber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncounterPhase {
    Idle,
    Active,
    Cleared,
}

/// Multi-wave Lockdown Ambush Arena or Boss Chamber that traps the player inside glowing
/// laser [`LockdownGate`] barriers until all waves (or the Boss) are defeated!
#[derive(Component, Debug, Clone)]
pub struct LockdownEncounter {
    pub id: u32,
    pub title: String,
    pub is_boss: bool,
    pub trigger_x: f32,
    pub min_x: f32,
    pub max_x: f32,
    pub floor_y: f32,
    pub arena_center: Vec2,
    pub spawn_right_gate: bool,
    pub waves: Vec<Vec<(EnemyArchetype, Vec2)>>,
    pub current_wave: usize,
    pub phase: EncounterPhase,
    pub active_enemies: Vec<Entity>,
    pub gate_entities: Vec<Entity>,
}

/// A lockdown gate's inner face sits this far inside the encounter zone's edge
/// (`min_x + 16` / `max_x - 16`): where the original 16 px gates' inner faces were, so the
/// arena floor is unchanged.
pub const LOCKDOWN_GATE_INSET: f32 = 16.0;
/// Gate collider thickness. The extra width over the old 16 px gate grows outward, away from
/// the arena, and keeps Levy's grab from reaching an enemy on the far side.
pub const LOCKDOWN_GATE_THICKNESS: f32 = 48.0;
/// How far a gate reaches above the arena floor. The old 280 px gate was only ~100 px above the
/// high ledges arenas perch enemies on (floor + 180..206), and Levy's jump, double jump and
/// Up-B rise ~230 px, so fighters went over the top and landed outside.
pub const LOCKDOWN_GATE_REACH: f32 = 720.0;
/// How far a gate reaches below `floor_y`, so a deck sitting a little under it leaves no gap.
pub const LOCKDOWN_GATE_FOOTING: f32 = 32.0;

impl LockdownEncounter {
    pub fn total_waves(&self) -> usize {
        self.waves.len().max(1)
    }

    /// Collider of the left gate (always present while the lockdown is up).
    pub fn left_gate_rect(&self) -> SolidRect {
        let inner = self.min_x + LOCKDOWN_GATE_INSET;
        SolidRect::from_min_max(
            Vec2::new(inner - LOCKDOWN_GATE_THICKNESS, self.floor_y - LOCKDOWN_GATE_FOOTING),
            Vec2::new(inner, self.floor_y + LOCKDOWN_GATE_REACH),
        )
    }

    /// Collider of the right gate, if this encounter closes one.
    pub fn right_gate_rect(&self) -> Option<SolidRect> {
        self.spawn_right_gate.then(|| {
            let inner = self.max_x - LOCKDOWN_GATE_INSET;
            SolidRect::from_min_max(
                Vec2::new(inner, self.floor_y - LOCKDOWN_GATE_FOOTING),
                Vec2::new(inner + LOCKDOWN_GATE_THICKNESS, self.floor_y + LOCKDOWN_GATE_REACH),
            )
        })
    }
}

/// Glowing physical laser energy barrier spawned by an active [`LockdownEncounter`].
#[derive(Component, Debug, Clone, Copy)]
pub struct LockdownGate {
    pub encounter_id: u32,
    pub is_boss: bool,
    /// The arena floor the gate stands on (its collider also reaches
    /// [`LOCKDOWN_GATE_FOOTING`] below it, out of sight in the deck).
    pub floor_y: f32,
}

/// A fighter sealed into an active lockdown: Levy when he closes it, every wave enemy, and any
/// enemy standing inside the arena while it is up. [`contain_lockdown_arena_fighters`] keeps
/// it between the gates until the lockdown ends.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockdownSealed {
    pub encounter: Entity,
}

/// Live HUD & camera coordination resource for active Lockdown Ambush rooms & Boss Fights.
#[derive(Resource, Debug, Clone, Default)]
pub struct EncounterStatus {
    pub active_title: Option<String>,
    pub is_boss: bool,
    pub boss_phase: u8,
    pub boss_climax_active: bool,
    pub finale_ko_slowmo_timer: f32,
    pub current_wave: usize,
    pub total_waves: usize,
    pub enemies_remaining: usize,
    pub camera_lock_center: Option<Vec2>,
    pub banner_text: String,
    pub banner_timer: f32,
    /// Brief dramatic delay (`1.15s` / `1.65s` finale) after defeating the Boss before Victory/Ending.
    pub victory_delay_timer: Option<f32>,
}

/// Active player progression checkpoint updated automatically when advancing through the stage.
#[derive(Resource, Debug, Clone, Copy)]
pub struct PlayerCheckpoint(pub Vec2);

impl Default for PlayerCheckpoint {
    fn default() -> Self {
        Self(DEFAULT_PLAYER_SPAWN)
    }
}

/// Wall-mounted Mega Man shaft turret that telegraphs and fires plasma bolts,
/// rewarding Buster shots (`SPEC.MD` Section 6 Zone B).
#[derive(Component, Debug, Clone)]
pub struct WallTurret {
    pub home_pos: Vec2,
    /// Firing direction (`+1.0` right, `-1.0` left).
    pub facing: f32,
    pub fire_timer: f32,
    pub fire_interval: f32,
    pub telegraph_secs: f32,
    pub hp_threshold: f32,
    pub disabled_timer: f32,
}

impl WallTurret {
    pub fn new(home_pos: Vec2, facing: f32) -> Self {
        Self {
            home_pos,
            facing: if facing < 0.0 { -1.0 } else { 1.0 },
            fire_timer: 1.6,
            fire_interval: 2.3,
            telegraph_secs: 0.45,
            hp_threshold: 7.0,
            disabled_timer: 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.disabled_timer <= 0.0
    }

    pub fn is_telegraphing(&self) -> bool {
        self.is_active() && self.fire_timer <= self.telegraph_secs
    }
}

/// Enemy energy bolt fired by a [`WallTurret`], [`EnemyArchetype::ArcaneZoner`],
/// [`EnemyArchetype::FoundryBoss`] ground shockwave, or [`EnemyArchetype::CryoBoss`] frost wave.
#[derive(Component, Debug, Clone, Copy)]
pub struct TurretProjectile {
    pub velocity: Vec2,
    /// True when fired by a Plasma Arcanist mage (renders vivid violet-magenta arcane energy).
    pub is_arcane: bool,
    /// True when fired as a Boss ground-skimming molten shockwave (glides across deck).
    pub is_magma_wave: bool,
    /// True when fired by Sub-Zero Warden Borealis (renders glacial frost-blue energy).
    pub is_cryo_wave: bool,
    /// True when fired by Directorate Ace VEX-9 (renders electric-violet Twin Arc Waves).
    pub is_volt_wave: bool,
    /// True when fired by Final Boss THE ARCHITECT (renders blazing crimson-gold Orbital Prism beams).
    pub is_golden_lance: bool,
}

/// Smash Arena blast-zone volume (`min..=max`); leaving triggers a KO flash, SFX, and respawn.
#[derive(Component, Debug, Clone, Copy)]
pub struct BlastZone {
    pub min: Vec2,
    pub max: Vec2,
    pub arena_center: Vec2,
}

impl BlastZone {
    pub fn contains(&self, pos: Vec2) -> bool {
        pos.x >= self.min.x && pos.x <= self.max.x && pos.y >= self.min.y && pos.y <= self.max.y
    }

    /// Classifies which edge of the blast zone `pos` crossed for directional KO flash beams.
    pub fn crossed_edge(&self, pos: Vec2) -> BlastEdge {
        if pos.x > self.max.x {
            BlastEdge::Right
        } else if pos.x < self.min.x {
            BlastEdge::Left
        } else if pos.y > self.max.y {
            BlastEdge::Top
        } else {
            BlastEdge::Bottom
        }
    }
}

/// Edge of the [`BlastZone`] where a Smash KO occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlastEdge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Screen KO reach: how far a launch has to carry a fighter from where it was hit, while it is
/// still in hitstun, to count as a KO. One screen sideways, a bit more than one screen up or down.
/// It only applies in open stage sections: lockdown arenas have their gates and blast zones.
pub const SCREEN_KO_REACH: Vec2 = Vec2::new(640.0, 400.0);
/// Levy's screen KO reach is this much longer than an enemy's.
pub const PLAYER_SCREEN_KO_SCALE: f32 = 1.15;

/// Which way a launch from `origin` has left the screen-KO reach (scaled by `scale`), if it has.
pub fn screen_ko_edge(origin: Vec2, pos: Vec2, scale: f32) -> Option<BlastEdge> {
    let d = pos - origin;
    let reach = SCREEN_KO_REACH * scale;
    if d.y > reach.y {
        Some(BlastEdge::Top)
    } else if d.y < -reach.y {
        Some(BlastEdge::Bottom)
    } else if d.x > reach.x {
        Some(BlastEdge::Right)
    } else if d.x < -reach.x {
        Some(BlastEdge::Left)
    } else {
        None
    }
}

/// How far along a launch is toward its screen KO, from 0 (just hit) to 1 (KO).
pub fn screen_ko_progress(origin: Vec2, pos: Vec2, scale: f32) -> f32 {
    let d = (pos - origin).abs() / (SCREEN_KO_REACH * scale);
    d.x.max(d.y).clamp(0.0, 1.0)
}

/// Continuous hitstun an enemy can be held in before it breaks free.
pub const STUNLOCK_BREAK_SECS: f32 = 2.4;
/// How long an enemy that broke free ignores hitstun.
pub const STUNLOCK_BREAK_ARMOR_SECS: f32 = 1.0;
/// A gap in hitstun longer than this starts a new chain.
pub const STUNLOCK_CHAIN_GRACE_SECS: f32 = 0.30;
/// The break-free shockwave pushes Levy back if he is this close.
pub const STUNLOCK_BREAK_PUSH_RADIUS: f32 = 84.0;

/// Stage enemies notice Levy within this radius: it covers the whole 640x360 screen around him.
pub const STAGE_AGGRO_RADIUS: f32 = 480.0;
/// Once on the hunt, a stage enemy pursues up to a screen width either side of its post.
pub const PURSUIT_LEASH: f32 = 640.0;
/// A pursuer that has lost sight of Levy for this long gives up and walks back to its post.
pub const PURSUIT_GIVE_UP_SECS: f32 = 3.5;
/// At most this many regular enemies wind up or swing at Levy at the same time; the rest
/// close in to striking distance and wait their turn.
pub const MAX_ACTIVE_ATTACKERS: usize = 2;
/// Widest gap a pursuing enemy will jump (its jump carries well past this).
pub const ENEMY_GAP_JUMP_MAX: f32 = 84.0;
/// Highest wall lip or ledge a pursuing enemy will jump up onto.
pub const ENEMY_STEP_UP_MAX: f32 = 66.0;
/// Take-off speed of a pursuit jump (apex ~82 px under standard gravity).
pub const ENEMY_PURSUIT_JUMP_VY: f32 = 440.0;
/// Seconds of pushing without moving before a pursuer tries a hop, and before it gives up.
pub const ENEMY_STUCK_HOP_SECS: f32 = 0.45;
pub const ENEMY_STUCK_GIVE_UP_SECS: f32 = 1.5;

/// What a grounded pursuer should do about the floor and walls directly ahead of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PursuitStep {
    /// Clear ground: keep running.
    Run,
    /// A wall or lip it can clear, or a gap with ground beyond: jump.
    Jump,
    /// A ledge with a floor below it, towards Levy: step off.
    DropDown,
    /// A wall too high, a pit, or a drop away from Levy: stop at the edge.
    Stop,
}

/// Tracks how long an enemy has been held in hitstun without a real break, so multi-hit
/// strings can't stunlock a wave forever: past [`STUNLOCK_BREAK_SECS`] it breaks free.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct StunChain {
    pub held_secs: f32,
    pub free_secs: f32,
}

impl StunChain {
    /// Advances the chain by `dt`; returns `true` when the enemy breaks free this tick.
    pub fn tick(&mut self, in_hitstun: bool, dt: f32) -> bool {
        if in_hitstun {
            self.held_secs += dt;
            self.free_secs = 0.0;
        } else {
            self.free_secs += dt;
            if self.free_secs > STUNLOCK_CHAIN_GRACE_SECS {
                self.held_secs = 0.0;
            }
        }
        if self.held_secs >= STUNLOCK_BREAK_SECS {
            *self = Self::default();
            return true;
        }
        false
    }
}

/// Pending 3-second Smash respawn entry tracked deterministically inside `FixedUpdate`.
#[derive(Component, Debug, Clone)]
pub struct PendingEnemyRespawn {
    pub archetype: EnemyArchetype,
    pub home_pos: Vec2,
    pub timer: Timer,
}

/// Message emitted whenever an arena fighter, boss, OR the player is KO'd.
#[derive(Message, Debug, Clone, Copy)]
pub struct BlastZoneKoEvent {
    pub is_player: bool,
    pub archetype: Option<EnemyArchetype>,
    pub ko_pos: Vec2,
    pub edge: BlastEdge,
    pub final_percent: f32,
}

impl BlastZoneKoEvent {
    pub fn display_name(self) -> &'static str {
        if self.is_player {
            "P1 LEVY"
        } else {
            self.archetype
                .map_or("FIGHTER", EnemyArchetype::display_name)
        }
    }
}

/// Tracks live stage KO score, turret takedowns, and collectible progress (for S/A/B/C Ranking!).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ArenaScore {
    pub ko_count: u32,
    pub turrets_destroyed: u32,
    pub encounters_cleared: u32,
    pub cores_collected: u32,
    pub cores_total: u32,
    pub relics_collected: u32,
    pub relics_total: u32,
    pub walls_broken: u32,
}

impl ArenaScore {
    /// Computes classic Mega Man X / Sonic stage clear grade (`S`, `A`, `B`, or `C`),
    /// assuming a full 3-stock no-continue run (see [`Self::compute_stage_rank_with_stocks`]).
    pub fn compute_stage_rank(&self, clear_secs: f32, best_combo: u32) -> &'static str {
        self.compute_stage_rank_with_stocks(clear_secs, best_combo, 3, 0)
    }

    /// Computes stage clear grade (`S`, `A`, `B`, or `C`) factoring in remaining Smash Stocks
    /// and checkpoint continues (retaining all 3 Stocks is required for `S`, and using a
    /// checkpoint continue caps max rank at `A`).
    pub fn compute_stage_rank_with_stocks(
        &self,
        clear_secs: f32,
        best_combo: u32,
        stocks_remaining: u32,
        continues_used: u32,
    ) -> &'static str {
        let mut pts: u32 = 0;
        if clear_secs <= 185.0 {
            pts += 3;
        } else if clear_secs <= 260.0 {
            pts += 2;
        } else {
            pts += 1;
        }
        pts += self.relics_collected.min(3) * 2;
        if self.cores_total > 0 && self.cores_collected * 2 >= self.cores_total {
            pts += 2;
        } else if self.cores_collected >= 5 {
            pts += 1;
        }
        if best_combo >= 5 {
            pts += 2;
        } else if best_combo >= 3 {
            pts += 1;
        }
        if stocks_remaining >= 3 {
            pts += 3;
        } else if stocks_remaining == 2 {
            pts += 1;
        }

        if continues_used == 0 && stocks_remaining >= 3 && pts >= 12 {
            "S"
        } else if pts >= 9 {
            "A"
        } else if pts >= 5 {
            "B"
        } else {
            "C"
        }
    }
}

/// Helper spawning a destructible cracked Foundry [`BreakableWall`] blocking secret vaults & shortcuts.
pub fn spawn_breakable_wall(commands: &mut Commands, center: Vec2, size: Vec2, hp: f32) -> Entity {
    commands
        .spawn((
            Name::new("BreakableWall"),
            BreakableWall::new(center, size, hp),
            SolidRect::new(center, size),
            Team::Enemy,
            Hurtbox {
                offset: Vec2::ZERO,
                radius: (size.x.max(size.y) * 0.50).clamp(18.0, 44.0),
            },
            DamagePercent(0.0),
            KnockbackWeight(0.0),
            KinematicBody {
                position: center,
                half_extents: size * 0.5,
                state: MovementState::Grounded,
                facing: -1.0,
                ..default()
            },
            Transform::from_xyz(center.x, center.y, -2.0),
            Visibility::default(),
        ))
        .id()
}

/// Spawns a complete headless-safe [`EnemyFighter`] (respawns after 3s on KO by default).
pub fn spawn_enemy_fighter(
    commands: &mut Commands,
    archetype: EnemyArchetype,
    home_pos: Vec2,
    spawn_invuln: bool,
) -> Entity {
    spawn_enemy_internal(commands, archetype, home_pos, spawn_invuln, true, None)
}

/// Spawns a non-respawning stage progression or Ambush Wave [`EnemyFighter`].
pub fn spawn_stage_enemy(
    commands: &mut Commands,
    archetype: EnemyArchetype,
    home_pos: Vec2,
    spawn_invuln: bool,
    leash_bounds: Option<(f32, f32)>,
) -> Entity {
    spawn_stage_enemy_with_gravity(
        commands,
        archetype,
        home_pos,
        spawn_invuln,
        leash_bounds,
        1.0,
    )
}

/// Spawns a non-respawning stage [`EnemyFighter`] with explicit gravity polarity (`-1.0` for
/// Stage 4 ceiling-walking inverted fighters!).
pub fn spawn_stage_enemy_with_gravity(
    commands: &mut Commands,
    archetype: EnemyArchetype,
    home_pos: Vec2,
    spawn_invuln: bool,
    leash_bounds: Option<(f32, f32)>,
    gravity_sign: f32,
) -> Entity {
    let e = spawn_enemy_internal(commands, archetype, home_pos, spawn_invuln, false, leash_bounds);
    if gravity_sign < 0.0 {
        let half = archetype.half_extents();
        commands.entity(e).insert(KinematicBody {
            position: home_pos,
            half_extents: half,
            facing: -1.0,
            gravity_sign: -1.0,
            levitating: archetype == EnemyArchetype::ArchitectBoss,
            ..default()
        });
    }
    e
}

/// Spawns the towering Stage 1 Boss (*IRON TITAN: VULCANUS*).
pub fn spawn_foundry_boss(
    commands: &mut Commands,
    home_pos: Vec2,
    arena_min_x: f32,
    arena_max_x: f32,
) -> Entity {
    let e = spawn_enemy_internal(
        commands,
        EnemyArchetype::FoundryBoss,
        home_pos,
        true,
        false,
        Some((arena_min_x + 36.0, arena_max_x - 36.0)),
    );
    commands
        .entity(e)
        .insert(BossState::new(arena_min_x + 36.0, arena_max_x - 36.0));
    e
}

/// Spawns the towering Stage 2 Boss (*SUB-ZERO WARDEN: BOREALIS*).
pub fn spawn_cryo_boss(
    commands: &mut Commands,
    home_pos: Vec2,
    arena_min_x: f32,
    arena_max_x: f32,
) -> Entity {
    let e = spawn_enemy_internal(
        commands,
        EnemyArchetype::CryoBoss,
        home_pos,
        true,
        false,
        Some((arena_min_x + 36.0, arena_max_x - 36.0)),
    );
    commands
        .entity(e)
        .insert(BossState::new(arena_min_x + 36.0, arena_max_x - 36.0));
    e
}

/// Spawns the hyper-agile Stage 3 Rival Boss (*DIRECTORATE ACE: VEX-9*).
pub fn spawn_volt_boss(
    commands: &mut Commands,
    home_pos: Vec2,
    arena_min_x: f32,
    arena_max_x: f32,
) -> Entity {
    let e = spawn_enemy_internal(
        commands,
        EnemyArchetype::VoltBoss,
        home_pos,
        true,
        false,
        Some((arena_min_x + 48.0, arena_max_x - 48.0)),
    );
    commands
        .entity(e)
        .insert(BossState::new(arena_min_x + 48.0, arena_max_x - 48.0));
    e
}

/// Helper spawning a summoned crystalline [`BreakableIceWall`] for Stage 2 Boss *BOREALIS*.
pub fn spawn_breakable_ice_wall(
    commands: &mut Commands,
    owner: Entity,
    base_x: f32,
    floor_y: f32,
) -> Entity {
    let size = Vec2::new(28.0, 108.0);
    let center = Vec2::new(base_x, floor_y + size.y * 0.5);
    commands
        .spawn((
            Name::new("BorealisIceWall"),
            BreakableIceWall {
                owner,
                center,
                half_extents: size * 0.5,
                hp: 24.0,
                max_hp: 24.0,
                lifetime: 10.5,
            },
            SolidRect::new(center, size),
            Team::Enemy,
            Hurtbox {
                offset: Vec2::ZERO,
                radius: 36.0,
            },
            DamagePercent(0.0),
            KnockbackWeight(0.0),
            KinematicBody {
                position: center,
                half_extents: size * 0.5,
                state: MovementState::Airborne,
                facing: -1.0,
                levitating: true,
                ..default()
            },
            Transform::from_xyz(center.x, center.y, -1.2),
            Visibility::default(),
        ))
        .id()
}

/// Helper spawning a translucent electric-violet [`Vex9DecoyClone`] for Stage 3 Boss *VEX-9*.
pub fn spawn_vex9_decoy_clone(
    commands: &mut Commands,
    owner: Entity,
    pos: Vec2,
    facing: f32,
    slash_delay: f32,
) -> Entity {
    commands
        .spawn((
            Name::new("Vex9DecoyClone"),
            Vex9DecoyClone {
                owner,
                pos,
                facing,
                slash_delay,
                slashed: false,
                lifetime: 1.4,
            },
            Team::Enemy,
            Hurtbox {
                offset: Vec2::ZERO,
                radius: 18.0,
            },
            DamagePercent(0.0),
            KnockbackWeight(0.0),
            KinematicBody {
                position: pos,
                half_extents: Vec2::new(10.0, 18.0),
                state: MovementState::Airborne,
                facing,
                levitating: true,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, 1.8),
            Visibility::default(),
        ))
        .id()
}

/// Spawns the towering 144px 3-Phase Final Boss (*THE ARCHITECT*).
pub fn spawn_architect_boss(
    commands: &mut Commands,
    home_pos: Vec2,
    arena_min_x: f32,
    arena_max_x: f32,
) -> Entity {
    let e = spawn_enemy_internal(
        commands,
        EnemyArchetype::ArchitectBoss,
        home_pos,
        true,
        false,
        Some((arena_min_x + 36.0, arena_max_x - 36.0)),
    );
    commands
        .entity(e)
        .insert(BossState::new(arena_min_x + 36.0, arena_max_x - 36.0));
    e
}

fn spawn_enemy_internal(
    commands: &mut Commands,
    archetype: EnemyArchetype,
    home_pos: Vec2,
    spawn_invuln: bool,
    respawns: bool,
    leash_bounds: Option<(f32, f32)>,
) -> Entity {
    let half = archetype.half_extents();
    let mut fighter = EnemyFighter::new(archetype, home_pos);
    fighter.respawns = respawns;
    fighter.leash_bounds = leash_bounds;

    let hurt_radius = match archetype {
        EnemyArchetype::FoundryBoss | EnemyArchetype::CryoBoss | EnemyArchetype::ArchitectBoss => 26.0,
        EnemyArchetype::HeavyBrawler => 19.0,
        EnemyArchetype::VoltBoss => 18.0,
        _ => 16.0,
    };
    let kb_weight = match archetype {
        EnemyArchetype::LightStriker => 1.15,
        EnemyArchetype::HeavyBrawler => 0.72,
        EnemyArchetype::ArcaneZoner => 1.10,
        EnemyArchetype::ShadowAssassin => 1.12,
        EnemyArchetype::FoundryBoss => 0.38,
        EnemyArchetype::CryoBoss => 0.42,
        EnemyArchetype::ArchitectBoss => 0.42,
        EnemyArchetype::VoltBoss => 0.85,
    };

    let mut ec = commands.spawn((
        Name::new(archetype.display_name()),
        fighter,
        EnemyHealth::new(archetype.max_hp()),
        Team::Enemy,
        Hurtbox {
            offset: Vec2::ZERO,
            radius: hurt_radius,
        },
        DamagePercent(0.0),
        KnockbackWeight(kb_weight),
        StunChain::default(),
        KinematicBody {
            position: home_pos,
            half_extents: half,
            facing: -1.0,
            levitating: archetype == EnemyArchetype::ArchitectBoss,
            ..default()
        },
        Transform::from_xyz(home_pos.x, home_pos.y, 0.0),
        Visibility::default(),
    ));
    if spawn_invuln {
        ec.insert(Invulnerable::new(0.85));
    }
    ec.id()
}

/// Helper spawning a Zone B wall-mounted [`WallTurret`] entity.
pub fn spawn_wall_turret(commands: &mut Commands, pos: Vec2, facing: f32) -> Entity {
    commands
        .spawn((
            Name::new("WallTurret"),
            WallTurret::new(pos, facing),
            Team::Enemy,
            Hurtbox {
                offset: Vec2::ZERO,
                radius: 14.0,
            },
            DamagePercent(0.0),
            KinematicBody {
                position: pos,
                half_extents: Vec2::new(10.0, 10.0),
                state: MovementState::Grounded,
                facing,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, 0.0),
            Visibility::default(),
        ))
        .id()
}

/// Every enemy KO (blast zone or HP) adds to the Breaker Gauge (`docs/moveset-v2.md`).
fn award_breaker_gauge_on_enemy_kos(
    mut ko_events: MessageReader<BlastZoneKoEvent>,
    mut gauge: ResMut<BreakerGauge>,
) {
    for ev in ko_events.read() {
        if !ev.is_player {
            gauge.add(GAUGE_PER_KO);
        }
    }
}

/// Plugin managing enemy AI, Lockdown Ambush Arenas, Boss Fight, wall turrets, hazards, and KOs.
pub struct EnemiesPlugin;

impl Plugin for EnemiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ArenaScore>()
            .init_resource::<EncounterStatus>()
            .init_resource::<PlayerCheckpoint>()
            .add_message::<BlastZoneKoEvent>()
            .add_message::<BossArmorStrainEvent>()
            .add_systems(FixedUpdate, award_breaker_gauge_on_enemy_kos)
            .add_systems(
                FixedUpdate,
                (
                    update_player_checkpoint,
                    update_checkpoint_beacons,
                    update_snowmobile_lifecycle_and_ram,
                    update_collectible_items,
                    update_lockdown_encounters,
                    update_elevator_ambushes,
                    update_enemy_fighter_ai,
                    update_boss_ai,
                    sync_dynamic_boss_platforms_phase,
                    update_boss_hologram_echoes,
                    update_vex9_decoy_clones,
                    update_falling_icicles,
                    update_freezing_floor_zones,
                    tick_pending_arcane_pillars,
                    update_wall_turrets,
                    advance_turret_projectiles,
                )
                    .chain()
                    .in_set(CombatPrePhysicsSystems),
            )
            .add_systems(
                FixedUpdate,
                contain_lockdown_arena_fighters
                    .after(PhysicsSystems)
                    .before(CombatPostPhysicsSystems)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (
                    resolve_spike_hazards,
                    update_timed_hazard_beams,
                    update_lightning_strike_hazards,
                    update_arena_transit_hazards,
                    update_breakable_walls,
                    update_breakable_ice_walls,
                    apply_enemy_hp_damage_and_kos,
                    handle_lockdown_wall_slam_kos,
                    break_enemy_stunlocks,
                    check_blast_zone_kos,
                    tick_pending_enemy_respawns,
                )
                    .chain()
                    .in_set(CombatPostPhysicsSystems),
            )
            .add_systems(OnEnter(AppState::Title), reset_encounter_state_on_title)
            .add_systems(Update, reset_arena_score_on_restart);
    }
}

fn reset_encounter_state_on_title(
    campaign: Res<CampaignState>,
    mut score: ResMut<ArenaScore>,
    mut enc_status: ResMut<EncounterStatus>,
    mut checkpoint: ResMut<PlayerCheckpoint>,
) {
    let cores_total = score.cores_total;
    let relics_total = score.relics_total;
    *score = ArenaScore {
        cores_total,
        relics_total,
        ..default()
    };
    *enc_status = EncounterStatus::default();
    checkpoint.0 = campaign.active_stage.default_spawn();
}

fn reset_arena_score_on_restart(
    mut restarts: MessageReader<StageRestartEvent>,
    mut retries: MessageReader<CheckpointRetryEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    campaign: Res<CampaignState>,
    mut score: ResMut<ArenaScore>,
    mut enc_status: ResMut<EncounterStatus>,
    mut checkpoint: ResMut<PlayerCheckpoint>,
) {
    let switched_stage = switches.read().last().map(|ev| ev.0);
    let restarted = restarts.read().next().is_some();
    let retried_checkpoint = retries.read().next().is_some();
    if let Some(target_stage) = switched_stage {
        *score = ArenaScore::default();
        *enc_status = EncounterStatus::default();
        checkpoint.0 = target_stage.default_spawn();
    } else if restarted {
        let cores_total = score.cores_total;
        let relics_total = score.relics_total;
        *score = ArenaScore {
            cores_total,
            relics_total,
            ..default()
        };
        *enc_status = EncounterStatus::default();
        checkpoint.0 = campaign.active_stage.default_spawn();
    } else if retried_checkpoint {
        *enc_status = EncounterStatus::default();
    }
}

/// Advances fallback progression checkpoints on grounded landings across all Sectors
/// (complemented by explicit glowing [`CheckpointBeacon`] pylons!).
fn update_player_checkpoint(
    campaign: Res<CampaignState>,
    players: Query<&KinematicBody, With<Player>>,
    mut checkpoint: ResMut<PlayerCheckpoint>,
    mut snow_cp: ResMut<SnowmobileCheckpointState>,
) {
    let Ok(body) = players.single() else {
        return;
    };
    if body.state != MovementState::Grounded {
        return;
    }
    // Hand-built levels' fallback checkpoints (designed levels place CheckpointBeacons).
    let stage_cps = &campaign.active_act_meta().checkpoints;
    for &(threshold_x, cp_pos, is_snowmobile) in stage_cps {
        if body.position.x >= threshold_x && checkpoint.0.x < cp_pos.x {
            checkpoint.0 = cp_pos;
            snow_cp.respawn_mounted = is_snowmobile;
        }
    }
}

/// Half-width of a checkpoint's trigger gate, in px.
pub const CHECKPOINT_GATE_HALF_WIDTH: f32 = 32.0;
/// How far above its base a checkpoint's trigger gate reaches: a tall pillar, so jumping or
/// dashing over the pylon still registers it.
pub const CHECKPOINT_GATE_HEIGHT: f32 = 230.0;

/// True when a body centred at `body_pos` is inside the vertical trigger gate of the checkpoint
/// pylon standing at `beacon_pos`.
pub fn checkpoint_gate_contains(beacon_pos: Vec2, body_pos: Vec2) -> bool {
    (body_pos.x - beacon_pos.x).abs() <= CHECKPOINT_GATE_HALF_WIDTH
        && body_pos.y >= beacon_pos.y - 22.0
        && body_pos.y <= beacon_pos.y + CHECKPOINT_GATE_HEIGHT
}

/// Activates glowing [`CheckpointBeacon`] pylons when the player passes them,
/// updating respawn point, healing `-25%`, and flashing a crisp checkpoint banner!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_checkpoint_beacons(
    mut checkpoint: ResMut<PlayerCheckpoint>,
    mut snow_cp: ResMut<SnowmobileCheckpointState>,
    mut status: ResMut<EncounterStatus>,
    mut players: Query<(Entity, &KinematicBody, &mut DamagePercent), With<Player>>,
    mut beacons: Query<&mut CheckpointBeacon>,
    mut move_events: MessageWriter<MovementEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let Ok((player_entity, body, mut pct)) = players.single_mut() else {
        return;
    };
    for mut beacon in &mut beacons {
        if beacon.activated {
            continue;
        }
        if checkpoint_gate_contains(beacon.pos, body.position) {
            beacon.activated = true;
            let safe_spawn = beacon.pos + Vec2::new(0.0, 26.0);
            if safe_spawn.x >= checkpoint.0.x {
                checkpoint.0 = safe_spawn;
                snow_cp.respawn_mounted = beacon.snowmobile_checkpoint;
            }
            pct.0 = (pct.0 - 40.0).max(0.0);
            status.banner_text = if beacon.snowmobile_checkpoint {
                format!("SNOWMOBILE CHECKPOINT {}  •  -40% REPAIRED!", beacon.id)
            } else {
                format!("CHECKPOINT {} ACTIVATED  •  -40% REPAIRED!", beacon.id)
            };
            status.banner_timer = 2.4;
            move_events.write(MovementEvent {
                entity: player_entity,
                kind: MovementFxKind::Checkpoint,
                pos: beacon.pos + Vec2::new(0.0, 20.0),
                dir: Vec2::Y,
            });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: beacon.pos + Vec2::new(0.0, 20.0),
                max_radius: 48.0,
                color_rgb: [0.35, 4.2, 5.4],
            });
        }
    }
}

/// Deterministic 60 Hz Stage 2 **Snowmobile Set-Piece** lifecycle:
/// 1. Mounts Levy on touching/interacting with [`SnowmobileSpawn`] (+ Mina comms quip & checkpoint safety).
/// 2. Armored front prow shatters [`BreakableWall`] ice barricades pre-physics (preserving full speed)
///    and blasts standard patrol bots with crunchy Smash hitstop and launch arcs!
/// 3. Triggers heroic airborne vault & unmanned [`RunawaySnowmobile`] at [`SnowmobileDismountZone`],
///    exploding dramatically through the climax glacier barricade!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_snowmobile_lifecycle_and_ram(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut checkpoint: ResMut<PlayerCheckpoint>,
    mut snow_cp: ResMut<SnowmobileCheckpointState>,
    mut score: ResMut<ArenaScore>,
    mut status: ResMut<EncounterStatus>,
    mut players: Query<
        (
            Entity,
            &PlayerIntent,
            &mut KinematicBody,
            &mut SnowmobileRider,
            Option<&Hitstop>,
        ),
        (With<Player>, Without<EnemyFighter>, Without<BreakableWall>),
    >,
    mut spawns: Query<&mut SnowmobileSpawn>,
    mut dismounts: Query<&mut SnowmobileDismountZone>,
    mut runaways: Query<(Entity, &mut RunawaySnowmobile, Option<&mut Transform>)>,
    walls: Query<(Entity, &BreakableWall)>,
    mut enemies: Query<
        (
            Entity,
            &EnemyFighter,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&BossState>,
            Option<&Invulnerable>,
        ),
        (Without<Player>, Without<BreakableWall>),
    >,
    mut hit_events: MessageWriter<CombatHitEvent>,
    mut move_events: MessageWriter<MovementEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut story_events: MessageWriter<StoryTriggerEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let mut shattered_walls: HashSet<Entity> = HashSet::new();

    if let Ok((player_entity, intent, mut body, mut rider, hitstop)) = players.single_mut() {
        // 1. Auto-mount on touching SnowmobileSpawn (or pressing interact nearby)
        if !rider.mounted {
            let interact_pressed = intent.special_just_pressed
                || intent.melee_just_pressed
                || intent.jump_just_pressed
                || intent.boost_just_pressed;
            for mut spawn in &mut spawns {
                if spawn.mounted {
                    continue;
                }
                let direct_touch = spawn.overlaps(body.position, body.half_extents);
                let near_interact = interact_pressed
                    && (body.position.x - spawn.pos.x).abs() <= 54.0
                    && (body.position.y - (spawn.pos.y + 18.0)).abs() <= 44.0;
                if direct_touch || near_interact {
                    spawn.mounted = true;
                    rider.mount(&mut body);
                    snow_cp.respawn_mounted = true;
                    let pad_cp = spawn.pos + Vec2::new(-32.0, 26.0);
                    if checkpoint.0.x < pad_cp.x {
                        checkpoint.0 = pad_cp;
                    }
                    status.banner_text =
                        "2085 SNOWMOBILE ENGAGED  •  RT: TURBO BOOST  •  A: RAMP JUMP!".to_string();
                    status.banner_timer = 3.0;
                    story_events.write(StoryTriggerEvent(StoryBeat::Stage2SnowmobileMount));
                    move_events.write(MovementEvent {
                        entity: player_entity,
                        kind: MovementFxKind::SnowmobileMount,
                        pos: body.position,
                        dir: Vec2::X,
                    });
                    vis_events.write(CombatVisualEvent::ShockwaveRing {
                        pos: body.position,
                        max_radius: 56.0,
                        color_rgb: [0.45, 4.2, 5.8],
                    });
                    break;
                }
            }
        }

        // 2. While mounted: Armored Front Prow Ram & Cliff Dismount Zone
        if rider.mounted && !hitstop.is_some_and(Hitstop::is_active) {
            let ram_speed = body.speed().max(body.ground_speed.abs()).max(body.velocity.x.abs());
            let ramming = ram_speed >= 245.0 || rider.is_boosting();
            if ramming {
                let lookahead = body.velocity.x.max(body.ground_speed).max(0.0) * dt + 26.0;
                let prow_min_x = body.position.x - 4.0;
                let prow_max_x = body.position.x + body.half_extents.x + lookahead;
                let prow_min_y = body.position.y - body.half_extents.y - 2.0;
                let prow_max_y = body.position.y + body.half_extents.y + 10.0;

                // 2a. Pre-physics smash straight through BreakableWall ice barricades!
                for (wall_e, wall) in &walls {
                    if shattered_walls.contains(&wall_e) {
                        continue;
                    }
                    let wh = wall.size * 0.5;
                    let overlap_x = prow_max_x >= wall.center.x - wh.x
                        && prow_min_x <= wall.center.x + wh.x;
                    let overlap_y = prow_max_y >= wall.center.y - wh.y
                        && prow_min_y <= wall.center.y + wh.y;
                    if overlap_x && overlap_y {
                        shattered_walls.insert(wall_e);
                        score.walls_broken += 1;
                        commands.entity(wall_e).despawn();
                        commands.entity(player_entity).insert(Hitstop::from_frames(3));
                        move_events.write(MovementEvent {
                            entity: player_entity,
                            kind: MovementFxKind::WallBreak,
                            pos: wall.center,
                            dir: Vec2::X,
                        });
                        vis_events.write(CombatVisualEvent::FrostShatter { pos: wall.center });
                        vis_events.write(CombatVisualEvent::GroundSlam { pos: wall.center });
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: wall.center,
                            max_radius: 68.0,
                            color_rgb: [0.48, 4.2, 5.8],
                        });
                    }
                }

                // 2b. Plow through standard enemies with crunchy Smash hitstop & launch arcs!
                let ram_damage = if rider.is_boosting() { 26.0 } else { 18.0 };
                let ram_kb = if rider.is_boosting() {
                    Vec2::new(485.0, 320.0)
                } else {
                    Vec2::new(415.0, 275.0)
                };
                for (enemy_e, fighter, mut e_body, mut e_pct, maybe_boss, e_invuln) in &mut enemies
                {
                    if maybe_boss.is_some()
                        || fighter.archetype.is_boss()
                        || e_invuln.is_some_and(Invulnerable::is_active)
                    {
                        continue;
                    }
                    let overlap_x = prow_max_x >= e_body.position.x - e_body.half_extents.x
                        && prow_min_x <= e_body.position.x + e_body.half_extents.x;
                    let overlap_y = prow_max_y >= e_body.position.y - e_body.half_extents.y
                        && prow_min_y <= e_body.position.y + e_body.half_extents.y;
                    if overlap_x && overlap_y {
                        e_pct.0 += ram_damage;
                        e_body.velocity = ram_kb;
                        e_body.ground_speed = ram_kb.x;
                        e_body.state = MovementState::Airborne;
                        e_body.on_one_way = false;
                        e_body.coyote_timer = 0.0;
                        commands.entity(enemy_e).insert((
                            Hitstun::new(0.45),
                            Hitstop::from_frames(4),
                            Invulnerable::new(0.30),
                            LaunchTumble {
                                spin_speed: 14.0,
                                angle: 0.0,
                            },
                        ));
                        commands.entity(player_entity).insert(Hitstop::from_frames(4));
                        let hit_pos = (body.position + e_body.position) * 0.5;
                        hit_events.write(CombatHitEvent {
                            attacker: player_entity,
                            target: enemy_e,
                            hit_pos,
                            damage: ram_damage,
                            target_percent_after: e_pct.0,
                            knockback_mag: ram_kb.length(),
                            knockback_vec: ram_kb,
                            hitstop_frames: 4,
                            is_charged: rider.is_boosting(),
                        });
                        vis_events.write(CombatVisualEvent::GroundSlam { pos: hit_pos });
                    }
                }
            }

            // 3. Dramatic Cliff Kicker Dismount Zone -> Heroic Vault + Unmanned Runaway Snowmobile!
            // The zone acts as a vertical gate: a mounted rider who reaches its x-range comes off at
            // any height (a ramp jump can carry him over the box), and it fires every time he
            // arrives mounted. A stock-loss respawn puts him back on the sled without resetting
            // `triggered`, so latching on it left him riding forever.
            for mut zone in &mut dismounts {
                let gate_min_x = zone.center.x - zone.half_extents.x - body.half_extents.x;
                let gate_max_x = zone.center.x + zone.half_extents.x + body.half_extents.x;
                if (gate_min_x..=gate_max_x).contains(&body.position.x) {
                    zone.triggered = true;
                    let sled_pos = body.position + Vec2::new(14.0, -4.0);
                    rider.dismount(&mut body, 0.65);
                    body.velocity = zone.eject_velocity;
                    body.ground_speed = zone.eject_velocity.x;
                    body.state = MovementState::Airborne;
                    body.on_one_way = false;
                    body.coyote_timer = 0.0;
                    body.air_jumps_remaining = 1;
                    commands
                        .entity(player_entity)
                        .insert((Invulnerable::new(0.95), Hitstop::from_frames(4)));

                    // Launch the unmanned snowmobile straight ahead to explode through the climax ice barricade!
                    commands.spawn((
                        Name::new("RunawaySnowmobile"),
                        RunawaySnowmobile {
                            pos: sled_pos,
                            velocity: Vec2::new(560.0, 95.0),
                            lifetime: 1.6,
                        },
                        Transform::from_xyz(sled_pos.x, sled_pos.y, 2.2),
                        Visibility::default(),
                    ));

                    status.banner_text = "HEROIC VAULT! BACK ON FOOT!".to_string();
                    status.banner_timer = 2.6;
                    move_events.write(MovementEvent {
                        entity: player_entity,
                        kind: MovementFxKind::SnowmobileDismount,
                        pos: sled_pos,
                        dir: Vec2::Y,
                    });
                    vis_events.write(CombatVisualEvent::ShockwaveRing {
                        pos: sled_pos,
                        max_radius: 64.0,
                        color_rgb: [5.4, 2.8, 0.55],
                    });
                    break;
                }
            }
        }
    }

    // 4. Advance unmanned RunawaySnowmobile projectiles -> explosive barricade crash!
    for (runaway_e, mut sled, maybe_tf) in &mut runaways {
        sled.lifetime -= dt;
        sled.velocity.y -= 240.0 * dt;
        let vel = sled.velocity;
        sled.pos += vel * dt;
        if let Some(mut tf) = maybe_tf {
            tf.translation.x = sled.pos.x;
            tf.translation.y = sled.pos.y;
            let pitch = (sled.velocity.y / 540.0).clamp(-0.35, 0.35);
            tf.rotation = Quat::from_rotation_z(pitch);
        }

        let mut hit_barricade = false;
        for (wall_e, wall) in &walls {
            if shattered_walls.contains(&wall_e) {
                continue;
            }
            let wh = wall.size * 0.5;
            if (sled.pos.x - wall.center.x).abs() <= wh.x + 34.0
                && (sled.pos.y - wall.center.y).abs() <= wh.y + 32.0
            {
                hit_barricade = true;
                break;
            }
        }

        if hit_barricade || sled.lifetime <= 0.0 {
            for (wall_e, wall) in &walls {
                if !shattered_walls.contains(&wall_e)
                    && sled.pos.distance(wall.center) <= 110.0
                {
                    shattered_walls.insert(wall_e);
                    score.walls_broken += 1;
                    commands.entity(wall_e).despawn();
                    vis_events.write(CombatVisualEvent::FrostShatter { pos: wall.center });
                }
            }
            move_events.write(MovementEvent {
                entity: runaway_e,
                kind: MovementFxKind::WallBreak,
                pos: sled.pos,
                dir: Vec2::Y,
            });
            vis_events.write(CombatVisualEvent::CounterTrigger { pos: sled.pos });
            vis_events.write(CombatVisualEvent::GroundSlam { pos: sled.pos });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: sled.pos,
                max_radius: 112.0,
                color_rgb: [5.6, 2.4, 0.45],
            });
            commands.entity(runaway_e).despawn();
        }
    }
}

/// Collects floating Energy Cores, Secret Golden Data Relics, and Emerald Heal Canisters!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_collectible_items(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    level_spawns: Option<Res<crate::level::StageDynamicSpawns>>,
    mut score: ResMut<ArenaScore>,
    mut status: ResMut<EncounterStatus>,
    mut players: Query<(Entity, &KinematicBody, &mut DamagePercent), With<Player>>,
    items: Query<(Entity, &CollectibleItem)>,
    mut move_events: MessageWriter<MovementEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut story_events: MessageWriter<StoryTriggerEvent>,
) {
    let Ok((player_entity, body, mut pct)) = players.single_mut() else {
        return;
    };
    for (item_entity, item) in &items {
        let r = item.pickup_radius() + 14.0;
        if body.position.distance_squared(item.pos) > r * r {
            continue;
        }
        match item.kind {
            CollectibleKind::EnergyCore => {
                score.cores_collected += 1;
                pct.0 = (pct.0 - 5.0).max(0.0);
                move_events.write(MovementEvent {
                    entity: player_entity,
                    kind: MovementFxKind::CollectCore,
                    pos: item.pos,
                    dir: Vec2::Y,
                });
            }
            CollectibleKind::SecretRelic => {
                score.relics_collected += 1;
                pct.0 = (pct.0 - 20.0).max(0.0);
                let (stage, act) = (campaign.active_stage, campaign.active_act());
                let idx = match level_spawns.as_deref() {
                    // Designed levels number their keepsakes left to right.
                    Some(spawns) if campaign.playing_designed_level() => relic_slot_by_order(
                        spawns
                            .collectibles
                            .iter()
                            .filter(|(k, _)| *k == CollectibleKind::SecretRelic)
                            .map(|(_, p)| p.x),
                        item.pos.x,
                    ),
                    _ => stage_relic_index_for_x(stage, item.pos.x),
                };
                let keepsake = act_relic_names(stage, act)[idx];
                let beat = act_relic_beat(stage, act, idx);
                story_events.write(StoryTriggerEvent(beat));
                status.banner_text = format!(
                    "1700s KEEPSAKE: {}  ({}/{})",
                    keepsake,
                    score.relics_collected,
                    score.relics_total.max(score.relics_collected)
                );
                status.banner_timer = 3.6;
                move_events.write(MovementEvent {
                    entity: player_entity,
                    kind: MovementFxKind::CollectRelic,
                    pos: item.pos,
                    dir: Vec2::Y,
                });
                vis_events.write(CombatVisualEvent::CounterTrigger { pos: item.pos });
            }
            CollectibleKind::HealCanister => {
                if item.full_reset {
                    pct.0 = 0.0;
                    status.banner_text = "PRE-BOSS FULL REPAIR  •  0% DAMAGE!".to_string();
                } else {
                    pct.0 = (pct.0 - 40.0).max(0.0);
                    status.banner_text = "NANO-REPAIR CANISTER  •  -40% DAMAGE!".to_string();
                }
                status.banner_timer = 2.0;
                move_events.write(MovementEvent {
                    entity: player_entity,
                    kind: MovementFxKind::CollectHeal,
                    pos: item.pos,
                    dir: Vec2::Y,
                });
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: item.pos,
                    max_radius: 40.0,
                    color_rgb: [0.4, 4.8, 2.2],
                });
            }
        }
        commands.entity(item_entity).despawn();
    }
}

/// Processes melee/Buster damage against cracked [`BreakableWall`] bulkheads, shattering them open!
/// Equipping the **Forge Diamond** applies `2.0x` thermal melt damage against ice & steel bulkheads!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_breakable_walls(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut score: ResMut<ArenaScore>,
    mut status: ResMut<EncounterStatus>,
    mut move_events: MessageWriter<MovementEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut walls: Query<(Entity, &mut BreakableWall, &mut KinematicBody, &mut Transform)>,
) {
    // Keep unbroken walls strictly anchored in place
    for (entity, wall, mut body, mut tf) in &mut walls {
        body.position = wall.center;
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        body.state = MovementState::Grounded;
        tf.translation.x = wall.center.x;
        tf.translation.y = wall.center.y;
        commands.entity(entity).remove::<Hitstun>();
    }

    let thermal_mult = if campaign.active_diamond == AspectDiamond::Forge {
        2.0
    } else {
        1.0
    };
    let is_cryo = campaign.active_stage == StageId::Stage2Cryo;

    let mut broken: HashSet<Entity> = HashSet::new();
    for ev in hit_events.read() {
        if broken.contains(&ev.target) {
            continue;
        }
        let Ok((wall_entity, mut wall, _, _)) = walls.get_mut(ev.target) else {
            continue;
        };
        wall.hp = (wall.hp - ev.damage * thermal_mult).max(0.0);
        if wall.hp <= 0.0 {
            broken.insert(wall_entity);
            score.walls_broken += 1;
            status.banner_text = if thermal_mult > 1.5 && is_cryo {
                "FORGE MELT! CRYO BULKHEAD SHATTERED  •  SECRET PATH OPEN!".to_string()
            } else {
                "BULKHEAD SHATTERED  •  SECRET PATH OPEN!".to_string()
            };
            status.banner_timer = 2.4;
            move_events.write(MovementEvent {
                entity: ev.attacker,
                kind: MovementFxKind::WallBreak,
                pos: wall.center,
                dir: Vec2::Y,
            });
            vis_events.write(CombatVisualEvent::GroundSlam { pos: wall.center });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: wall.center,
                max_radius: 54.0,
                color_rgb: if is_cryo {
                    [0.45, 3.8, 5.6]
                } else {
                    [5.0, 2.4, 0.4]
                },
            });
            commands.entity(wall_entity).despawn();
        }
    }
}

/// Advances Stage 3 (*The Orbital Spire*) live platform [`LightningStrikeHazard`] strikes
/// (`Idle -> 0.65s Telegraph -> 0.18s Striking`) deterministically in 60 Hz `FixedUpdate`.
/// Active bolts deal heavy `%` damage + upward Smash knockback to BOTH Levy AND any enemies
/// caught in (or knocked into!) the lightning column!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_lightning_strike_hazards(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut strikes: Query<&mut LightningStrikeHazard>,
    mut fighters: Query<
        (
            Entity,
            &Team,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&Invulnerable>,
            Option<&StunImmunity>,
        ),
        (Or<(With<Player>, With<EnemyFighter>)>, Without<BreakableWall>),
    >,
    mut hit_events: MessageWriter<CombatHitEvent>,
    mut move_events: MessageWriter<MovementEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let player_pos = fighters
        .iter()
        .find(|(_, team, ..)| **team == Team::Player)
        .map(|(_, _, body, ..)| body.position);

    let mut active_bolts: Vec<(Vec2, f32, f32, LightningStrikeHazard)> = Vec::new();
    for mut strike in &mut strikes {
        let prev_phase = strike.phase();
        if strike.zone_triggered && !strike.armed {
            if let Some(ppos) = player_pos
                && (ppos.x - strike.strike_pos.x).abs() <= strike.trigger_radius
                && (ppos.y - strike.strike_pos.y).abs() <= 240.0
            {
                strike.armed = true;
                // Jump immediately to the start of the 0.65s crackling Telegraph!
                strike.timer = strike.idle_secs;
            }
        } else {
            strike.timer += dt;
            if strike.zone_triggered && strike.timer >= strike.cycle_secs() {
                strike.timer = 0.0;
                // Keep armed only if player remains inside trigger radius; otherwise disarm cleanly
                let still_near = player_pos.is_some_and(|ppos| {
                    (ppos.x - strike.strike_pos.x).abs() <= strike.trigger_radius
                });
                strike.armed = still_near;
            }
        }
        let next_phase = strike.phase();
        if prev_phase != LightningStrikePhase::Striking
            && next_phase == LightningStrikePhase::Striking
        {
            strike.strike_seq = strike.strike_seq.wrapping_add(1);
            move_events.write(MovementEvent {
                entity: Entity::PLACEHOLDER,
                kind: MovementFxKind::LightningStrike,
                pos: strike.strike_pos,
                dir: Vec2::Y,
            });
            vis_events.write(CombatVisualEvent::GroundSlam {
                pos: strike.strike_pos,
            });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: strike.strike_pos,
                max_radius: 74.0,
                color_rgb: [3.8, 1.3, 6.0],
            });
        }
        if next_phase == LightningStrikePhase::Striking {
            active_bolts.push((strike.strike_pos, strike.damage, strike.knockback_vy, *strike));
        }
    }

    if active_bolts.is_empty() {
        return;
    }

    for (entity, team, mut body, mut percent, invuln, stun_immunity) in &mut fighters {
        if invuln.is_some_and(Invulnerable::is_active) {
            continue;
        }
        for &(strike_pos, damage, kb_vy, strike) in &active_bolts {
            if !strike.overlaps(body.position, body.half_extents) {
                continue;
            }
            percent.0 += damage;
            let push_dir = if (body.position.x - strike_pos.x).abs() > 2.0 {
                (body.position.x - strike_pos.x).signum()
            } else {
                -body.facing
            };
            let kb_vec = Vec2::new(push_dir * 135.0, kb_vy);
            body.velocity = kb_vec;
            body.ground_speed = kb_vec.x;
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            body.coyote_timer = 0.0;

            let immune = *team == Team::Player && stun_immunity.is_some_and(StunImmunity::is_active);
            let invuln_secs = if *team == Team::Player { 0.95 } else { 0.38 };
            if immune {
                commands
                    .entity(entity)
                    .insert((Invulnerable::new(invuln_secs), Hitstop::from_frames(5)));
            } else {
                commands.entity(entity).insert((
                    Invulnerable::new(invuln_secs),
                    Hitstun::new(0.34),
                    Hitstop::from_frames(5),
                ));
            }

            hit_events.write(CombatHitEvent {
                attacker: entity,
                target: entity,
                hit_pos: Vec2::new(strike_pos.x, body.position.y),
                damage,
                target_percent_after: percent.0,
                knockback_mag: kb_vec.length(),
                knockback_vec: kb_vec,
                hitstop_frames: 5,
                is_charged: true,
            });
            break;
        }
    }
}

/// Cycles rhythmic Mega Man X [`TimedHazardBeam`] magma vents (`Off -> Telegraph -> Active`)
/// and applies non-instant-death Smash knockback + brief i-frames on contact while active.
#[allow(clippy::type_complexity)]
fn update_timed_hazard_beams(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    world_era: Res<WorldEra>,
    mut beams: Query<(&mut TimedHazardBeam, Option<&PhaseEra>)>,
    mut players: Query<
        (
            Entity,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&Invulnerable>,
            Option<&StunImmunity>,
        ),
        With<Player>,
    >,
    mut hit_events: MessageWriter<CombatHitEvent>,
) {
    let dt = fixed_time.delta_secs();
    let active_era = world_era.active;
    for (mut beam, _) in &mut beams {
        beam.timer = (beam.timer + dt).rem_euclid(beam.cycle_secs());
    }

    for (player_entity, mut body, mut percent, invuln, stun_immunity) in &mut players {
        if invuln.is_some_and(Invulnerable::is_active) {
            continue;
        }
        for (beam, era) in &beams {
            if !era.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era) {
                continue;
            }
            if beam.phase() == HazardBeamPhase::Active
                && beam.overlaps(body.position, body.half_extents)
            {
                percent.0 += beam.damage;
                let push_dir = if body.position.x >= beam.center.x {
                    1.0
                } else {
                    -1.0
                };
                let kb_vec = Vec2::new(push_dir * 165.0, 290.0);
                body.velocity = kb_vec;
                body.ground_speed = kb_vec.x;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
                body.coyote_timer = 0.0;

                if stun_immunity.is_some_and(StunImmunity::is_active) {
                    commands.entity(player_entity).insert((
                        Invulnerable::new(1.05),
                        Hitstop::from_frames(4),
                    ));
                } else {
                    commands.entity(player_entity).insert((
                        Invulnerable::new(1.05),
                        Hitstun::new(0.24),
                        Hitstop::from_frames(4),
                    ));
                }
                hit_events.write(CombatHitEvent {
                    attacker: player_entity,
                    target: player_entity,
                    hit_pos: body.position,
                    damage: beam.damage,
                    target_percent_after: percent.0,
                    knockback_mag: kb_vec.length(),
                    knockback_vec: kb_vec,
                    hitstop_frames: 4,
                    is_charged: true,
                });
                break;
            }
        }
    }
}

/// Manages Lockdown Ambush Arenas and the End-of-Level Boss Chamber:
/// slams shut laser gates, spawns waves of enemies, tracks clears, unlocks gates, and triggers Victory!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_lockdown_encounters(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut campaign: ResMut<CampaignState>,
    stocks: Res<PlayerStocks>,
    run_timer: Res<StageRunTimer>,
    combo: Res<ComboTracker>,
    comms: Option<Res<StoryCommsState>>,
    mut score: ResMut<ArenaScore>,
    mut status: ResMut<EncounterStatus>,
    mut state_commands: MessageWriter<GameStateCommand>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut story_events: MessageWriter<StoryTriggerEvent>,
    mut players: Query<(Entity, &KinematicBody, &mut DamagePercent), With<Player>>,
    alive_enemies: Query<Entity, With<EnemyFighter>>,
    mut encounters: Query<(Entity, &mut LockdownEncounter)>,
) {
    let stage = campaign.active_stage;
    let gate_ring_rgb = stage.meta().gate_ring_rgb;
    let dt = fixed_time.delta_secs();
    if status.banner_timer > 0.0 {
        status.banner_timer = (status.banner_timer - dt).max(0.0);
        if status.banner_timer <= 0.0 {
            status.banner_text.clear();
        }
    }
    if status.finale_ko_slowmo_timer > 0.0 {
        status.finale_ko_slowmo_timer = (status.finale_ko_slowmo_timer - dt).max(0.0);
    }

    if let Some(ref mut v_timer) = status.victory_delay_timer {
        *v_timer -= dt;
        if *v_timer <= 0.0 {
            status.victory_delay_timer = None;
            let rank = score.compute_stage_rank_with_stocks(
                run_timer.elapsed_secs,
                combo.best_hits,
                stocks.remaining,
                stocks.continues_used,
            );
            let relics = comms
                .as_deref()
                .map_or([false; 3], |c| c.found_relics);
            if !campaign.is_final_act() {
                let act_id = campaign.active_act_meta().id;
                campaign.record_act_clear(act_id, rank, run_timer.elapsed_secs, relics);
                state_commands.write(GameStateCommand::ActCleared);
            } else {
                campaign.record_stage_stats(stage, rank, run_timer.elapsed_secs, relics);
                if stage.meta().ends_campaign {
                    state_commands.write(GameStateCommand::EnterEnding);
                } else {
                    state_commands.write(GameStateCommand::StageCleared);
                }
            }
        }
    }

    let Ok((player_entity, player_body, mut player_pct)) = players.single_mut() else {
        return;
    };

    let mut any_active = false;

    for (enc_entity, mut enc) in &mut encounters {
        match enc.phase {
            EncounterPhase::Idle => {
                if player_body.position.x >= enc.trigger_x
                    && player_body.position.x <= enc.max_x
                    && player_body.position.y >= enc.floor_y - 35.0
                {
                    enc.phase = EncounterPhase::Active;
                    enc.current_wave = 0;

                    // Slam shut glowing laser lockdown gates!
                    let gate_rects = [Some(enc.left_gate_rect()), enc.right_gate_rect()];
                    for (rect, side) in gate_rects.into_iter().zip(["L", "R"]) {
                        let Some(rect) = rect else {
                            continue;
                        };
                        let gate = commands
                            .spawn((
                                Name::new(format!("LockdownGate_{}_{side}", enc.id)),
                                LockdownGate {
                                    encounter_id: enc.id,
                                    is_boss: enc.is_boss,
                                    floor_y: enc.floor_y,
                                },
                                LockdownBarrier,
                                rect,
                            ))
                            .id();
                        enc.gate_entities.push(gate);
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: Vec2::new(rect.center.x, enc.floor_y + 42.0),
                            max_radius: 46.0,
                            color_rgb: gate_ring_rgb,
                        });
                    }
                    // Levy closed it, so he is in it until it clears.
                    commands.entity(player_entity).insert(LockdownSealed {
                        encounter: enc_entity,
                    });

                    // Spawn Wave 0 enemies (or Boss!)
                    spawn_encounter_wave(&mut commands, enc_entity, &mut enc, 0, &mut vis_events);

                    if enc.is_boss {
                        let intro_beat = campaign.active_act_meta().lockdown_beat;
                        story_events.write(StoryTriggerEvent(intro_beat));
                    }

                    status.banner_text = if enc.is_boss {
                        format!("BOSS LOCKDOWN  •  {}", enc.title)
                    } else {
                        format!(
                            "AMBUSH! {}  •  WAVE 1/{}",
                            enc.title,
                            enc.total_waves()
                        )
                    };
                    status.banner_timer = 2.8;
                }
            }
            EncounterPhase::Active => {
                any_active = true;
                // Prune defeated enemies
                enc.active_enemies
                    .retain(|&e| alive_enemies.get(e).is_ok());

                if enc.active_enemies.is_empty() {
                    if enc.current_wave + 1 < enc.waves.len() {
                        enc.current_wave += 1;
                        let wave_idx = enc.current_wave;
                        spawn_encounter_wave(
                            &mut commands,
                            enc_entity,
                            &mut enc,
                            wave_idx,
                            &mut vis_events,
                        );
                        status.banner_text = format!(
                            "{}  •  WAVE {}/{} — REINFORCEMENTS!",
                            enc.title,
                            wave_idx + 1,
                            enc.total_waves()
                        );
                        status.banner_timer = 2.4;
                    } else {
                        // ENCOUNTER CLEARED! Shatter laser gates & reward player!
                        enc.phase = EncounterPhase::Cleared;
                        score.encounters_cleared += 1;
                        for gate in enc.gate_entities.drain(..) {
                            if let Ok(mut ec) = commands.get_entity(gate) {
                                ec.despawn();
                            }
                        }
                        vis_events.write(CombatVisualEvent::CounterTrigger {
                            pos: Vec2::new(enc.max_x - 16.0, enc.floor_y + 48.0),
                        });

                        // Restore -40% Smash damage (clamped at 0%) upon clearing an ambush!
                        player_pct.0 = (player_pct.0 - 40.0).max(0.0);

                        if enc.is_boss {
                            // The act's own clear line, banner and pause before its results
                            // (an act before the zone's last opens the next act).
                            let act = campaign.active_act_meta();
                            story_events.write(StoryTriggerEvent(act.clear_beat));
                            status.banner_text = act.clear_banner.to_string();
                            status.banner_timer = 4.0;
                            status.victory_delay_timer = Some(act.victory_delay);
                        } else {
                            status.banner_text =
                                format!("{} CLEARED  •  GATE OPEN — ADVANCE!", enc.title);
                            status.banner_timer = 2.8;
                        }
                        any_active = false;
                        continue;
                    }
                }

                status.active_title = Some(enc.title.clone());
                status.is_boss = enc.is_boss;
                status.current_wave = enc.current_wave + 1;
                status.total_waves = enc.total_waves();
                status.enemies_remaining = enc.active_enemies.len();
                status.camera_lock_center = Some(enc.arena_center);
            }
            EncounterPhase::Cleared => {}
        }
    }

    if !any_active {
        status.active_title = None;
        status.is_boss = false;
        status.enemies_remaining = 0;
        status.camera_lock_center = None;
    }
}

/// Spawns 2 compact combat waves onto rising Stage 3 [`ElevatorShaft`] combat lifts
/// with open side blast zones so Levy can Smash enemies off the moving elevator!
fn update_elevator_ambushes(
    mut commands: Commands,
    mut status: ResMut<EncounterStatus>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut shafts: Query<(Entity, &mut ElevatorShaft, Option<&LiftAmbushPlan>)>,
) {
    for (shaft_entity, mut shaft, plan) in &mut shafts {
        if !shaft.active || shaft.completed {
            continue;
        }
        let prog = shaft.progress();
        let cx = shaft.center_x;
        let deck_y = shaft.current_y;
        let shelf_x = shaft.shelf_offset();
        if let Some(plan) = plan {
            let wave = if prog >= 0.16 && !shaft.spawned_wave1 {
                shaft.spawned_wave1 = true;
                0
            } else if prog >= 0.56 && !shaft.spawned_wave2 {
                shaft.spawned_wave2 = true;
                1
            } else {
                continue;
            };
            for (i, &arch) in plan.waves[wave].iter().take(3).enumerate() {
                let pos = Vec2::new(cx, deck_y) + LiftAmbushPlan::slot_offset(i, shelf_x);
                let e = spawn_stage_enemy(&mut commands, arch, pos, true, None);
                commands.entity(e).insert(LiftAmbusher {
                    shaft: shaft_entity,
                });
                vis_events.write(CombatVisualEvent::EnemyBlink {
                    from: pos + Vec2::new(0.0, 56.0),
                    to: pos,
                });
            }
            status.banner_text = if wave == 0 {
                format!("{}  •  WAVE 1/2 — SMASH FOES OFF THE LIFT!", plan.title)
            } else {
                format!("{}  •  WAVE 2/2 — HOLD THE DECK!", plan.title)
            };
            status.banner_timer = 2.6;
            continue;
        }
        if prog >= 0.16 && !shaft.spawned_wave1 {
            shaft.spawned_wave1 = true;
            let wave1 = [
                (EnemyArchetype::LightStriker, Vec2::new(cx - 105.0, deck_y + 98.0)),
                (EnemyArchetype::ArcaneZoner, Vec2::new(cx + 105.0, deck_y + 98.0)),
            ];
            for (arch, pos) in wave1 {
                spawn_stage_enemy(&mut commands, arch, pos, true, None);
                vis_events.write(CombatVisualEvent::EnemyBlink {
                    from: pos + Vec2::new(0.0, 56.0),
                    to: pos,
                });
            }
            status.banner_text =
                "ORBITAL ASCENT  •  WAVE 1/2 — SMASH FOES OFF THE LIFT!".to_string();
            status.banner_timer = 2.6;
        } else if prog >= 0.56 && !shaft.spawned_wave2 {
            shaft.spawned_wave2 = true;
            let wave2 = [
                (EnemyArchetype::ShadowAssassin, Vec2::new(cx - 105.0, deck_y + 98.0)),
                (EnemyArchetype::ArcaneZoner, Vec2::new(cx, deck_y + 28.0)),
                (EnemyArchetype::ShadowAssassin, Vec2::new(cx + 105.0, deck_y + 98.0)),
            ];
            for (arch, pos) in wave2 {
                spawn_stage_enemy(&mut commands, arch, pos, true, None);
                vis_events.write(CombatVisualEvent::EnemyBlink {
                    from: pos + Vec2::new(0.0, 56.0),
                    to: pos,
                });
            }
            status.banner_text = "ORBITAL ASCENT  •  WAVE 2/2 — INTERCEPTOR SQUAD!".to_string();
            status.banner_timer = 2.6;
        }
    }
}

/// Spawns a wave into the arena. Every wave enemy is sealed in, wherever its spawn point is.
fn spawn_encounter_wave(
    commands: &mut Commands,
    enc_entity: Entity,
    enc: &mut LockdownEncounter,
    wave_idx: usize,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let Some(wave) = enc.waves.get(wave_idx) else {
        return;
    };
    let bounds = Some((enc.min_x + 28.0, enc.max_x - 28.0));
    for &(arch, pos) in wave {
        let e = match arch {
            EnemyArchetype::FoundryBoss => spawn_foundry_boss(commands, pos, enc.min_x, enc.max_x),
            EnemyArchetype::CryoBoss => spawn_cryo_boss(commands, pos, enc.min_x, enc.max_x),
            EnemyArchetype::VoltBoss => spawn_volt_boss(commands, pos, enc.min_x, enc.max_x),
            EnemyArchetype::ArchitectBoss => {
                spawn_architect_boss(commands, pos, enc.min_x, enc.max_x)
            }
            _ => spawn_stage_enemy(commands, arch, pos, true, bounds),
        };
        if arch.is_boss() {
            commands.entity(e).insert(BossEngageHold {
                remaining: BOSS_ENGAGE_HOLD_SECS,
            });
        }
        commands.entity(e).insert(LockdownSealed {
            encounter: enc_entity,
        });
        enc.active_enemies.push(e);
        vis_events.write(CombatVisualEvent::EnemyBlink {
            from: pos + Vec2::new(0.0, 56.0),
            to: pos,
        });
    }
}

/// Subtracts damage from [`EnemyHealth`] on confirmed hits, triggers 2-Phase & 3-Phase Boss
/// transitions (including THE ARCHITECT's Phase 2 Echoes & Phase 3 Overdrive Resonance!),
/// and detonates a dramatic Smash KO burst when an enemy's HP reaches `0`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn apply_enemy_hp_damage_and_kos(
    mut commands: Commands,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut score: ResMut<ArenaScore>,
    mut enc_status: ResMut<EncounterStatus>,
    mut boss_grav: ResMut<BossGravityOverride>,
    mut overdrive: ResMut<OverdriveResonance>,
    mut ko_events: MessageWriter<BlastZoneKoEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut strain_events: MessageWriter<BossArmorStrainEvent>,
    mut players: Query<&mut KinematicBody, (With<Player>, Without<EnemyFighter>)>,
    mut enemies: Query<(
        &EnemyFighter,
        &mut KinematicBody,
        &DamagePercent,
        &mut EnemyHealth,
        Option<&mut BossState>,
        Option<&mut KnockbackWeight>,
    )>,
) {
    let mut defeated_set: HashSet<Entity> = HashSet::new();

    for ev in hit_events.read() {
        if defeated_set.contains(&ev.target) {
            continue;
        }
        let Ok((fighter, mut body, percent, mut hp, mut maybe_boss, mut maybe_kb_w)) =
            enemies.get_mut(ev.target)
        else {
            continue;
        };
        hp.current = (hp.current - ev.damage).max(0.0);

        if let Some(ref mut boss) = maybe_boss {
            let mut phase_transitioned = false;
            let phase2_threshold = match fighter.archetype {
                EnemyArchetype::ArchitectBoss => 0.65,
                _ => 0.50,
            };
            if !boss.enraged_triggered
                && hp.current > 0.0
                && hp.current <= hp.max * phase2_threshold
            {
                phase_transitioned = true;
                boss.enraged_triggered = true;
                boss.phase = 2;
                boss.combo_hits = 0;
                boss.combo_damage = 0.0;
                boss.combo_window_timer = 0.0;
                boss.breakout_cooldown = 1.2;
                enc_status.boss_phase = 2;
                let invuln_secs = match fighter.archetype {
                    EnemyArchetype::ArchitectBoss => 0.90,
                    EnemyArchetype::VoltBoss => 0.65,
                    _ => 0.45,
                };
                if fighter.archetype == EnemyArchetype::ArchitectBoss {
                    boss.gravity_cycle_timer = 1.6;
                    boss.gravity_warn_timer = 0.0;
                }
                commands
                    .entity(ev.target)
                    .insert(Invulnerable::new(invuln_secs));
                vis_events.write(CombatVisualEvent::CounterTrigger { pos: body.position });
                let (ring_rgb, banner) = match fighter.archetype {
                    EnemyArchetype::CryoBoss => (
                        [0.45, 3.8, 5.6],
                        "BOREALIS: ABSOLUTE ZERO OVERDRIVE  •  PHASE 2!",
                    ),
                    EnemyArchetype::VoltBoss => (
                        [3.6, 1.4, 5.8],
                        "VEX-9: OVERDRIVE ENGAGED!  •  PHASE 2!",
                    ),
                    EnemyArchetype::ArchitectBoss => (
                        [5.5, 1.55, 0.55],
                        "THE ARCHITECT: \"CONVERGING ALL SECTORS.\"  •  PHASE 2: ECHOES OF 2085!",
                    ),
                    _ => ([5.2, 2.2, 0.35], "VULCANUS OVERDRIVE  •  PHASE 2!"),
                };
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: body.position,
                    max_radius: 96.0,
                    color_rgb: ring_rgb,
                });
                enc_status.banner_text = banner.to_string();
                enc_status.banner_timer = 3.2;
            }

            // Stage 4 Final Boss THE ARCHITECT — Phase 3 (< 25% HP): TEMPORAL BREACH (CLIMAX)!
            if fighter.archetype == EnemyArchetype::ArchitectBoss
                && !boss.phase3_triggered
                && hp.current > 0.0
                && hp.current <= hp.max * 0.25
            {
                phase_transitioned = true;
                boss.phase3_triggered = true;
                boss.enraged_triggered = true;
                boss.phase = 3;
                boss.combo_hits = 0;
                boss.combo_damage = 0.0;
                boss.combo_window_timer = 0.0;
                boss.breakout_cooldown = 1.2;
                boss.gravity_inverted_active = false;
                boss.gravity_warn_timer = 0.0;
                enc_status.boss_phase = 3;
                enc_status.boss_climax_active = true;
                boss_grav.low_g_scale = Some(0.55);
                overdrive.active = true;
                if let Some(ref mut kw) = maybe_kb_w {
                    // Phase 3 takes REAL Smash knockback during Overdrive Resonance!
                    kw.0 = 0.88;
                }
                for mut p_body in &mut players {
                    p_body.gravity_sign = 1.0;
                    p_body.gravity_scale = 0.55;
                }
                let center_x = (boss.arena_min_x + boss.arena_max_x) * 0.5;
                let well_y = (fighter.home_pos.y + 72.0).max(body.position.y + 56.0);
                for ox in [-155.0_f32, 155.0_f32] {
                    let wx = (center_x + ox)
                        .clamp(boss.arena_min_x + 36.0, boss.arena_max_x - 36.0);
                    commands.spawn((
                        Name::new("ArchitectPhase3Singularity"),
                        SingularityWell::temporary(Vec2::new(wx, well_y), 170.0, 440.0, 6.0),
                        Transform::from_xyz(wx, well_y, -0.5),
                        Visibility::default(),
                    ));
                }
                commands.entity(ev.target).insert(Invulnerable::new(0.95));
                vis_events.write(CombatVisualEvent::CounterTrigger { pos: body.position });
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: body.position,
                    max_radius: 130.0,
                    color_rgb: [5.6, 2.4, 0.65],
                });
                enc_status.banner_text =
                    "TEMPORAL BREACH! OVERDRIVE RESONANCE  •  FINAL PHASE!".to_string();
                enc_status.banner_timer = 3.6;
            }

            // Boss Anti-Stunlock Combo-Breakout Super-Armor:
            // Absorbing >= 7 rapid hits OR >= 45% damage inside a continuous < 1.2s hit window
            // triggers Super-Armor Breakout (gold flash, shockwave pushback / teleport escape, 0.5s invuln)!
            if !phase_transitioned && hp.current > 0.0 && boss.breakout_cooldown <= 0.0 {
                if boss.combo_window_timer <= 0.0 {
                    boss.combo_hits = 0;
                    boss.combo_damage = 0.0;
                }
                let band_before = ArmorStrainBand::from_pressure(breakout_pressure(boss));
                boss.combo_hits = boss.combo_hits.saturating_add(1);
                boss.combo_damage += ev.damage;
                boss.combo_window_timer = BOSS_COMBO_WINDOW_SECS;

                if boss.combo_hits < BOSS_BREAKOUT_HITS && boss.combo_damage < BOSS_BREAKOUT_DAMAGE
                {
                    // Telegraph only: tell audio the armor just strained into a hotter band.
                    let pressure = breakout_pressure(boss);
                    let band = ArmorStrainBand::from_pressure(pressure);
                    if band > band_before {
                        strain_events.write(BossArmorStrainEvent {
                            boss: ev.target,
                            pos: body.position,
                            band,
                            pressure,
                        });
                    }
                }

                if boss.combo_hits >= BOSS_BREAKOUT_HITS
                    || boss.combo_damage >= BOSS_BREAKOUT_DAMAGE
                {
                    boss.combo_hits = 0;
                    boss.combo_damage = 0.0;
                    boss.combo_window_timer = 0.0;
                    boss.breakout_flash_timer = 0.55;
                    boss.breakout_cooldown = 1.60;
                    commands
                        .entity(ev.target)
                        .remove::<Hitstun>()
                        .remove::<Hitstop>()
                        .remove::<LaunchTumble>()
                        .insert(Invulnerable::new(0.50));

                    let burst_origin = body.position;
                    let is_teleporter = matches!(
                        fighter.archetype,
                        EnemyArchetype::VoltBoss | EnemyArchetype::ArchitectBoss
                    );
                    if is_teleporter {
                        let mid_x = (boss.arena_min_x + boss.arena_max_x) * 0.5;
                        let escape_x = if burst_origin.x <= mid_x {
                            (boss.arena_max_x - 72.0).max(mid_x + 40.0)
                        } else {
                            (boss.arena_min_x + 72.0).min(mid_x - 40.0)
                        };
                        body.position.x =
                            escape_x.clamp(boss.arena_min_x + 32.0, boss.arena_max_x - 32.0);
                        body.velocity = Vec2::new(0.0, 120.0);
                        body.ground_speed = 0.0;
                        vis_events.write(CombatVisualEvent::EnemyBlink {
                            from: burst_origin,
                            to: body.position,
                        });
                    } else {
                        body.velocity = Vec2::ZERO;
                        body.ground_speed = 0.0;
                    }

                    commands.spawn((
                        Name::new("BossBreakoutShockwave"),
                        DualSidedHitbox,
                        Hitbox {
                            owner: ev.target,
                            team: Team::Enemy,
                            offset: Vec2::ZERO,
                            radius: 96.0,
                            damage: 10.0,
                            base_kb: 310.0,
                            kb_scale: 2.2,
                            momentum_mult: 0.0,
                            angle_deg: 36.0,
                            attacker_speed: 0.0,
                            facing: body.facing,
                            lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                            piercing: true,
                            despawn_on_expire: true,
                            recoil_bounce_vy: None,
                            hit_entities: HashSet::new(),
                            is_charged: true,
                            min_hitstop_frames: 5,
                        },
                        Transform::from_xyz(burst_origin.x, burst_origin.y, 2.0),
                    ));
                    vis_events.write(CombatVisualEvent::CounterTrigger { pos: burst_origin });
                    vis_events.write(CombatVisualEvent::ShockwaveRing {
                        pos: burst_origin,
                        max_radius: 108.0,
                        color_rgb: [6.0, 5.2, 2.2],
                    });
                }
            }
        }

        if hp.current <= 0.0 {
            defeated_set.insert(ev.target);
            score.ko_count += 1;

            let edge = if ev.knockback_vec.x >= 0.0 {
                BlastEdge::Right
            } else {
                BlastEdge::Left
            };
            ko_events.write(BlastZoneKoEvent {
                is_player: false,
                archetype: Some(fighter.archetype),
                ko_pos: body.position,
                edge,
                final_percent: percent.0,
            });
            let is_boss = fighter.archetype.is_boss();
            let ko_rgb = match fighter.archetype {
                EnemyArchetype::CryoBoss => [0.45, 4.0, 5.8],
                EnemyArchetype::VoltBoss => [3.6, 1.4, 5.8],
                EnemyArchetype::ArchitectBoss => [5.8, 1.85, 0.60],
                _ => [5.2, 2.8, 0.45],
            };
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: body.position,
                max_radius: if fighter.archetype == EnemyArchetype::ArchitectBoss {
                    150.0
                } else if is_boss {
                    110.0
                } else {
                    44.0
                },
                color_rgb: ko_rgb,
            });
            if is_boss {
                vis_events.write(CombatVisualEvent::CounterTrigger { pos: body.position });
                vis_events.write(CombatVisualEvent::GroundSlam { pos: body.position });
            }
            if fighter.archetype == EnemyArchetype::ArchitectBoss {
                enc_status.finale_ko_slowmo_timer = 1.65;
                enc_status.boss_climax_active = false;
                boss_grav.low_g_scale = None;
                overdrive.active = false;
                for mut p_body in &mut players {
                    p_body.gravity_sign = 1.0;
                    p_body.gravity_scale = 1.0;
                }
            }

            if fighter.respawns {
                commands.spawn((
                    Name::new("PendingEnemyRespawn"),
                    PendingEnemyRespawn {
                        archetype: fighter.archetype,
                        home_pos: fighter.home_pos,
                        timer: Timer::from_seconds(ENEMY_KO_RESPAWN_SECS, TimerMode::Once),
                    },
                ));
            }
            commands.entity(ev.target).despawn();
        }
    }
}

/// Multi-phase End-of-Level Boss AI for Stages 1–4 (*VULCANUS*, *BOREALIS*, *VEX-9*, *THE ARCHITECT*)!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_boss_ai(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    comms: Option<Res<StoryCommsState>>,
    mut world_era: ResMut<WorldEra>,
    mut enc_status: ResMut<EncounterStatus>,
    mut players: Query<(Entity, &mut KinematicBody), (With<Player>, Without<EnemyFighter>)>,
    active_echoes: Query<&BossHologramEcho>,
    active_ice_walls: Query<(Entity, &BreakableIceWall)>,
    active_decoys: Query<&Vex9DecoyClone>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut move_events: MessageWriter<MovementEvent>,
    mut bosses: Query<(
        Entity,
        &mut EnemyFighter,
        &mut BossState,
        &mut KinematicBody,
        &EnemyHealth,
        Option<&Hitstop>,
        Option<&Hitstun>,
        Option<&mut BossEngageHold>,
    )>,
) {
    let dt = fixed_time.delta_secs();
    let Ok((player_entity, mut p_body)) = players.single_mut() else {
        return;
    };
    let p_pos = p_body.position;
    let p_facing = p_body.facing;

    // Pause boss AI cleanly during the pre-boss monologue so bosses never attack or get attacked mid-speech!
    if comms.as_deref().is_some_and(StoryCommsState::is_boss_intro_active) {
        for (_, mut fighter, boss, mut body, _, _, _, _) in &mut bosses {
            body.position.x = body.position.x.clamp(boss.arena_min_x, boss.arena_max_x);
            body.ground_speed = 0.0;
            body.velocity.x = 0.0;
            if body.levitating {
                body.velocity.y = 0.0;
            }
            body.facing = if p_pos.x >= body.position.x { 1.0 } else { -1.0 };
            fighter.state = EnemyAiState::Patrol;
        }
        return;
    }

    let echo_count = active_echoes.iter().count();
    let decoy_count = active_decoys.iter().count();
    let ice_wall_list: Vec<(Entity, f32)> = active_ice_walls
        .iter()
        .map(|(e, w)| (e, w.lifetime))
        .collect();

    for (entity, mut fighter, mut boss, mut body, hp, hitstop, hitstun, engage_hold) in &mut bosses {
        enc_status.boss_phase = boss.phase;
        boss.breakout_flash_timer = (boss.breakout_flash_timer - dt).max(0.0);
        boss.breakout_cooldown = (boss.breakout_cooldown - dt).max(0.0);
        if boss.combo_window_timer > 0.0 {
            boss.combo_window_timer = (boss.combo_window_timer - dt).max(0.0);
            if boss.combo_window_timer <= 0.0 {
                boss.combo_hits = 0;
                boss.combo_damage = 0.0;
            }
        }
        if hitstop.is_some_and(Hitstop::is_active) {
            continue;
        }

        // Fresh from its lockdown: square up to Levy for a beat before the first attack.
        if let Some(mut hold) = engage_hold {
            hold.remaining -= dt;
            if hitstun.is_none() {
                body.ground_speed = 0.0;
                body.velocity.x = 0.0;
                if body.levitating {
                    body.velocity.y = 0.0;
                }
            }
            body.facing = if p_pos.x >= body.position.x { 1.0 } else { -1.0 };
            fighter.state = EnemyAiState::Patrol;
            if hold.remaining <= 0.0 {
                commands.entity(entity).remove::<BossEngageHold>();
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: body.position,
                    max_radius: 84.0,
                    color_rgb: [4.2, 3.0, 1.6],
                });
            }
            continue;
        }

        fighter.jump_cooldown = (fighter.jump_cooldown - dt).max(0.0);
        fighter.special_cooldown = (fighter.special_cooldown - dt).max(0.0);

        // Dedicated Cryo Control & Terrain Specialist AI for Stage 2 Boss: BOREALIS!
        if fighter.archetype == EnemyArchetype::CryoBoss {
            update_borealis_boss_ai(
                &mut commands,
                entity,
                &mut fighter,
                &mut boss,
                &mut body,
                hitstun,
                p_pos,
                &ice_wall_list,
                dt,
                &mut vis_events,
            );
            continue;
        }

        // Dedicated Hyper-Speed Teleporting Rival AI for Stage 3 Boss: DIRECTORATE ACE VEX-9!
        if fighter.archetype == EnemyArchetype::VoltBoss {
            update_vex9_boss_ai(
                &mut commands,
                entity,
                &mut fighter,
                &mut boss,
                &mut body,
                hitstun,
                p_pos,
                p_facing,
                hp.ratio(),
                decoy_count,
                dt,
                &mut vis_events,
            );
            continue;
        }

        // Dedicated Always-Levitating 3-Phase Finale AI for Stage 4 Boss: THE ARCHITECT!
        if fighter.archetype == EnemyArchetype::ArchitectBoss {
            update_architect_boss_ai(
                &mut commands,
                entity,
                player_entity,
                &mut fighter,
                &mut boss,
                &mut body,
                &mut p_body,
                hitstun,
                echo_count,
                dt,
                &mut world_era,
                &mut vis_events,
                &mut move_events,
            );
            continue;
        }

        // Stage 1 Boss: IRON TITAN VULCANUS (heavy melee bruiser & tremor shockwave titan)
        body.position.x = body.position.x.clamp(boss.arena_min_x, boss.arena_max_x);
        let is_cryo = false;
        let boss_rgb: [f32; 3] = [5.2, 2.0, 0.35];

        // Detect touchdown from Leap Tremor / Permafrost Shatter Slam -> unleash dual floor waves!
        if boss.slam_pending && body.state == MovementState::Grounded && body.velocity.y <= 0.0 {
            boss.slam_pending = false;
            let slam_pos = Vec2::new(body.position.x, body.feet_y() + 10.0);
            commands.spawn((
                Name::new(if is_cryo {
                    "BorealisPermafrostSlam"
                } else {
                    "BossTremorSlamHitbox"
                }),
                Hitbox {
                    owner: entity,
                    team: Team::Enemy,
                    offset: Vec2::ZERO,
                    radius: if is_cryo { 72.0 } else { 68.0 },
                    damage: 19.0,
                    base_kb: 255.0,
                    kb_scale: 2.8,
                    momentum_mult: 0.0,
                    angle_deg: 68.0,
                    attacker_speed: 0.0,
                    facing: body.facing,
                    lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                    piercing: true,
                    despawn_on_expire: true,
                    recoil_bounce_vy: None,
                    hit_entities: HashSet::new(),
                    is_charged: true,
                    min_hitstop_frames: 7,
                },
                Transform::from_xyz(slam_pos.x, slam_pos.y, 1.5),
            ));
            // Roll twin ground-skimming magma or glacial frost waves left and right across the Boss Deck!
            for dir in [-1.0_f32, 1.0_f32] {
                let speed = if is_cryo {
                    if boss.phase >= 2 { 320.0 } else { 260.0 }
                } else if boss.phase >= 2 {
                    275.0
                } else {
                    225.0
                };
                commands.spawn((
                    Name::new(if is_cryo {
                        "BossCryoFrostWave"
                    } else {
                        "BossMagmaWave"
                    }),
                    TurretProjectile {
                        velocity: Vec2::new(dir * speed, 0.0),
                        is_arcane: false,
                        is_magma_wave: !is_cryo,
                        is_cryo_wave: is_cryo,
                        is_volt_wave: false,
                        is_golden_lance: false,
                    },
                    Hitbox {
                        owner: entity,
                        team: Team::Enemy,
                        offset: Vec2::ZERO,
                        radius: 12.0,
                        damage: 13.0,
                        base_kb: 185.0,
                        kb_scale: 1.9,
                        momentum_mult: 0.0,
                        angle_deg: 58.0,
                        attacker_speed: 0.0,
                        facing: dir,
                        lifetime: Timer::from_seconds(1.85, TimerMode::Once),
                        piercing: false,
                        despawn_on_expire: true,
                        recoil_bounce_vy: None,
                        hit_entities: HashSet::new(),
                        is_charged: true,
                        min_hitstop_frames: 4,
                    },
                    Transform::from_xyz(slam_pos.x + dir * 24.0, body.feet_y() + 14.0, 3.2),
                    Visibility::default(),
                ));
            }
            vis_events.write(CombatVisualEvent::GroundSlam { pos: slam_pos });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: slam_pos,
                max_radius: 78.0,
                color_rgb: boss_rgb,
            });
            fighter.state = EnemyAiState::Recovery {
                remaining: if boss.phase >= 2 { 0.58 } else { 0.86 },
            };
            continue;
        }

        // Boss resists micro-stagger during attacks, only cancels Chase/Patrol on hitstun
        if hitstun.is_some_and(Hitstun::is_active)
            && matches!(fighter.state, EnemyAiState::Patrol | EnemyAiState::Chase)
        {
            continue;
        }

        let delta = p_pos - body.position;
        let dist = delta.length();
        let phase_speed = if boss.phase >= 2 { 1.28 } else { 1.0 };

        match fighter.state {
            EnemyAiState::Patrol => {
                fighter.state = EnemyAiState::Chase;
            }
            EnemyAiState::Chase => {
                let desired_dir = if delta.x.abs() > 10.0 {
                    delta.x.signum()
                } else {
                    body.facing
                };
                body.facing = desired_dir;

                let spd = desired_dir * fighter.archetype.move_speed() * phase_speed;
                if body.state == MovementState::Grounded {
                    body.ground_speed = spd;
                    body.velocity.x = spd;
                } else {
                    body.velocity.x = body.velocity.x.lerp(spd, (dt * 4.0).min(1.0));
                }

                // Choose next telegraphed Boss pattern!
                let close_range = if is_cryo { 88.0 } else { 82.0 };
                if dist <= close_range && delta.y.abs() < 48.0 {
                    // Close range: Greataxe / Cryo Halberd Cleave (prime Down-B Counter punish!)
                    body.ground_speed = 0.0;
                    body.velocity.x *= 0.2;
                    fighter.attack_variant = 0;
                    fighter.state = EnemyAiState::Telegraph {
                        remaining: if boss.phase >= 2 { 0.40 } else { 0.50 },
                    };
                } else if fighter.special_cooldown <= 0.0 && body.state == MovementState::Grounded {
                    body.ground_speed = 0.0;
                    body.velocity.x = 0.0;
                    let pattern_count = if is_cryo {
                        if boss.phase >= 2 { 5 } else { 3 }
                    } else if boss.phase >= 2 {
                        4
                    } else {
                        2
                    };
                    boss.pattern_step = (boss.pattern_step + 1) % pattern_count;
                    match boss.pattern_step {
                        0 => {
                            // Pattern A: Magma Bull-Rush (Vulcanus) / Permafrost Flash-Glide (Borealis)
                            fighter.attack_variant = 3;
                            fighter.state = EnemyAiState::Telegraph {
                                remaining: if boss.phase >= 2 { 0.44 } else { 0.56 },
                            };
                        }
                        1 => {
                            // Pattern B: Leap Tremor Slam / Permafrost Shatter Slam!
                            fighter.attack_variant = 1;
                            fighter.state = EnemyAiState::Telegraph {
                                remaining: if boss.phase >= 2 { 0.42 } else { 0.52 },
                            };
                        }
                        2 => {
                            // Pattern C: Forge Volley (Vulcanus P2) / Cryo Prism Laser Fan (Borealis P1+P2)!
                            let aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            boss.locked_aim_dir = aim_dir;
                            let origin = body.position + Vec2::new(body.facing * 26.0, 10.0);
                            fighter.attack_variant = 2;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.48 };
                            vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                                origin,
                                target_dir: aim_dir,
                                duration: 0.48,
                            });
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: origin,
                                max_radius: 34.0,
                                color_rgb: boss_rgb,
                            });
                        }
                        3 => {
                            // Pattern D (Phase 2): TITAN CYCLONE / BLIZZARD HALBERD WHIRLWIND (360° sword_spin)!
                            fighter.attack_variant = 6;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.50 };
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position,
                                max_radius: 52.0,
                                color_rgb: boss_rgb,
                            });
                        }
                        _ => {
                            // Pattern E (Borealis Phase 2): STASIS FROST PILLAR ERUPTIONS!
                            fighter.attack_variant = 7;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.46 };
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position + Vec2::new(0.0, 12.0),
                                max_radius: 44.0,
                                color_rgb: boss_rgb,
                            });
                        }
                    }
                }
            }
            EnemyAiState::Telegraph { mut remaining } => {
                body.ground_speed *= (1.0 - dt * 10.0).max(0.0);
                remaining -= dt;
                if remaining <= 0.0 {
                    match fighter.attack_variant {
                        // 0: Titan Greataxe / Glacial Halberd Cleave!
                        0 => {
                            let lunge = if is_cryo { 170.0 } else { 145.0 } * phase_speed;
                            body.ground_speed = body.facing * lunge;
                            body.velocity.x = body.ground_speed;
                            let offset = Vec2::new(if is_cryo { 42.0 } else { 38.0 }, 4.0);
                            let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                            commands.spawn((
                                Name::new("BossGreataxeCleave"),
                                AttachedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset,
                                    radius: if is_cryo { 33.0 } else { 30.0 },
                                    damage: 19.0,
                                    base_kb: 245.0,
                                    kb_scale: 2.7,
                                    momentum_mult: 0.25,
                                    angle_deg: 34.0,
                                    attacker_speed: body.speed(),
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.18, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 6,
                                },
                                Transform::from_xyz(pos.x, pos.y, 1.5),
                            ));
                            vis_events.write(CombatVisualEvent::SlashArc {
                                pos,
                                facing: body.facing,
                                angle_rad: 0.05,
                                radius: if is_cryo { 48.0 } else { 44.0 },
                                heavy: true,
                                color_rgb: boss_rgb,
                            });
                            fighter.state = EnemyAiState::Attacking { remaining: 0.22 };
                        }
                        // 1: Leap Foundry Tremor / Permafrost Shatter Slam!
                        1 => {
                            let jump_vx = (delta.x * 1.45).clamp(-260.0, 260.0);
                            body.velocity = Vec2::new(jump_vx, 485.0);
                            body.ground_speed = jump_vx;
                            body.state = MovementState::Airborne;
                            boss.slam_pending = true;
                            fighter.special_cooldown = if boss.phase >= 2 { 1.9 } else { 2.7 };
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position,
                                max_radius: 44.0,
                                color_rgb: boss_rgb,
                            });
                            fighter.state = EnemyAiState::Attacking { remaining: 0.85 };
                        }
                        // 2: Forge Volley (Vulcanus) / Cryo Prism Laser Fan (Borealis)!
                        2 => {
                            let base_dir = boss
                                .locked_aim_dir
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            let base_angle = base_dir.y.atan2(base_dir.x);
                            let origin = body.position + Vec2::new(body.facing * 26.0, 10.0);
                            let spreads: &[f32] = if is_cryo && boss.phase >= 2 {
                                &[-0.44, -0.22, 0.0, 0.22, 0.44]
                            } else {
                                &[-0.30, 0.0, 0.30]
                            };
                            let proj_speed = if is_cryo { 275.0 } else { 245.0 };
                            for &spread in spreads {
                                let a = base_angle + spread;
                                let vel = Vec2::new(a.cos(), a.sin()) * proj_speed;
                                commands.spawn((
                                    Name::new(if is_cryo {
                                        "BossCryoPrismBolt"
                                    } else {
                                        "BossForgeOrb"
                                    }),
                                    TurretProjectile {
                                        velocity: vel,
                                        is_arcane: false,
                                        is_magma_wave: !is_cryo,
                                        is_cryo_wave: is_cryo,
                                        is_volt_wave: false,
                                        is_golden_lance: false,
                                    },
                                    Hitbox {
                                        owner: entity,
                                        team: Team::Enemy,
                                        offset: Vec2::ZERO,
                                        radius: 9.0,
                                        damage: 12.0,
                                        base_kb: 175.0,
                                        kb_scale: 1.8,
                                        momentum_mult: 0.0,
                                        angle_deg: 36.0,
                                        attacker_speed: 0.0,
                                        facing: vel.x.signum(),
                                        lifetime: Timer::from_seconds(2.0, TimerMode::Once),
                                        piercing: false,
                                        despawn_on_expire: true,
                                        recoil_bounce_vy: None,
                                        hit_entities: HashSet::new(),
                                        is_charged: true,
                                        min_hitstop_frames: 4,
                                    },
                                    Transform::from_xyz(origin.x, origin.y, 3.2),
                                    Visibility::default(),
                                ));
                            }
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: origin,
                                max_radius: 44.0,
                                color_rgb: boss_rgb,
                            });
                            fighter.special_cooldown = if boss.phase >= 2 { 1.95 } else { 2.4 };
                            fighter.state = EnemyAiState::Attacking { remaining: 0.25 };
                        }
                        // 6: Phase 2 TITAN CYCLONE / BLIZZARD HALBERD WHIRLWIND (360° dual-sided spin!)
                        6 => {
                            let spin_spd = body.facing * if is_cryo { 230.0 } else { 195.0 };
                            body.ground_speed = spin_spd;
                            body.velocity.x = spin_spd;
                            commands.spawn((
                                Name::new("BossCycloneSpinHitbox"),
                                AttachedHitbox,
                                DualSidedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::new(0.0, 6.0),
                                    radius: 44.0,
                                    damage: 18.0,
                                    base_kb: 265.0,
                                    kb_scale: 2.8,
                                    momentum_mult: 0.20,
                                    angle_deg: 48.0,
                                    attacker_speed: spin_spd.abs(),
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.68, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 6,
                                },
                                Transform::from_xyz(body.position.x, body.position.y + 6.0, 1.5),
                            ));
                            vis_events.write(CombatVisualEvent::CycloneSpin {
                                pos: body.position + Vec2::new(0.0, 6.0),
                                radius: 52.0,
                                color_rgb: boss_rgb,
                            });
                            fighter.special_cooldown = 2.1;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.72 };
                        }
                        // 7: Borealis Phase 2 STASIS FROST PILLAR ERUPTIONS (twin telegraphed ice pillars!)
                        7 => {
                            let floor_y = body.feet_y();
                            for offset_x in [-72.0_f32, 0.0, 72.0] {
                                let px = (p_pos.x + offset_x)
                                    .clamp(boss.arena_min_x + 12.0, boss.arena_max_x - 12.0);
                                let rune_pos = Vec2::new(px, floor_y + 2.0);
                                commands.spawn((
                                    Name::new("BorealisStasisPillar"),
                                    PendingArcanePillar {
                                        owner: entity,
                                        pos: rune_pos,
                                        timer: 0.68,
                                        is_cryo: true,
                                        is_volt: false,
                                    },
                                ));
                                vis_events.write(CombatVisualEvent::ArcanePillarTelegraph {
                                    pos: rune_pos,
                                    duration: 0.68,
                                });
                            }
                            fighter.special_cooldown = 2.4;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.30 };
                        }
                        // 3: Magma Bull-Rush / Permafrost Flash-Glide Charge!
                        _ => {
                            let charge_spd = if is_cryo {
                                if boss.phase >= 2 { 415.0 } else { 355.0 }
                            } else if boss.phase >= 2 {
                                365.0
                            } else {
                                310.0
                            };
                            body.ground_speed = body.facing * charge_spd;
                            body.velocity.x = body.ground_speed;
                            let offset = Vec2::new(24.0, 0.0);
                            let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                            commands.spawn((
                                Name::new("BossBullRushHitbox"),
                                AttachedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset,
                                    radius: 26.0,
                                    damage: 18.0,
                                    base_kb: 240.0,
                                    kb_scale: 2.5,
                                    momentum_mult: 0.20,
                                    angle_deg: 42.0,
                                    attacker_speed: charge_spd,
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.46, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 6,
                                },
                                Transform::from_xyz(pos.x, pos.y, 1.5),
                            ));
                            vis_events.write(CombatVisualEvent::SideBlitz {
                                pos: body.position,
                                facing: body.facing,
                            });
                            fighter.special_cooldown = if boss.phase >= 2 { 1.8 } else { 2.5 };
                            fighter.state = EnemyAiState::Attacking { remaining: 0.48 };
                        }
                    }
                } else {
                    fighter.state = EnemyAiState::Telegraph { remaining };
                }
            }
            EnemyAiState::Attacking { mut remaining } => {
                // Keep Bull-Rush & Cyclone Spin momentum strong until timer expires or reaching arena edge
                if fighter.attack_variant == 3 || fighter.attack_variant == 6 {
                    let prev_rem = remaining;
                    if fighter.attack_variant == 6 && prev_rem > 0.36 && (prev_rem - dt) <= 0.36 {
                        vis_events.write(CombatVisualEvent::CycloneSpin {
                            pos: body.position + Vec2::new(0.0, 6.0),
                            radius: 52.0,
                            color_rgb: boss_rgb,
                        });
                    }
                    let at_wall = (body.position.x <= boss.arena_min_x + 4.0 && body.facing < 0.0)
                        || (body.position.x >= boss.arena_max_x - 4.0 && body.facing > 0.0);
                    if at_wall {
                        body.ground_speed = 0.0;
                        body.velocity.x = 0.0;
                        remaining = 0.0;
                    }
                }
                remaining -= dt;
                if remaining <= 0.0 {
                    boss.slam_pending = false;
                    fighter.state = EnemyAiState::Recovery {
                        remaining: if boss.phase >= 2 { 0.56 } else { 0.82 },
                    };
                } else {
                    fighter.state = EnemyAiState::Attacking { remaining };
                }
            }
            EnemyAiState::Recovery { mut remaining } => {
                body.ground_speed *= (1.0 - dt * 8.0).max(0.0);
                remaining -= dt;
                if remaining <= 0.0 {
                    fighter.attack_variant = 0;
                    fighter.state = EnemyAiState::Chase;
                } else {
                    fighter.state = EnemyAiState::Recovery { remaining };
                }
            }
        }
    }
}

/// Dedicated Cryo Control & Terrain Specialist AI for Stage 2 Boss *SUB-ZERO WARDEN: BOREALIS*:
/// Completely distinct from Vulcanus (zero heavy melee cleave / spin-to-win):
/// - **Summon Breakable Ice Walls:** Raises 1–2 tall crystalline [`BreakableIceWall`] pillars
///   blocking movement & uncharged Buster shots (shatterable with Charged Buster / Heavy Smash / Forge!).
/// - **Sliding Frost-Dash Charge:** Low-profile, high-speed ice slide leaving a `3.5s`
///   [`FreezingFloorZone`] trail (low traction + periodic frost-tick damage if grounded).
/// - **Ceiling Icicle Barrage:** `0.55s` glinting ceiling markers dropping 4–5 staggered [`FallingIcicle`] columns.
/// - **Phase 2 (`<= 50% HP`):** Combines twin flanking Ice Walls with Frost-Dash and tighter 5-column
///   Icicle Barrages while staying evasive and ranged!
#[allow(clippy::too_many_arguments)]
fn update_borealis_boss_ai(
    commands: &mut Commands,
    entity: Entity,
    fighter: &mut EnemyFighter,
    boss: &mut BossState,
    body: &mut KinematicBody,
    hitstun: Option<&Hitstun>,
    p_pos: Vec2,
    active_ice_walls: &[(Entity, f32)],
    dt: f32,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let cryo_rgb: [f32; 3] = [0.42, 3.8, 5.6];
    body.position.x = body.position.x.clamp(boss.arena_min_x, boss.arena_max_x);
    let floor_y = body.feet_y().min(fighter.home_pos.y - body.half_extents.y + 4.0);

    if hitstun.is_some_and(Hitstun::is_active)
        && matches!(fighter.state, EnemyAiState::Patrol | EnemyAiState::Chase)
    {
        return;
    }

    let delta = p_pos - body.position;
    let dist = delta.length();
    let phase_speed = if boss.phase >= 2 { 1.24 } else { 1.0 };

    match fighter.state {
        EnemyAiState::Patrol => {
            fighter.state = EnemyAiState::Chase;
        }
        EnemyAiState::Chase => {
            let to_player_dir = if delta.x.abs() > 8.0 {
                delta.x.signum()
            } else {
                body.facing
            };
            body.facing = to_player_dir;

            // Ranged / evasive Cryo Specialist spacing: glide back if Levy rushes inside 140px!
            let desired_move = if dist < 140.0 {
                let away = -to_player_dir;
                let near_edge = (body.position.x <= boss.arena_min_x + 42.0 && away < 0.0)
                    || (body.position.x >= boss.arena_max_x - 42.0 && away > 0.0);
                if near_edge { 0.0 } else { away * 1.12 }
            } else if dist > 340.0 {
                to_player_dir * 0.88
            } else {
                0.0
            };
            let spd = desired_move * fighter.archetype.move_speed() * phase_speed;
            if body.state == MovementState::Grounded {
                body.ground_speed = spd;
                body.velocity.x = spd;
            } else {
                body.velocity.x = body.velocity.x.lerp(spd, (dt * 4.5).min(1.0));
            }

            if fighter.special_cooldown <= 0.0 && body.state == MovementState::Grounded {
                body.ground_speed = 0.0;
                body.velocity.x = 0.0;
                boss.pattern_step = (boss.pattern_step + 1) % 4;
                match boss.pattern_step {
                    // 0 -> Variant 1: Summon Breakable Ice Wall(s) (1 in P1, twin flanking in P2!)
                    0 => {
                        fighter.attack_variant = 1;
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: if boss.phase >= 2 { 0.36 } else { 0.44 },
                        };
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: Vec2::new(body.position.x, floor_y + 8.0),
                            max_radius: 48.0,
                            color_rgb: cryo_rgb,
                        });
                    }
                    // 1 -> Variant 3: Low-Profile Sliding Frost-Dash Charge + FreezingFloorZone trail!
                    1 => {
                        fighter.attack_variant = 3;
                        let dash_dir = if delta.x.abs() > 24.0 {
                            delta.x.signum()
                        } else if body.position.x > (boss.arena_min_x + boss.arena_max_x) * 0.5 {
                            -1.0
                        } else {
                            1.0
                        };
                        body.facing = dash_dir;
                        boss.locked_aim_dir = Vec2::new(dash_dir, 0.0);
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: if boss.phase >= 2 { 0.36 } else { 0.42 },
                        };
                        vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                            origin: Vec2::new(body.position.x, floor_y + 16.0),
                            target_dir: Vec2::new(dash_dir, 0.0),
                            duration: if boss.phase >= 2 { 0.36 } else { 0.42 },
                        });
                    }
                    // 2 -> Variant 4: Ceiling Icicle Barrage (4–5 glinting ceiling columns!)
                    2 => {
                        fighter.attack_variant = 4;
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: if boss.phase >= 2 { 0.34 } else { 0.40 },
                        };
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: body.position + Vec2::new(0.0, 26.0),
                            max_radius: 52.0,
                            color_rgb: cryo_rgb,
                        });
                    }
                    // 3 -> Variant 2: Cryo Prism Volley (ranged ice fan!)
                    _ => {
                        let aim_dir = (p_pos - body.position)
                            .normalize_or(Vec2::new(body.facing, 0.0));
                        boss.locked_aim_dir = aim_dir;
                        let origin = body.position + Vec2::new(body.facing * 26.0, 10.0);
                        fighter.attack_variant = 2;
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: if boss.phase >= 2 { 0.40 } else { 0.46 },
                        };
                        vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                            origin,
                            target_dir: aim_dir,
                            duration: if boss.phase >= 2 { 0.40 } else { 0.46 },
                        });
                    }
                }
            }
        }
        EnemyAiState::Telegraph { mut remaining } => {
            body.ground_speed *= (1.0 - dt * 10.0).max(0.0);
            remaining -= dt;
            if remaining <= 0.0 {
                match fighter.attack_variant {
                    // 1: Summon 1 (P1) or 2 Flanking (P2) BreakableIceWalls!
                    1 => {
                        // Cap total active ice walls to 2 by shattering any older walls cleanly
                        for &(old_e, _) in active_ice_walls {
                            commands.entity(old_e).despawn();
                        }
                        let positions: Vec<f32> = if boss.phase >= 2 {
                            vec![
                                (p_pos.x - 118.0)
                                    .clamp(boss.arena_min_x + 48.0, boss.arena_max_x - 48.0),
                                (p_pos.x + 118.0)
                                    .clamp(boss.arena_min_x + 48.0, boss.arena_max_x - 48.0),
                            ]
                        } else {
                            let mid_x = (body.position.x + p_pos.x) * 0.5;
                            vec![mid_x.clamp(boss.arena_min_x + 56.0, boss.arena_max_x - 56.0)]
                        };
                        for wx in positions {
                            spawn_breakable_ice_wall(commands, entity, wx, floor_y);
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: Vec2::new(wx, floor_y + 24.0),
                                max_radius: 56.0,
                                color_rgb: cryo_rgb,
                            });
                        }
                        vis_events.write(CombatVisualEvent::GroundSlam {
                            pos: Vec2::new(body.position.x, floor_y + 6.0),
                        });
                        // In Phase 2, chain swiftly from Twin Ice Walls into Sliding Frost-Dash!
                        fighter.special_cooldown = if boss.phase >= 2 { 0.85 } else { 1.85 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.24 };
                    }
                    // 3: Low-Profile Sliding Frost-Dash Charge leaving 3.5s FreezingFloorZone!
                    3 => {
                        let charge_spd = if boss.phase >= 2 { 485.0 } else { 420.0 };
                        body.ground_speed = body.facing * charge_spd;
                        body.velocity.x = body.ground_speed;
                        boss.frost_trail_timer = 0.0;
                        let offset = Vec2::new(22.0, -8.0);
                        let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                        commands.spawn((
                            Name::new("BorealisFrostDashHitbox"),
                            AttachedHitbox,
                            Hitbox {
                                owner: entity,
                                team: Team::Enemy,
                                offset,
                                radius: 22.0,
                                damage: 15.0,
                                base_kb: 230.0,
                                kb_scale: 2.3,
                                momentum_mult: 0.18,
                                angle_deg: 52.0,
                                attacker_speed: charge_spd,
                                facing: body.facing,
                                lifetime: Timer::from_seconds(0.52, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 5,
                            },
                            Transform::from_xyz(pos.x, pos.y, 1.5),
                        ));
                        // Immediately lay down the Freezing Floor Zone across the dash lane
                        let span_a = body.position.x;
                        let span_b = (body.position.x + body.facing * 240.0)
                            .clamp(boss.arena_min_x + 16.0, boss.arena_max_x - 16.0);
                        let f_min = span_a.min(span_b);
                        let f_max = span_a.max(span_b).max(f_min + 80.0);
                        commands.spawn((
                            Name::new("BorealisFreezingFloorZone"),
                            FreezingFloorZone {
                                min_x: f_min,
                                max_x: f_max,
                                floor_y,
                                lifetime: 3.5,
                                tick_timer: 0.45,
                            },
                            Transform::from_xyz((f_min + f_max) * 0.5, floor_y + 4.0, 0.5),
                            Visibility::default(),
                        ));
                        vis_events.write(CombatVisualEvent::SideBlitz {
                            pos: body.position,
                            facing: body.facing,
                        });
                        fighter.special_cooldown = if boss.phase >= 2 { 1.45 } else { 1.95 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.54 };
                    }
                    // 4: Ceiling Icicle Barrage (4 staggered columns in P1, 5 tighter columns in P2!)
                    4 => {
                        let count = if boss.phase >= 2 { 5 } else { 4 };
                        let min_x = boss.arena_min_x + 36.0;
                        let max_x = boss.arena_max_x - 36.0;
                        let span = (max_x - min_x).max(120.0);
                        let ceil_y = floor_y + 220.0;
                        for i in 0..count {
                            let frac = (i as f32 + 0.5) / (count as f32);
                            let jitter = if i % 2 == 0 { 14.0 } else { -14.0 };
                            let col_x = (min_x + span * frac + jitter).clamp(min_x, max_x);
                            let telegraph = 0.55 + (i as f32) * if boss.phase >= 2 { 0.08 } else { 0.11 };
                            commands.spawn((
                                Name::new(format!("BorealisFallingIcicle_{i}")),
                                FallingIcicle {
                                    owner: entity,
                                    pos: Vec2::new(col_x, ceil_y),
                                    floor_y,
                                    telegraph_timer: telegraph,
                                    falling: false,
                                    velocity_y: 0.0,
                                },
                                Transform::from_xyz(col_x, ceil_y, 3.0),
                                Visibility::default(),
                            ));
                        }
                        fighter.special_cooldown = if boss.phase >= 2 { 1.55 } else { 2.05 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.28 };
                    }
                    // 2: Cryo Prism Volley (ranged glacial fan!)
                    _ => {
                        let base_dir = boss
                            .locked_aim_dir
                            .normalize_or(Vec2::new(body.facing, 0.0));
                        let base_angle = base_dir.y.atan2(base_dir.x);
                        let origin = body.position + Vec2::new(body.facing * 26.0, 10.0);
                        let spreads: &[f32] = if boss.phase >= 2 {
                            &[-0.44, -0.22, 0.0, 0.22, 0.44]
                        } else {
                            &[-0.28, 0.0, 0.28]
                        };
                        let proj_speed = if boss.phase >= 2 { 305.0 } else { 270.0 };
                        for &spread in spreads {
                            let a = base_angle + spread;
                            let vel = Vec2::new(a.cos(), a.sin()) * proj_speed;
                            commands.spawn((
                                Name::new("BossCryoPrismBolt"),
                                TurretProjectile {
                                    velocity: vel,
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: true,
                                    is_volt_wave: false,
                                    is_golden_lance: false,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 9.0,
                                    damage: 12.0,
                                    base_kb: 175.0,
                                    kb_scale: 1.8,
                                    momentum_mult: 0.0,
                                    angle_deg: 36.0,
                                    attacker_speed: 0.0,
                                    facing: vel.x.signum(),
                                    lifetime: Timer::from_seconds(2.0, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.2),
                                Visibility::default(),
                            ));
                        }
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: origin,
                            max_radius: 44.0,
                            color_rgb: cryo_rgb,
                        });
                        fighter.special_cooldown = if boss.phase >= 2 { 1.45 } else { 1.95 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.24 };
                    }
                }
            } else {
                fighter.state = EnemyAiState::Telegraph { remaining };
            }
        }
        EnemyAiState::Attacking { mut remaining } => {
            if fighter.attack_variant == 3 {
                let at_wall = (body.position.x <= boss.arena_min_x + 12.0 && body.facing < 0.0)
                    || (body.position.x >= boss.arena_max_x - 12.0 && body.facing > 0.0);
                if at_wall {
                    body.ground_speed = 0.0;
                    body.velocity.x = 0.0;
                    remaining = 0.0;
                }
            }
            remaining -= dt;
            if remaining <= 0.0 {
                fighter.state = EnemyAiState::Recovery {
                    remaining: if boss.phase >= 2 { 0.44 } else { 0.62 },
                };
            } else {
                fighter.state = EnemyAiState::Attacking { remaining };
            }
        }
        EnemyAiState::Recovery { mut remaining } => {
            body.ground_speed *= (1.0 - dt * 8.0).max(0.0);
            remaining -= dt;
            if remaining <= 0.0 {
                fighter.attack_variant = 0;
                fighter.state = EnemyAiState::Chase;
            } else {
                fighter.state = EnemyAiState::Recovery { remaining };
            }
        }
    }
}

/// Hyper-speed Teleporting Smash-Rival 2-Phase AI for Stage 3 Boss *DIRECTORATE ACE: VEX-9*:
/// - **Multi-Angle Blink Combos:** Directional teleport strings (0 = Back-Slash behind Levy,
///   1 = Overhead Dive-Kick, 2 = Cross-Arena Blink -> Volt Dash-Slash), each preceded by a snappy
///   `0.28s` electric-violet flash + [`CombatVisualEvent::BlinkReticle`] for crisp Aegis-Counters!
/// - **Holographic Decoy Clones:** Spawns `1–2` translucent violet [`Vex9DecoyClone`]s that execute
///   a delayed diagonal slash before dissipating into electric sparks on hit or after `1.4s`.
/// - **Aggressive Air-Pursuit & Tighter Tempo:** Proactively jumps onto platforms & intercepts mid-air
///   with rising aerial Volt Slashes; ~25–30% faster cadence with fair punish windows after heavy finishers!
#[allow(clippy::too_many_arguments)]
fn update_vex9_boss_ai(
    commands: &mut Commands,
    entity: Entity,
    fighter: &mut EnemyFighter,
    boss: &mut BossState,
    body: &mut KinematicBody,
    hitstun: Option<&Hitstun>,
    p_pos: Vec2,
    p_facing: f32,
    hp_ratio: f32,
    active_decoy_count: usize,
    dt: f32,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let volt_rgb: [f32; 3] = [3.6, 1.4, 5.8];
    let center_x = (boss.arena_min_x + boss.arena_max_x) * 0.5;
    let floor_y = fighter.home_pos.y - 24.0;

    // Open-sky Spire Summit Thruster Recovery: if launched off-edge, fire electric-violet Up-B recovery back onto deck!
    let off_left = body.position.x < boss.arena_min_x + 4.0;
    let off_right = body.position.x > boss.arena_max_x - 4.0;
    let below_deck = body.position.y < floor_y - 12.0;
    if (off_left || off_right || below_deck) && fighter.jump_cooldown <= 0.0 {
        let recover_dir = if body.position.x < center_x { 1.0 } else { -1.0 };
        let from = body.position;
        body.facing = recover_dir;
        body.velocity = Vec2::new(recover_dir * 285.0, 495.0);
        body.ground_speed = recover_dir * 285.0;
        body.state = MovementState::Airborne;
        fighter.jump_cooldown = 0.65;
        fighter.state = EnemyAiState::Chase;
        vis_events.write(CombatVisualEvent::ChainLightningArc {
            from,
            to: from + Vec2::new(recover_dir * 42.0, 72.0),
        });
        vis_events.write(CombatVisualEvent::CycloneSpin {
            pos: body.position,
            radius: 36.0,
            color_rgb: volt_rgb,
        });
        return;
    }

    // Soft-clamp within outer Spire Summit sky bounds during non-hitstun maneuvers
    if !hitstun.is_some_and(Hitstun::is_active) {
        body.position.x = body
            .position
            .x
            .clamp(boss.arena_min_x - 16.0, boss.arena_max_x + 16.0);
    }

    // Only pause Chase/Patrol during Hitstun (allows player combos & aerial juggles!)
    if hitstun.is_some_and(Hitstun::is_active)
        && matches!(fighter.state, EnemyAiState::Patrol | EnemyAiState::Chase)
    {
        return;
    }

    let delta = p_pos - body.position;
    let dist = delta.length();
    let phase_speed = if boss.phase >= 2 { 1.28 } else { 1.08 };

    match fighter.state {
        EnemyAiState::Patrol => {
            fighter.state = EnemyAiState::Chase;
        }
        EnemyAiState::Chase => {
            let desired_dir = if delta.x.abs() > 8.0 {
                delta.x.signum()
            } else {
                body.facing
            };
            body.facing = desired_dir;

            let spd = desired_dir * fighter.archetype.move_speed() * phase_speed;
            if body.state == MovementState::Grounded {
                body.ground_speed = spd;
                body.velocity.x = spd;

                // Aggressive air & platform pursuit: leap rapidly onto upper platforms or mid-air to challenge Levy!
                if delta.y > 26.0 && delta.x.abs() < 230.0 && fighter.jump_cooldown <= 0.0 {
                    body.velocity.y = 475.0;
                    body.state = MovementState::Airborne;
                    fighter.jump_cooldown = 0.45;
                }
            } else {
                body.velocity.x = body.velocity.x.lerp(spd, (dt * 7.5).min(1.0));
                // Airborne Rival Juggle: Rising Volt-Slash when meeting Levy mid-air!
                if dist <= 84.0 && delta.y.abs() < 54.0 && fighter.special_cooldown <= 0.0 {
                    fighter.attack_variant = 0;
                    fighter.special_cooldown = 0.85;
                    body.velocity.y = body.velocity.y.max(240.0);
                    let offset = Vec2::new(26.0, 6.0);
                    let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                    commands.spawn((
                        Name::new("Vex9AerialVoltSlash"),
                        AttachedHitbox,
                        Hitbox {
                            owner: entity,
                            team: Team::Enemy,
                            offset,
                            radius: 25.0,
                            damage: 13.0,
                            base_kb: 205.0,
                            kb_scale: 2.3,
                            momentum_mult: 0.22,
                            angle_deg: 64.0,
                            attacker_speed: body.speed(),
                            facing: body.facing,
                            lifetime: Timer::from_seconds(0.16, TimerMode::Once),
                            piercing: true,
                            despawn_on_expire: true,
                            recoil_bounce_vy: None,
                            hit_entities: HashSet::new(),
                            is_charged: true,
                            min_hitstop_frames: 5,
                        },
                        Transform::from_xyz(pos.x, pos.y, 1.5),
                    ));
                    vis_events.write(CombatVisualEvent::SlashArc {
                        pos,
                        facing: body.facing,
                        angle_rad: 0.55,
                        radius: 36.0,
                        heavy: true,
                        color_rgb: volt_rgb,
                    });
                    fighter.state = EnemyAiState::Attacking { remaining: 0.18 };
                    return;
                }
            }

            if fighter.special_cooldown <= 0.0 {
                body.ground_speed = 0.0;
                body.velocity.x = 0.0;
                let allow_decoys = (boss.phase >= 2 || hp_ratio <= 0.78) && active_decoy_count == 0;
                let pattern_count = if boss.phase >= 2 { 5 } else { 4 };
                boss.pattern_step = (boss.pattern_step + 1) % pattern_count;
                match boss.pattern_step {
                    // 0 -> Multi-Angle Blink Combo (2-hit in P1, 3-hit in P2!) with crisp 0.28s BlinkReticle!
                    0 => {
                        fighter.attack_variant = 8;
                        boss.blink_combo_remaining = if boss.phase >= 2 { 3 } else { 2 };
                        boss.blink_angle_mode = 0;
                        queue_vex9_blink_telegraph(
                            boss,
                            fighter,
                            p_pos,
                            p_facing,
                            floor_y,
                            vis_events,
                        );
                    }
                    // 1 -> Holographic Decoy Clones (or Volt Dash-Slash if early P1 / decoys active!)
                    1 if allow_decoys => {
                        fighter.attack_variant = 9;
                        fighter.state = EnemyAiState::Telegraph { remaining: 0.28 };
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: body.position,
                            max_radius: 44.0,
                            color_rgb: volt_rgb,
                        });
                    }
                    // 2 -> Cross-Arena Blink into blazing Volt Dash-Slash!
                    1 | 2 => {
                        fighter.attack_variant = 3;
                        let edge_x = if p_pos.x < center_x {
                            boss.arena_max_x - 42.0
                        } else {
                            boss.arena_min_x + 42.0
                        };
                        let from = body.position;
                        body.position = Vec2::new(edge_x, floor_y + body.half_extents.y);
                        body.facing = if p_pos.x >= body.position.x { 1.0 } else { -1.0 };
                        let aim_dir = Vec2::new(body.facing, 0.0);
                        boss.locked_aim_dir = aim_dir;
                        fighter.state = EnemyAiState::Telegraph { remaining: 0.34 };
                        vis_events.write(CombatVisualEvent::EnemyBlink {
                            from,
                            to: body.position,
                        });
                        vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                            origin: body.position + Vec2::new(body.facing * 16.0, 2.0),
                            target_dir: aim_dir,
                            duration: 0.34,
                        });
                    }
                    // 3 -> Twin Arc Wave (rapid electric-violet crescent waves!)
                    3 => {
                        fighter.attack_variant = 2;
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: if boss.phase >= 2 { 0.28 } else { 0.34 },
                        };
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: body.position + Vec2::new(body.facing * 18.0, 4.0),
                            max_radius: 30.0,
                            color_rgb: volt_rgb,
                        });
                    }
                    // 4 (Phase 2) -> Storm Call (3 telegraphed vertical Lightning Pillars!)
                    _ => {
                        fighter.attack_variant = 7;
                        fighter.state = EnemyAiState::Telegraph { remaining: 0.30 };
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: body.position + Vec2::new(0.0, 16.0),
                            max_radius: 44.0,
                            color_rgb: volt_rgb,
                        });
                    }
                }
            } else if dist <= 88.0 && delta.y.abs() < 42.0 && body.state == MovementState::Grounded {
                // Close-range hyper-crisp Volt Blade Slash while specials are on cooldown!
                body.ground_speed = 0.0;
                body.velocity.x *= 0.2;
                fighter.attack_variant = 0;
                fighter.state = EnemyAiState::Telegraph {
                    remaining: if boss.phase >= 2 { 0.24 } else { 0.28 },
                };
            }
        }
        EnemyAiState::Telegraph { mut remaining } => {
            body.ground_speed *= (1.0 - dt * 12.0).max(0.0);
            remaining -= dt;
            if remaining <= 0.0 {
                match fighter.attack_variant {
                    // 0: Close-Range Volt Blade Cleave
                    0 => {
                        let lunge = 225.0 * phase_speed;
                        body.ground_speed = body.facing * lunge;
                        body.velocity.x = body.ground_speed;
                        let offset = Vec2::new(28.0, 4.0);
                        let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                        commands.spawn((
                            Name::new("Vex9VoltSlash"),
                            AttachedHitbox,
                            Hitbox {
                                owner: entity,
                                team: Team::Enemy,
                                offset,
                                radius: 24.0,
                                damage: 14.0,
                                base_kb: 215.0,
                                kb_scale: 2.4,
                                momentum_mult: 0.25,
                                angle_deg: 32.0,
                                attacker_speed: lunge,
                                facing: body.facing,
                                lifetime: Timer::from_seconds(0.15, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 5,
                            },
                            Transform::from_xyz(pos.x, pos.y, 1.5),
                        ));
                        vis_events.write(CombatVisualEvent::SlashArc {
                            pos,
                            facing: body.facing,
                            angle_rad: 0.04,
                            radius: 36.0,
                            heavy: true,
                            color_rgb: volt_rgb,
                        });
                        fighter.state = EnemyAiState::Attacking { remaining: 0.16 };
                    }
                    // 2: Twin Arc Wave
                    2 => {
                        let origin = body.position + Vec2::new(body.facing * 22.0, 4.0);
                        for (i, speed) in [320.0_f32, 395.0_f32].into_iter().enumerate() {
                            let spawn_pos = origin + Vec2::new(body.facing * (i as f32) * 28.0, 0.0);
                            commands.spawn((
                                Name::new("Vex9TwinArcWave"),
                                TurretProjectile {
                                    velocity: Vec2::new(body.facing * speed, 0.0),
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: false,
                                    is_volt_wave: true,
                                    is_golden_lance: false,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 13.0,
                                    damage: 12.0,
                                    base_kb: 185.0,
                                    kb_scale: 2.0,
                                    momentum_mult: 0.0,
                                    angle_deg: 34.0,
                                    attacker_speed: 0.0,
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(1.8, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(spawn_pos.x, spawn_pos.y, 3.2),
                                Visibility::default(),
                            ));
                        }
                        vis_events.write(CombatVisualEvent::SlashArc {
                            pos: origin,
                            facing: body.facing,
                            angle_rad: 0.0,
                            radius: 38.0,
                            heavy: true,
                            color_rgb: volt_rgb,
                        });
                        fighter.special_cooldown = if boss.phase >= 2 { 1.05 } else { 1.38 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.20 };
                    }
                    // 3: Volt Dash-Slash (`610 px/s` blazing horizontal electric-violet blitz!)
                    3 => {
                        let start_pos = body.position;
                        let dash_spd = if boss.phase >= 2 { 615.0 } else { 560.0 };
                        body.ground_speed = body.facing * dash_spd;
                        body.velocity.x = body.ground_speed;
                        let offset = Vec2::new(22.0, 2.0);
                        let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                        commands.spawn((
                            Name::new("Vex9VoltDashSlash"),
                            AttachedHitbox,
                            Hitbox {
                                owner: entity,
                                team: Team::Enemy,
                                offset,
                                radius: 24.0,
                                damage: 17.0,
                                base_kb: 245.0,
                                kb_scale: 2.6,
                                momentum_mult: 0.20,
                                angle_deg: 36.0,
                                attacker_speed: dash_spd,
                                facing: body.facing,
                                lifetime: Timer::from_seconds(0.32, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 6,
                            },
                            Transform::from_xyz(pos.x, pos.y, 1.5),
                        ));
                        vis_events.write(CombatVisualEvent::ChainLightningArc {
                            from: start_pos,
                            to: start_pos + Vec2::new(body.facing * 155.0, 4.0),
                        });
                        vis_events.write(CombatVisualEvent::SideBlitz {
                            pos: body.position,
                            facing: body.facing,
                        });
                        vis_events.write(CombatVisualEvent::SlashArc {
                            pos,
                            facing: body.facing,
                            angle_rad: 0.0,
                            radius: 38.0,
                            heavy: true,
                            color_rgb: volt_rgb,
                        });
                        fighter.special_cooldown = if boss.phase >= 2 { 1.05 } else { 1.35 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.34 };
                    }
                    // 7: Phase 2 STORM CALL
                    7 => {
                        let base_y = floor_y;
                        let cols = [
                            (p_pos.x - 130.0).clamp(boss.arena_min_x + 24.0, boss.arena_max_x - 24.0),
                            p_pos.x.clamp(boss.arena_min_x + 24.0, boss.arena_max_x - 24.0),
                            (p_pos.x + 130.0).clamp(boss.arena_min_x + 24.0, boss.arena_max_x - 24.0),
                        ];
                        for px in cols {
                            let rune_pos = Vec2::new(px, base_y + 2.0);
                            commands.spawn((
                                Name::new("Vex9StormCallPillar"),
                                PendingArcanePillar {
                                    owner: entity,
                                    pos: rune_pos,
                                    timer: 0.50,
                                    is_cryo: false,
                                    is_volt: true,
                                },
                            ));
                            vis_events.write(CombatVisualEvent::ArcanePillarTelegraph {
                                pos: rune_pos,
                                duration: 0.50,
                            });
                        }
                        fighter.special_cooldown = 1.35;
                        fighter.state = EnemyAiState::Attacking { remaining: 0.24 };
                    }
                    // 9: Holographic Decoy Clones (1 in late P1, 2 flanking in P2!)
                    9 => {
                        let clone_offsets: &[(f32, f32, f32)] = if boss.phase >= 2 {
                            &[(-76.0, 48.0, 0.38), (76.0, 48.0, 0.56)]
                        } else {
                            &[(74.0 * -body.facing, 44.0, 0.42)]
                        };
                        for &(ox, oy, delay) in clone_offsets {
                            let cx = (p_pos.x + ox)
                                .clamp(boss.arena_min_x + 32.0, boss.arena_max_x - 32.0);
                            let cy = (p_pos.y + oy).max(floor_y + 42.0);
                            let c_pos = Vec2::new(cx, cy);
                            let c_face = if p_pos.x >= cx { 1.0 } else { -1.0 };
                            spawn_vex9_decoy_clone(commands, entity, c_pos, c_face, delay);
                            vis_events.write(CombatVisualEvent::EnemyBlink {
                                from: body.position,
                                to: c_pos,
                            });
                        }
                        fighter.special_cooldown = if boss.phase >= 2 { 1.10 } else { 1.45 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.20 };
                    }
                    // 8: Multi-Angle Blink Strike (Back-Slash / Overhead Dive-Kick / Cross-Arena Dash!)
                    _ => {
                        execute_vex9_blink_strike(
                            commands,
                            entity,
                            boss,
                            body,
                            p_pos,
                            volt_rgb,
                            vis_events,
                        );
                        fighter.special_cooldown = if boss.phase >= 2 { 1.35 } else { 1.60 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.22 };
                    }
                }
            } else {
                fighter.state = EnemyAiState::Telegraph { remaining };
            }
        }
        EnemyAiState::Attacking { mut remaining } => {
            if fighter.attack_variant == 3 || (fighter.attack_variant == 8 && boss.blink_angle_mode == 2) {
                let at_edge = (body.position.x <= boss.arena_min_x + 14.0 && body.facing < 0.0)
                    || (body.position.x >= boss.arena_max_x - 14.0 && body.facing > 0.0);
                if at_edge {
                    body.ground_speed = 0.0;
                    body.velocity.x = 0.0;
                    remaining = 0.0;
                }
            }
            remaining -= dt;
            if remaining <= 0.0 {
                // Chain next multi-angle blink strike with its crisp `0.28s` BlinkReticle telegraph!
                if fighter.attack_variant == 8 && boss.blink_combo_remaining > 0 {
                    boss.blink_angle_mode = (boss.blink_angle_mode + 1) % 3;
                    queue_vex9_blink_telegraph(
                        boss,
                        fighter,
                        p_pos,
                        p_facing,
                        floor_y,
                        vis_events,
                    );
                    return;
                }

                // Tighter cadence on light/wave moves, fair punish windows after heavy finishers!
                let rec = match fighter.attack_variant {
                    8 => 0.64,
                    3 => 0.56,
                    _ => if boss.phase >= 2 { 0.30 } else { 0.40 },
                };
                fighter.state = EnemyAiState::Recovery { remaining: rec };
            } else {
                fighter.state = EnemyAiState::Attacking { remaining };
            }
        }
        EnemyAiState::Recovery { mut remaining } => {
            body.ground_speed *= (1.0 - dt * 11.0).max(0.0);
            remaining -= dt;
            if remaining <= 0.0 {
                fighter.attack_variant = 0;
                fighter.state = EnemyAiState::Chase;
            } else {
                fighter.state = EnemyAiState::Recovery { remaining };
            }
        }
    }
}

/// Locks VEX-9's next directional blink target and flashes a crisp `0.28s` electric-violet reticle!
fn queue_vex9_blink_telegraph(
    boss: &mut BossState,
    fighter: &mut EnemyFighter,
    p_pos: Vec2,
    p_facing: f32,
    floor_y: f32,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let center_x = (boss.arena_min_x + boss.arena_max_x) * 0.5;
    let target = match boss.blink_angle_mode % 3 {
        // 0: Behind Levy for a back-slash!
        0 => Vec2::new(
            (p_pos.x - p_facing * 44.0).clamp(boss.arena_min_x + 28.0, boss.arena_max_x - 28.0),
            p_pos.y.max(floor_y + 20.0),
        ),
        // 1: Directly above Levy for a fast downward dive-kick!
        1 => Vec2::new(
            p_pos.x.clamp(boss.arena_min_x + 32.0, boss.arena_max_x - 32.0),
            (p_pos.y + 88.0).max(floor_y + 108.0),
        ),
        // 2: Cross-arena blink edge -> Volt Dash-Slash!
        _ => {
            let edge_x = if p_pos.x < center_x {
                boss.arena_max_x - 42.0
            } else {
                boss.arena_min_x + 42.0
            };
            Vec2::new(edge_x, p_pos.y.max(floor_y + 20.0))
        }
    };
    boss.blink_target_pos = target;
    fighter.state = EnemyAiState::Telegraph { remaining: 0.28 };
    vis_events.write(CombatVisualEvent::BlinkReticle {
        target,
        angle_kind: boss.blink_angle_mode % 3,
        duration: 0.28,
    });
}

fn execute_vex9_blink_strike(
    commands: &mut Commands,
    entity: Entity,
    boss: &mut BossState,
    body: &mut KinematicBody,
    p_pos: Vec2,
    volt_rgb: [f32; 3],
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let from = body.position;
    let is_finisher = boss.blink_combo_remaining <= 1;
    let angle_kind = boss.blink_angle_mode % 3;
    boss.blink_combo_remaining = boss.blink_combo_remaining.saturating_sub(1);

    body.position = boss.blink_target_pos;
    body.facing = if p_pos.x >= body.position.x { 1.0 } else { -1.0 };

    let (offset, angle_deg, slash_rad) = match angle_kind {
        // 1: Overhead fast downward dive-kick!
        1 => {
            body.velocity = Vec2::new(body.facing * 95.0, -520.0);
            body.ground_speed = 0.0;
            body.state = MovementState::Airborne;
            (Vec2::new(8.0, -20.0), -62.0, -1.25)
        }
        // 2: Cross-arena blazing horizontal Volt Dash-Slash!
        2 => {
            let dash_spd = if boss.phase >= 2 { 610.0 } else { 540.0 };
            body.velocity = Vec2::new(body.facing * dash_spd, 0.0);
            body.ground_speed = body.facing * dash_spd;
            (Vec2::new(26.0, 2.0), 36.0, 0.0)
        }
        // 0: Snappy Back-Slash behind Levy!
        _ => {
            body.velocity = Vec2::new(body.facing * 200.0, 24.0);
            body.ground_speed = body.facing * 200.0;
            (Vec2::new(26.0, 4.0), if is_finisher { 42.0 } else { 28.0 }, 0.32)
        }
    };

    let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
    commands.spawn((
        Name::new("Vex9BlinkStrikeHitbox"),
        AttachedHitbox,
        Hitbox {
            owner: entity,
            team: Team::Enemy,
            offset,
            radius: if is_finisher { 28.0 } else { 23.0 },
            damage: if is_finisher { 17.0 } else { 12.0 },
            base_kb: if is_finisher { 255.0 } else { 175.0 },
            kb_scale: if is_finisher { 2.7 } else { 1.8 },
            momentum_mult: 0.16,
            angle_deg,
            attacker_speed: body.velocity.length(),
            facing: body.facing,
            lifetime: Timer::from_seconds(if angle_kind == 2 { 0.24 } else { 0.16 }, TimerMode::Once),
            piercing: true,
            despawn_on_expire: true,
            recoil_bounce_vy: None,
            hit_entities: HashSet::new(),
            is_charged: is_finisher || angle_kind == 1,
            min_hitstop_frames: if is_finisher { 6 } else { 4 },
        },
        Transform::from_xyz(pos.x, pos.y, 1.5),
    ));
    vis_events.write(CombatVisualEvent::ChainLightningArc {
        from,
        to: body.position,
    });
    vis_events.write(CombatVisualEvent::EnemyBlink {
        from,
        to: body.position,
    });
    vis_events.write(CombatVisualEvent::SlashArc {
        pos,
        facing: body.facing,
        angle_rad: slash_rad,
        radius: if is_finisher { 42.0 } else { 34.0 },
        heavy: is_finisher || angle_kind != 0,
        color_rgb: volt_rgb,
    });
}

/// Always-Levitating 3-Phase Finale AI for Stage 4 Final Boss **THE ARCHITECT**:
/// Continuously hovers and flies menacingly across mid/upper air zones across BOTH normal
/// and inverted gravity, firing faster prism sweeps, curved Singularity lance swoops, and
/// tighter Boss Hologram Echo cameos!
#[allow(clippy::too_many_arguments)]
fn update_architect_boss_ai(
    commands: &mut Commands,
    entity: Entity,
    player_entity: Entity,
    fighter: &mut EnemyFighter,
    boss: &mut BossState,
    body: &mut KinematicBody,
    p_body: &mut KinematicBody,
    hitstun: Option<&Hitstun>,
    active_echo_count: usize,
    dt: f32,
    world_era: &mut WorldEra,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
    move_events: &mut MessageWriter<MovementEvent>,
) {
    let gold_rgb: [f32; 3] = [5.5, 1.65, 0.55];
    let center_x = (boss.arena_min_x + boss.arena_max_x) * 0.5;
    let floor_y = fighter.home_pos.y - 38.0;
    let ceiling_y = floor_y + 220.0;
    let p_pos = p_body.position;
    let p_inverted = p_body.is_gravity_inverted();

    // Ensure THE ARCHITECT always levitates smoothly in 2D flight!
    body.levitating = true;
    boss.hover_phase += dt * match boss.phase {
        1 => 2.2,
        2 => 2.8,
        _ => 3.5,
    };

    // Keep The Architect safely contained inside the Architect's Throne arena
    if !hitstun.is_some_and(Hitstun::is_active) || boss.phase < 3 {
        body.position.x = body
            .position
            .x
            .clamp(boss.arena_min_x + 22.0, boss.arena_max_x - 22.0);
        body.position.y = body
            .position
            .y
            .clamp(floor_y + 54.0, ceiling_y - 38.0);
    }

    // Phase 1: Periodic Phase-Snap Era shifts (0.6s chime warning)
    if boss.phase == 1 {
        if boss.era_warn_timer > 0.0 {
            boss.era_warn_timer -= dt;
            if boss.era_warn_timer <= 0.0 {
                world_era.toggle();
                move_events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::EraShift,
                    pos: Vec2::new(center_x, floor_y + 110.0),
                    dir: Vec2::Y,
                });
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: Vec2::new(center_x, floor_y + 110.0),
                    max_radius: 120.0,
                    color_rgb: gold_rgb,
                });
                boss.era_snap_timer = 6.5;
            }
        } else {
            boss.era_snap_timer -= dt;
            if boss.era_snap_timer <= 0.0 {
                boss.era_warn_timer = 0.60;
                move_events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::DiamondSwitch,
                    pos: body.position,
                    dir: Vec2::Y,
                });
            }
        }
    }

    // Phase 2: Periodic Telegraphed Gravity Inversion (0.7s golden wave warning, 9.5s cycles!)
    if boss.phase == 2 {
        if boss.gravity_warn_timer > 0.0 {
            boss.gravity_warn_timer -= dt;
            if boss.gravity_warn_timer <= 0.0 {
                boss.gravity_inverted_active = !boss.gravity_inverted_active;
                let target_sign = if boss.gravity_inverted_active {
                    -1.0
                } else {
                    1.0
                };
                p_body.gravity_sign = target_sign;
                p_body.state = MovementState::Airborne;
                p_body.on_one_way = false;
                p_body.coyote_timer = 0.0;
                p_body.ground_normal = Vec2::new(0.0, target_sign);
                p_body.velocity.y = -target_sign * 130.0;
                move_events.write(MovementEvent {
                    entity: player_entity,
                    kind: MovementFxKind::GravityFlip,
                    pos: p_body.position,
                    dir: Vec2::new(0.0, -target_sign),
                });
                boss.gravity_cycle_timer = 9.5;
            }
        } else {
            boss.gravity_cycle_timer -= dt;
            if boss.gravity_cycle_timer <= 0.0 {
                boss.gravity_warn_timer = 0.70;
                vis_events.write(CombatVisualEvent::GravityFlipWave {
                    inverted: !boss.gravity_inverted_active,
                });
            }
        }
    }

    if hitstun.is_some_and(Hitstun::is_active)
        && matches!(fighter.state, EnemyAiState::Patrol | EnemyAiState::Chase)
    {
        return;
    }

    let delta = p_pos - body.position;
    let dist = delta.length();
    let phase_speed = match boss.phase {
        1 => 1.15,
        2 => 1.32,
        _ => 1.48,
    };

    // Menacing continuous levitation anchor: orbits mid/upper sky, adapting altitude during inverted gravity!
    let preferred_offset_x = if (boss.hover_phase * 0.45).sin() >= 0.0 {
        135.0
    } else {
        -135.0
    };
    let hover_target_x = (p_pos.x + preferred_offset_x)
        .clamp(boss.arena_min_x + 52.0, boss.arena_max_x - 52.0);
    let hover_base_y = if p_inverted {
        // During inverted ceiling battle, hover cleanly in mid-upper space reachable from ceiling!
        floor_y + 132.0 + boss.hover_phase.sin() * 28.0
    } else {
        floor_y + 114.0 + boss.hover_phase.sin() * 34.0
    };
    let hover_target = Vec2::new(
        hover_target_x,
        hover_base_y.clamp(floor_y + 72.0, ceiling_y - 44.0),
    );

    match fighter.state {
        EnemyAiState::Patrol => {
            fighter.state = EnemyAiState::Chase;
        }
        EnemyAiState::Chase => {
            let desired_dir = if delta.x.abs() > 8.0 {
                delta.x.signum()
            } else {
                body.facing
            };
            body.facing = desired_dir;

            let to_hover = hover_target - body.position;
            let desired_vel = to_hover.clamp_length_max(1.0) * (210.0 * phase_speed);
            body.velocity = body.velocity.lerp(desired_vel, (dt * 5.5).min(1.0));
            body.ground_speed = body.velocity.x;

            if dist <= fighter.archetype.attack_range() + 18.0 && fighter.special_cooldown <= 0.35 {
                // Swooping Golden Lance Arc right through Levy's altitude!
                body.velocity *= 0.25;
                fighter.attack_variant = 0;
                boss.locked_aim_dir = (p_pos - body.position)
                    .normalize_or(Vec2::new(body.facing, 0.0));
                fighter.state = EnemyAiState::Telegraph { remaining: 0.38 };
                vis_events.write(CombatVisualEvent::ShockwaveRing {
                    pos: body.position + boss.locked_aim_dir * 26.0,
                    max_radius: 38.0,
                    color_rgb: gold_rgb,
                });
            } else if fighter.special_cooldown <= 0.0 {
                body.velocity *= 0.22;
                boss.pattern_step = boss.pattern_step.wrapping_add(1);
                match boss.phase {
                    1 => {
                        if boss.pattern_step.is_multiple_of(2) {
                            // Phase 1 Signature: Curved Singularity Pull + Swooping Golden Lance!
                            fighter.attack_variant = 1;
                            boss.locked_aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            let well_pos = Vec2::new(center_x, floor_y + 116.0);
                            commands.spawn((
                                Name::new("ArchitectCenterSingularity"),
                                SingularityWell::temporary(well_pos, 225.0, 520.0, 1.45),
                                Transform::from_xyz(well_pos.x, well_pos.y, -0.5),
                                Visibility::default(),
                            ));
                            move_events.write(MovementEvent {
                                entity,
                                kind: MovementFxKind::SingularityPulse,
                                pos: well_pos,
                                dir: Vec2::Y,
                            });
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.40 };
                        } else {
                            // Phase 1: Aerial Orbital Prism Sweep!
                            fighter.attack_variant = 2;
                            boss.locked_aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.42 };
                            vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                                origin: body.position + boss.locked_aim_dir * 26.0,
                                target_dir: boss.locked_aim_dir,
                                duration: 0.42,
                            });
                        }
                    }
                    2 => {
                        if active_echo_count == 0 {
                            // Phase 2 Signature: Tight Boss Hologram Echo transition!
                            fighter.attack_variant = 4;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.36 };
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position + Vec2::new(0.0, 18.0),
                                max_radius: 56.0,
                                color_rgb: gold_rgb,
                            });
                        } else {
                            // Aggressive aerial Orbital Prism Barrage while echo flanks!
                            fighter.attack_variant = 2;
                            boss.locked_aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.38 };
                            vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                                origin: body.position + boss.locked_aim_dir * 26.0,
                                target_dir: boss.locked_aim_dir,
                                duration: 0.38,
                            });
                        }
                    }
                    _ => {
                        if boss.pattern_step.is_multiple_of(2) {
                            // Phase 3 Climax: Dual Singularity Wells + Rapid Crimson-Gold Shockwaves!
                            fighter.attack_variant = 5;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.36 };
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position,
                                max_radius: 64.0,
                                color_rgb: gold_rgb,
                            });
                        } else {
                            // Phase 3 Climax: 7-Beam Aerial Prism Volley!
                            fighter.attack_variant = 2;
                            boss.locked_aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.34 };
                            vis_events.write(CombatVisualEvent::BossLaserTelegraph {
                                origin: body.position + boss.locked_aim_dir * 26.0,
                                target_dir: boss.locked_aim_dir,
                                duration: 0.34,
                            });
                        }
                    }
                }
            }
        }
        EnemyAiState::Telegraph { mut remaining } => {
            // Gentle ominous levitation hover during telegraph!
            body.velocity = body
                .velocity
                .lerp(Vec2::new(0.0, (boss.hover_phase * 2.0).sin() * 24.0), (dt * 8.0).min(1.0));
            remaining -= dt;
            if remaining <= 0.0 {
                match fighter.attack_variant {
                    // 0 or 1: Swooping Aerial Golden Lance Dive-Sweep!
                    0 | 1 => {
                        let aim = boss
                            .locked_aim_dir
                            .normalize_or(Vec2::new(body.facing, 0.0));
                        let swoop = 290.0 * phase_speed;
                        body.velocity = aim * swoop;
                        body.ground_speed = body.velocity.x;
                        let offset = Vec2::new(36.0, 4.0);
                        let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                        commands.spawn((
                            Name::new("ArchitectGoldenLanceHitbox"),
                            AttachedHitbox,
                            Hitbox {
                                owner: entity,
                                team: Team::Enemy,
                                offset,
                                radius: 36.0,
                                damage: 18.0,
                                base_kb: 245.0,
                                kb_scale: 2.6,
                                momentum_mult: 0.18,
                                angle_deg: 36.0,
                                attacker_speed: swoop,
                                facing: body.facing,
                                lifetime: Timer::from_seconds(0.22, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 6,
                            },
                            Transform::from_xyz(pos.x, pos.y, 1.5),
                        ));
                        vis_events.write(CombatVisualEvent::SlashArc {
                            pos,
                            facing: body.facing,
                            angle_rad: aim.y.atan2(aim.x.abs().max(0.1)),
                            radius: 54.0,
                            heavy: true,
                            color_rgb: gold_rgb,
                        });
                        fighter.special_cooldown = if boss.phase >= 3 { 1.15 } else { 1.55 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.26 };
                    }
                    // 2: Sweeping Aerial Orbital Prism Barrage (5 beams P1/P2, 7 beams P3!)
                    2 => {
                        let base_dir = boss
                            .locked_aim_dir
                            .normalize_or(Vec2::new(body.facing, 0.0));
                        let origin = body.position + base_dir * 26.0;
                        let base_ang = base_dir.y.atan2(base_dir.x);
                        let spreads: &[f32] = if boss.phase >= 3 {
                            &[-0.48, -0.32, -0.16, 0.0, 0.16, 0.32, 0.48]
                        } else {
                            &[-0.36, -0.18, 0.0, 0.18, 0.36]
                        };
                        let speed = if boss.phase >= 3 { 345.0 } else { 295.0 };
                        for &sp in spreads {
                            let a = base_ang + sp;
                            let vel = Vec2::new(a.cos(), a.sin()) * speed;
                            commands.spawn((
                                Name::new("ArchitectOrbitalPrism"),
                                TurretProjectile {
                                    velocity: vel,
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: false,
                                    is_volt_wave: false,
                                    is_golden_lance: true,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 10.0,
                                    damage: 13.0,
                                    base_kb: 195.0,
                                    kb_scale: 2.0,
                                    momentum_mult: 0.0,
                                    angle_deg: 36.0,
                                    attacker_speed: 0.0,
                                    facing: vel.x.signum(),
                                    lifetime: Timer::from_seconds(2.1, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.4),
                                Visibility::default(),
                            ));
                        }
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: origin,
                            max_radius: 48.0,
                            color_rgb: gold_rgb,
                        });
                        fighter.special_cooldown = if boss.phase >= 3 { 1.15 } else { 1.50 };
                        fighter.state = EnemyAiState::Attacking { remaining: 0.22 };
                    }
                    // 4: Phase 2 Boss Hologram Echo Summon (Vulcanus -> Borealis -> Vex-9!)
                    4 => {
                        let source = match boss.echo_index % 3 {
                            0 => EnemyArchetype::FoundryBoss,
                            1 => EnemyArchetype::CryoBoss,
                            _ => EnemyArchetype::VoltBoss,
                        };
                        boss.echo_index = boss.echo_index.wrapping_add(1);
                        boss.echoes_spawned += 1;

                        let echo_x = match source {
                            EnemyArchetype::FoundryBoss => {
                                p_pos.x.clamp(boss.arena_min_x + 48.0, boss.arena_max_x - 48.0)
                            }
                            EnemyArchetype::CryoBoss => {
                                if p_pos.x < center_x {
                                    boss.arena_max_x - 56.0
                                } else {
                                    boss.arena_min_x + 56.0
                                }
                            }
                            _ => {
                                if p_pos.x < center_x {
                                    boss.arena_max_x - 48.0
                                } else {
                                    boss.arena_min_x + 48.0
                                }
                            }
                        };
                        let echo_y = match source {
                            EnemyArchetype::FoundryBoss => floor_y + 120.0,
                            EnemyArchetype::CryoBoss => floor_y + 48.0,
                            _ => floor_y + 82.0,
                        };
                        let echo_facing = if p_pos.x >= echo_x { 1.0 } else { -1.0 };
                        let echo_pos = Vec2::new(echo_x, echo_y);
                        commands.spawn((
                            Name::new(format!("BossHologramEcho_{source:?}")),
                            BossHologramEcho {
                                source,
                                owner: entity,
                                pos: echo_pos,
                                velocity: Vec2::ZERO,
                                facing: echo_facing,
                                telegraph_timer: 0.50,
                                attack_fired: false,
                                lifetime: 1.50,
                                arena_min_x: boss.arena_min_x,
                                arena_max_x: boss.arena_max_x,
                            },
                            Transform::from_xyz(echo_pos.x, echo_pos.y, 2.2),
                            Visibility::default(),
                        ));
                        vis_events.write(CombatVisualEvent::EnemyBlink {
                            from: body.position,
                            to: echo_pos,
                        });
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: echo_pos,
                            max_radius: 54.0,
                            color_rgb: gold_rgb,
                        });
                        fighter.special_cooldown = 1.65;
                        fighter.state = EnemyAiState::Attacking { remaining: 0.28 };
                    }
                    // 5: Phase 3 Dual Singularity Wells + Twin Crimson-Gold Ground Shockwaves!
                    _ => {
                        for ox in [-155.0_f32, 155.0_f32] {
                            let wx = (center_x + ox)
                                .clamp(boss.arena_min_x + 36.0, boss.arena_max_x - 36.0);
                            let wy = floor_y + 110.0;
                            commands.spawn((
                                Name::new("ArchitectDualSingularity"),
                                SingularityWell::temporary(Vec2::new(wx, wy), 170.0, 440.0, 3.0),
                                Transform::from_xyz(wx, wy, -0.5),
                                Visibility::default(),
                            ));
                        }
                        for dir in [-1.0_f32, 1.0_f32] {
                            let origin = Vec2::new(body.position.x + dir * 24.0, floor_y + 18.0);
                            commands.spawn((
                                Name::new("ArchitectClimaxShockwave"),
                                TurretProjectile {
                                    velocity: Vec2::new(dir * 340.0, 0.0),
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: false,
                                    is_volt_wave: false,
                                    is_golden_lance: true,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 14.0,
                                    damage: 16.0,
                                    base_kb: 225.0,
                                    kb_scale: 2.3,
                                    momentum_mult: 0.0,
                                    angle_deg: 44.0,
                                    attacker_speed: 0.0,
                                    facing: dir,
                                    lifetime: Timer::from_seconds(1.8, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 5,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.4),
                                Visibility::default(),
                            ));
                        }
                        move_events.write(MovementEvent {
                            entity,
                            kind: MovementFxKind::SingularityPulse,
                            pos: body.position,
                            dir: Vec2::Y,
                        });
                        vis_events.write(CombatVisualEvent::GroundSlam { pos: body.position });
                        fighter.special_cooldown = 1.65;
                        fighter.state = EnemyAiState::Attacking { remaining: 0.28 };
                    }
                }
            } else {
                fighter.state = EnemyAiState::Telegraph { remaining };
            }
        }
        EnemyAiState::Attacking { mut remaining } => {
            remaining -= dt;
            if remaining <= 0.0 {
                let rec = match boss.phase {
                    1 => 0.70,
                    2 => 0.56,
                    _ => 0.44,
                };
                fighter.state = EnemyAiState::Recovery { remaining: rec };
            } else {
                fighter.state = EnemyAiState::Attacking { remaining };
            }
        }
        EnemyAiState::Recovery { mut remaining } => {
            body.ground_speed *= (1.0 - dt * 8.0).max(0.0);
            remaining -= dt;
            if remaining <= 0.0 {
                fighter.attack_variant = 0;
                fighter.state = EnemyAiState::Chase;
            } else {
                fighter.state = EnemyAiState::Recovery { remaining };
            }
        }
    }
}

/// Updates translucent crimson-gold [`BossHologramEcho`] cameos summoned by THE ARCHITECT in Phase 2:
/// - **Vulcanus Echo:** Overhead molten slam shockwave!
/// - **Borealis Echo:** Horizontal sweeping cryo beam volley!
/// - **Vex-9 Echo:** High-speed horizontal dash-slash across mid-stage!
fn update_boss_hologram_echoes(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut echoes: Query<(Entity, &mut BossHologramEcho, &mut Transform)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let echo_rgb: [f32; 3] = [5.4, 1.55, 0.55];

    for (echo_e, mut echo, mut tf) in &mut echoes {
        echo.lifetime -= dt;
        if !echo.attack_fired {
            echo.telegraph_timer -= dt;
            if echo.telegraph_timer <= 0.0 {
                echo.attack_fired = true;
                match echo.source {
                    EnemyArchetype::FoundryBoss => {
                        // Vulcanus Echo: Overhead molten slam shockwave!
                        echo.pos.y -= 82.0;
                        commands.spawn((
                            Name::new("VulcanusEchoSlam"),
                            DualSidedHitbox,
                            Hitbox {
                                owner: echo.owner,
                                team: Team::Enemy,
                                offset: Vec2::ZERO,
                                radius: 66.0,
                                damage: 17.0,
                                base_kb: 240.0,
                                kb_scale: 2.5,
                                momentum_mult: 0.0,
                                angle_deg: 66.0,
                                attacker_speed: 0.0,
                                facing: echo.facing,
                                lifetime: Timer::from_seconds(0.16, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 6,
                            },
                            Transform::from_xyz(echo.pos.x, echo.pos.y, 2.0),
                        ));
                        vis_events.write(CombatVisualEvent::GroundSlam { pos: echo.pos });
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: echo.pos,
                            max_radius: 74.0,
                            color_rgb: echo_rgb,
                        });
                    }
                    EnemyArchetype::CryoBoss => {
                        // Borealis Echo: Horizontal sweeping cryo prism beam!
                        for step in 0..3 {
                            let origin =
                                echo.pos + Vec2::new(echo.facing * (24.0 + step as f32 * 26.0), 4.0);
                            commands.spawn((
                                Name::new("BorealisEchoBeam"),
                                TurretProjectile {
                                    velocity: Vec2::new(echo.facing * 355.0, 0.0),
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: true,
                                    is_volt_wave: false,
                                    is_golden_lance: false,
                                },
                                Hitbox {
                                    owner: echo.owner,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 12.0,
                                    damage: 13.0,
                                    base_kb: 195.0,
                                    kb_scale: 2.0,
                                    momentum_mult: 0.0,
                                    angle_deg: 34.0,
                                    attacker_speed: 0.0,
                                    facing: echo.facing,
                                    lifetime: Timer::from_seconds(1.8, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.2),
                                Visibility::default(),
                            ));
                        }
                        vis_events.write(CombatVisualEvent::ShockwaveRing {
                            pos: echo.pos,
                            max_radius: 48.0,
                            color_rgb: [0.45, 3.8, 5.6],
                        });
                    }
                    _ => {
                        // Vex-9 Echo: High-speed horizontal dash-slash across mid-stage!
                        echo.velocity = Vec2::new(echo.facing * 540.0, 0.0);
                        commands.spawn((
                            Name::new("Vex9EchoDashSlash"),
                            Hitbox {
                                owner: echo.owner,
                                team: Team::Enemy,
                                offset: Vec2::ZERO,
                                radius: 24.0,
                                damage: 14.0,
                                base_kb: 225.0,
                                kb_scale: 2.3,
                                momentum_mult: 0.0,
                                angle_deg: 36.0,
                                attacker_speed: 540.0,
                                facing: echo.facing,
                                lifetime: Timer::from_seconds(0.55, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: true,
                                min_hitstop_frames: 5,
                            },
                            TurretProjectile {
                                velocity: Vec2::new(echo.facing * 540.0, 0.0),
                                is_arcane: false,
                                is_magma_wave: false,
                                is_cryo_wave: false,
                                is_volt_wave: true,
                                is_golden_lance: false,
                            },
                            Transform::from_xyz(echo.pos.x, echo.pos.y, 2.5),
                            Visibility::default(),
                        ));
                        vis_events.write(CombatVisualEvent::SideBlitz {
                            pos: echo.pos,
                            facing: echo.facing,
                        });
                        vis_events.write(CombatVisualEvent::ChainLightningArc {
                            from: echo.pos,
                            to: echo.pos + Vec2::new(echo.facing * 260.0, 0.0),
                        });
                    }
                }
            }
        } else {
            let vel = echo.velocity;
            echo.pos += vel * dt;
            echo.pos.x = echo.pos.x.clamp(echo.arena_min_x, echo.arena_max_x);
        }

        tf.translation.x = echo.pos.x;
        tf.translation.y = echo.pos.y;

        if echo.lifetime <= 0.0 {
            commands.entity(echo_e).despawn();
        }
    }
}

/// Syncs Stage 4 [`DynamicBossPlatform`] target formations directly to THE ARCHITECT's active phase (`1/2/3`).
fn sync_dynamic_boss_platforms_phase(
    bosses: Query<(&EnemyFighter, &BossState)>,
    mut platforms: Query<&mut DynamicBossPlatform>,
) {
    let active_phase = bosses
        .iter()
        .find(|(f, _)| f.archetype == EnemyArchetype::ArchitectBoss)
        .map_or(1, |(_, b)| b.phase);
    for mut plat in &mut platforms {
        plat.active_boss_phase = active_phase;
    }
}

/// Stage 3 (*Orbital Spire*) Mute-City Sky-Shuttle body/nose knockback hazard:
/// Riders standing cleanly on top of the shuttle's roof (`feet_y >= roof_top_y - 4.0`) ride it
/// safely as a high-speed moving roof, while fighters clipped by its hull take `15%` damage & heavy knockback!
#[allow(clippy::type_complexity)]
fn update_arena_transit_hazards(
    mut commands: Commands,
    hazards: Query<&ArenaTransitHazard>,
    mut targets: Query<
        (
            Entity,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&Invulnerable>,
            Has<Player>,
        ),
        (With<Hurtbox>, Without<WallTurret>, Without<BreakableWall>),
    >,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    for hazard in &hazards {
        let Some(sx) = hazard.shuttle_x() else {
            continue;
        };
        let min_x = sx - hazard.shuttle_half_size.x;
        let max_x = sx + hazard.shuttle_half_size.x;
        let min_y = hazard.lane_y - hazard.shuttle_half_size.y;
        let roof_y = hazard.roof_top_y();

        for (entity, mut body, mut pct, invuln, _is_player) in &mut targets {
            if invuln.is_some_and(Invulnerable::is_active) || body.levitating {
                continue;
            }
            let b_min_x = body.position.x - body.half_extents.x;
            let b_max_x = body.position.x + body.half_extents.x;
            let b_feet_y = body.feet_y();
            let b_top_y = body.position.y + body.half_extents.y;

            let overlap_x = b_max_x >= min_x && b_min_x <= max_x;
            // Allow standing cleanly on top of the shuttle roof without taking damage!
            let hit_hull = overlap_x && b_top_y > min_y && b_feet_y < roof_y - 4.5;
            if hit_hull {
                pct.0 = (pct.0 + 15.0).min(999.0);
                let kb_mag = crate::combat::compute_smash_knockback(240.0, pct.0, 2.3, hazard.speed, 0.15);
                body.velocity = Vec2::new(hazard.dir * kb_mag * 0.85, (kb_mag * 0.52).max(200.0));
                body.ground_speed = body.velocity.x;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
                commands
                    .entity(entity)
                    .insert((Hitstun::new(0.42), Invulnerable::new(0.45)));
                vis_events.write(CombatVisualEvent::KillSpark {
                    pos: body.position,
                    knockback_dir: Vec2::new(hazard.dir, 0.45).normalize(),
                });
            }
        }
    }
}

/// Manages Stage 2 Boss *BOREALIS*'s summoned [`BreakableIceWall`] pillars:
/// blocks movement & uncharged Buster shots, shatters explosively on Charged Buster, heavy Smash
/// blows, or any Forge Diamond strike, and melts cleanly after `10.5s`!
fn update_breakable_ice_walls(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    campaign: Res<CampaignState>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut walls: Query<(Entity, &mut BreakableIceWall, &mut KinematicBody, &mut Transform)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    let forge_active = campaign.active_diamond == AspectDiamond::Forge;
    let mut shattered: HashSet<Entity> = HashSet::new();

    for ev in hit_events.read() {
        if shattered.contains(&ev.target) {
            continue;
        }
        let Ok((entity, mut wall, _, _)) = walls.get_mut(ev.target) else {
            continue;
        };
        if ev.is_charged || ev.damage >= 12.0 || forge_active {
            wall.hp = 0.0;
        } else {
            wall.hp = (wall.hp - ev.damage * 0.35).max(0.0);
        }
        if wall.hp <= 0.0 {
            shattered.insert(entity);
            vis_events.write(CombatVisualEvent::FrostShatter { pos: wall.center });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: wall.center,
                max_radius: 58.0,
                color_rgb: [0.45, 4.2, 5.8],
            });
            commands.entity(entity).despawn();
        }
    }

    for (entity, mut wall, mut body, mut tf) in &mut walls {
        if shattered.contains(&entity) {
            continue;
        }
        body.position = wall.center;
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        tf.translation.x = wall.center.x;
        tf.translation.y = wall.center.y;
        wall.lifetime -= dt;
        if wall.lifetime <= 0.0 {
            vis_events.write(CombatVisualEvent::FrostShatter { pos: wall.center });
            commands.entity(entity).despawn();
        }
    }
}

/// Updates Stage 2 Boss *BOREALIS*'s temporary `3.5s` [`FreezingFloorZone`] patches:
/// forces low-traction ice footing and deals periodic `+3%` frost ticks to grounded players!
#[allow(clippy::type_complexity)]
fn update_freezing_floor_zones(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut zones: Query<(Entity, &mut FreezingFloorZone)>,
    mut players: Query<(&mut KinematicBody, &mut DamagePercent, Option<&Invulnerable>), With<Player>>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    for (z_e, mut zone) in &mut zones {
        zone.lifetime -= dt;
        if zone.lifetime <= 0.0 {
            commands.entity(z_e).despawn();
            continue;
        }
        zone.tick_timer = (zone.tick_timer - dt).max(0.0);
        if let Ok((mut p_body, mut pct, invuln)) = players.single_mut() {
            let on_zone = p_body.state == MovementState::Grounded
                && !p_body.on_one_way
                && p_body.position.x >= zone.min_x
                && p_body.position.x <= zone.max_x
                && (p_body.feet_y() - zone.floor_y).abs() <= 14.0;
            if on_zone {
                p_body.on_ice = true;
                if zone.tick_timer <= 0.0 && !invuln.is_some_and(Invulnerable::is_active) {
                    zone.tick_timer = 0.55;
                    pct.0 = (pct.0 + 3.0).min(999.0);
                    vis_events.write(CombatVisualEvent::ShockwaveRing {
                        pos: Vec2::new(p_body.position.x, p_body.feet_y() + 6.0),
                        max_radius: 22.0,
                        color_rgb: [0.45, 3.8, 5.6],
                    });
                }
            }
        }
    }
}

/// Updates Stage 2 Boss *BOREALIS*'s Ceiling Icicle Barrage ([`FallingIcicle`]):
/// holds at ceiling for `0.55s+` glinting telegraph, then drops fast with an active enemy hitbox
/// and shatters into frost shards on floor impact!
fn update_falling_icicles(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut icicles: Query<(Entity, &mut FallingIcicle, &mut Transform)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    for (entity, mut icicle, mut tf) in &mut icicles {
        if !icicle.falling {
            icicle.telegraph_timer -= dt;
            if icicle.telegraph_timer <= 0.0 {
                icicle.falling = true;
                icicle.velocity_y = -465.0;
                commands.entity(entity).insert(Hitbox {
                    owner: icicle.owner,
                    team: Team::Enemy,
                    offset: Vec2::ZERO,
                    radius: 13.0,
                    damage: 13.0,
                    base_kb: 210.0,
                    kb_scale: 2.1,
                    momentum_mult: 0.0,
                    angle_deg: 62.0,
                    attacker_speed: 465.0,
                    facing: 1.0,
                    lifetime: Timer::from_seconds(1.2, TimerMode::Once),
                    piercing: false,
                    despawn_on_expire: false,
                    recoil_bounce_vy: None,
                    hit_entities: HashSet::new(),
                    is_charged: true,
                    min_hitstop_frames: 4,
                });
            }
        } else {
            icicle.velocity_y = (icicle.velocity_y - 680.0 * dt).max(-640.0);
            icicle.pos.y += icicle.velocity_y * dt;
            tf.translation.x = icicle.pos.x;
            tf.translation.y = icicle.pos.y;
            if icicle.pos.y <= icicle.floor_y + 10.0 {
                vis_events.write(CombatVisualEvent::FrostShatter {
                    pos: Vec2::new(icicle.pos.x, icicle.floor_y + 10.0),
                });
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Updates Stage 3 Boss *VEX-9*'s translucent electric-violet [`Vex9DecoyClone`] holograms:
/// executes a delayed diagonal slash before dissipating into electric sparks on hit or after `1.4s`!
fn update_vex9_decoy_clones(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut clones: Query<(Entity, &mut Vex9DecoyClone, &mut KinematicBody, &mut Transform)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    let volt_rgb: [f32; 3] = [3.8, 1.3, 6.0];
    let mut destroyed: HashSet<Entity> = HashSet::new();

    for ev in hit_events.read() {
        if let Ok((e, clone, _, _)) = clones.get(ev.target)
            && destroyed.insert(e)
        {
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: clone.pos,
                max_radius: 36.0,
                color_rgb: volt_rgb,
            });
            commands.entity(e).despawn();
        }
    }

    for (entity, mut clone, mut body, mut tf) in &mut clones {
        if destroyed.contains(&entity) {
            continue;
        }
        body.position = clone.pos;
        body.velocity = Vec2::ZERO;
        clone.lifetime -= dt;
        if !clone.slashed {
            clone.slash_delay -= dt;
            if clone.slash_delay <= 0.0 {
                clone.slashed = true;
                let dir_x = clone.facing;
                clone.pos += Vec2::new(dir_x * 26.0, -24.0);
                body.position = clone.pos;
                tf.translation.x = clone.pos.x;
                tf.translation.y = clone.pos.y;
                commands.spawn((
                    Name::new("Vex9DecoySlashHitbox"),
                    Hitbox {
                        owner: clone.owner,
                        team: Team::Enemy,
                        offset: Vec2::ZERO,
                        radius: 22.0,
                        damage: 11.0,
                        base_kb: 195.0,
                        kb_scale: 2.0,
                        momentum_mult: 0.0,
                        angle_deg: 38.0,
                        attacker_speed: 220.0,
                        facing: clone.facing,
                        lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                        piercing: true,
                        despawn_on_expire: true,
                        recoil_bounce_vy: None,
                        hit_entities: HashSet::new(),
                        is_charged: false,
                        min_hitstop_frames: 4,
                    },
                    Transform::from_xyz(clone.pos.x, clone.pos.y, 1.8),
                ));
                vis_events.write(CombatVisualEvent::SlashArc {
                    pos: clone.pos,
                    facing: clone.facing,
                    angle_rad: -0.68,
                    radius: 34.0,
                    heavy: true,
                    color_rgb: volt_rgb,
                });
            }
        }
        if clone.lifetime <= 0.0 {
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: clone.pos,
                max_radius: 28.0,
                color_rgb: volt_rgb,
            });
            commands.entity(entity).despawn();
        }
    }
}

/// Returns `true` if there is a walkable solid deck, one-way catwalk, or slope surface
/// beneath `probe_x` near `feet_y`, preventing AI fighters from voluntarily walking,
/// kiting, blinking, or lunging off platform ledges.
fn has_walkable_ground_at(
    probe_x: f32,
    feet_y: f32,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
    slopes: &[SlopeSegment],
) -> bool {
    let min_top = feet_y - 26.0;
    let max_top = feet_y + 18.0;

    if solids.iter().any(|s| {
        let min = s.min();
        let max = s.max();
        probe_x >= min.x + 2.0 && probe_x <= max.x - 2.0 && max.y >= min_top && max.y <= max_top
    }) {
        return true;
    }

    if one_ways.iter().any(|p| {
        let top = p.top_y();
        probe_x >= p.min_x() + 2.0
            && probe_x <= p.max_x() - 2.0
            && top >= min_top
            && top <= max_top
    }) {
        return true;
    }

    slopes.iter().any(|sl| {
        sl.sample_y(probe_x)
            .is_some_and(|sy| sy >= min_top && sy <= max_top)
    })
}

/// Returns `true` if a solid wall blocks horizontal movement at `(probe_x, body_y)`.
fn has_blocking_wall_at(probe_x: f32, body_y: f32, solids: &[SolidRect]) -> bool {
    solids.iter().any(|s| {
        let min = s.min();
        let max = s.max();
        probe_x >= min.x && probe_x <= max.x && body_y >= min.y + 4.0 && body_y <= max.y - 4.0
    })
}

/// Returns `true` if there is any safe walkable floor (solid deck, one-way platform, or slope)
/// vertically below `(probe_x, feet_y)` so arena melee fighters can confidently drop down to chase P1.
fn has_floor_below(
    probe_x: f32,
    feet_y: f32,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
    slopes: &[SlopeSegment],
) -> bool {
    let min_top = feet_y - 260.0;
    let max_top = feet_y - 6.0;

    if solids.iter().any(|s| {
        let min = s.min();
        let max = s.max();
        probe_x >= min.x + 2.0 && probe_x <= max.x - 2.0 && max.y >= min_top && max.y <= max_top
    }) {
        return true;
    }

    if one_ways.iter().any(|p| {
        let top = p.top_y();
        probe_x >= p.min_x() + 2.0
            && probe_x <= p.max_x() - 2.0
            && top >= min_top
            && top <= max_top
    }) {
        return true;
    }

    slopes.iter().any(|sl| {
        sl.sample_y(probe_x)
            .is_some_and(|sy| sy >= min_top && sy <= max_top)
    })
}

/// Returns `true` if there is a walkable inverted ceiling (`SolidRect` underside or `OneWayPlatform`)
/// above `probe_x` near `ceil_y`, preventing gravity-inverted ceiling-walking enemies from walking
/// off ceiling edges into open sky!
fn has_walkable_ceiling_at(
    probe_x: f32,
    ceil_y: f32,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
) -> bool {
    let min_bot = ceil_y - 18.0;
    let max_bot = ceil_y + 26.0;

    if solids.iter().any(|s| {
        let min = s.min();
        let max = s.max();
        probe_x >= min.x + 2.0 && probe_x <= max.x - 2.0 && min.y >= min_bot && min.y <= max_bot
    }) {
        return true;
    }

    one_ways.iter().any(|p| {
        let bot = p.top_y() - p.thickness;
        probe_x >= p.min_x() + 2.0
            && probe_x <= p.max_x() - 2.0
            && bot >= min_bot
            && bot <= max_bot
    })
}

/// Top of the highest walkable surface (solid deck, one-way catwalk or slope) under `probe_x`
/// whose top lies within `[feet_y - below, feet_y + above]`.
fn walkable_top_near(
    probe_x: f32,
    feet_y: f32,
    below: f32,
    above: f32,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
    slopes: &[SlopeSegment],
) -> Option<f32> {
    let (lo, hi) = (feet_y - below, feet_y + above);
    let solid_tops = solids
        .iter()
        .filter(|s| probe_x >= s.min().x + 2.0 && probe_x <= s.max().x - 2.0)
        .map(|s| s.max().y);
    let plat_tops = one_ways
        .iter()
        .filter(|p| probe_x >= p.min_x() + 2.0 && probe_x <= p.max_x() - 2.0)
        .map(|p| p.top_y());
    let slope_tops = slopes.iter().filter_map(|sl| sl.sample_y(probe_x));
    solid_tops
        .chain(plat_tops)
        .chain(slope_tops)
        .filter(|&top| top >= lo && top <= hi)
        .reduce(f32::max)
}

/// The solid blocking a body at `probe_x` anywhere between its feet and its middle, if any.
fn blocking_solid_at(
    probe_x: f32,
    feet_y: f32,
    center_y: f32,
    solids: &[SolidRect],
) -> Option<&SolidRect> {
    solids
        .iter()
        .filter(|s| {
            let (min, max) = (s.min(), s.max());
            probe_x >= min.x
                && probe_x <= max.x
                && max.y > feet_y + 4.0
                && min.y < center_y - 4.0
        })
        .max_by(|a, b| a.max().y.total_cmp(&b.max().y))
}

/// Decides how a grounded, upright pursuer moving in `dir` handles the terrain just ahead:
/// run on, jump a lip or small gap, step down towards Levy, or stop at the edge.
pub fn plan_pursuit_step(
    pos: Vec2,
    half: Vec2,
    dir: f32,
    player_below: bool,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
    slopes: &[SlopeSegment],
) -> PursuitStep {
    let dir = if dir < 0.0 { -1.0 } else { 1.0 };
    let feet_y = pos.y - half.y;
    let probe_x = pos.x + dir * (half.x + 12.0);

    if let Some(wall) = blocking_solid_at(probe_x, feet_y, pos.y, solids) {
        let top = wall.max().y;
        let lip = top - feet_y;
        // Room to stand on top: nothing solid in the body's height above the lip.
        let headroom = !solids.iter().any(|s| {
            let (min, max) = (s.min(), s.max());
            probe_x >= min.x && probe_x <= max.x && min.y < top + half.y * 2.0 && max.y > top + 1.0
        });
        return if lip <= ENEMY_STEP_UP_MAX && headroom {
            PursuitStep::Jump
        } else {
            PursuitStep::Stop
        };
    }
    if has_walkable_ground_at(probe_x, feet_y, solids, one_ways, slopes) {
        return PursuitStep::Run;
    }
    // A ledge. Look for ground across a small gap at about the same height.
    let mut d = 16.0;
    while d <= ENEMY_GAP_JUMP_MAX + 16.0 {
        let x = probe_x + dir * d;
        if blocking_solid_at(x, feet_y + 8.0, pos.y + 8.0, solids).is_some() {
            break;
        }
        let landing = walkable_top_near(x, feet_y, 40.0, 48.0, solids, one_ways, slopes);
        let landing_wide = walkable_top_near(x + dir * 14.0, feet_y, 40.0, 48.0, solids, one_ways, slopes);
        if landing.is_some() && landing_wide.is_some() {
            return PursuitStep::Jump;
        }
        d += 8.0;
    }
    if player_below && has_floor_below(probe_x, feet_y, solids, one_ways, slopes) {
        PursuitStep::DropDown
    } else {
        PursuitStep::Stop
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_enemy_fighter_ai(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    comms: Option<Res<StoryCommsState>>,
    enc_status: Res<EncounterStatus>,
    solids_q: Query<&SolidRect>,
    one_ways_q: Query<&OneWayPlatform>,
    slopes_q: Query<&SlopeSegment>,
    players: Query<&KinematicBody, (With<Player>, Without<EnemyFighter>)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
    mut enemies: Query<
        (
            Entity,
            &mut EnemyFighter,
            &mut KinematicBody,
            Option<&Hitstop>,
            Option<&Hitstun>,
        ),
        Without<BossState>,
    >,
) {
    if comms.as_deref().is_some_and(StoryCommsState::is_boss_intro_active) {
        for (_, _, mut body, _, _) in &mut enemies {
            body.ground_speed = 0.0;
            body.velocity.x = 0.0;
        }
        return;
    }
    let dt = fixed_time.delta_secs();
    let player_pos = players.single().map(|p| p.position).ok();
    let solids: Vec<SolidRect> = solids_q.iter().copied().collect();
    let one_ways: Vec<OneWayPlatform> = one_ways_q.iter().copied().collect();
    let slopes: Vec<SlopeSegment> = slopes_q.iter().copied().collect();
    let has_geometry = !solids.is_empty() || !one_ways.is_empty() || !slopes.is_empty();
    // Attack tokens: count who is already winding up or swinging.
    let mut active_attackers = enemies
        .iter()
        .filter(|(_, f, ..)| f.is_attacking())
        .count();

    for (entity, mut fighter, mut body, hitstop, hitstun) in &mut enemies {
        if hitstop.is_some_and(Hitstop::is_active) {
            continue;
        }
        fighter.jump_cooldown = (fighter.jump_cooldown - dt).max(0.0);
        fighter.special_cooldown = (fighter.special_cooldown - dt).max(0.0);
        fighter.hold_timer = (fighter.hold_timer - dt).max(0.0);
        let moved_x = (body.position.x - fighter.last_x).abs();
        fighter.last_x = body.position.x;

        if hitstun.is_some_and(Hitstun::is_active) {
            // Interrupt telegraph cleanly when player lands a hit or Buster pellet!
            fighter.state = EnemyAiState::Chase;
            continue;
        }

        let Some(p_pos) = player_pos else {
            continue;
        };

        let delta = p_pos - body.position;
        let dist = delta.length();
        let in_arena = fighter.leash_bounds.is_some() || enc_status.active_title.is_some();
        let is_melee = matches!(
            fighter.archetype,
            EnemyArchetype::LightStriker
                | EnemyArchetype::HeavyBrawler
                | EnemyArchetype::ShadowAssassin
        );
        let aggro_range = if in_arena { 820.0 } else { STAGE_AGGRO_RADIUS };

        // Keep AI from voluntarily walking off its island / arena deck ledges
        let (arena_min_x, arena_max_x) = if let Some((mn, mx)) = fighter.leash_bounds {
            (mn, mx)
        } else {
            let leash = if fighter.home_pos.x < 635.0 { 72.0 } else { 185.0 };
            (fighter.home_pos.x - leash, fighter.home_pos.x + leash)
        };
        // Once hunting, a stage enemy pursues up to a screen from its post; arena fighters keep
        // to their arena.
        let (chase_min_x, chase_max_x) = if fighter.leash_bounds.is_some() {
            (arena_min_x, arena_max_x)
        } else {
            (
                fighter.home_pos.x - PURSUIT_LEASH,
                fighter.home_pos.x + PURSUIT_LEASH,
            )
        };

        let g_sign = if body.is_gravity_inverted() { -1.0 } else { 1.0 };
        let body_pos = body.position;
        let body_half_x = body.half_extents.x;
        let feet_y = body.feet_y();
        let contact_y = if g_sign < 0.0 {
            body.position.y + body.half_extents.y
        } else {
            feet_y
        };
        let can_step_dir = |dir: f32, lookahead: f32| -> bool {
            if !has_geometry || dir.abs() < 0.1 {
                return true;
            }
            let probe_x = body_pos.x + dir.signum() * (body_half_x + lookahead);
            let walkable = if g_sign < 0.0 {
                has_walkable_ceiling_at(probe_x, contact_y, &solids, &one_ways)
            } else {
                has_walkable_ground_at(probe_x, feet_y, &solids, &one_ways, &slopes)
            };
            walkable && !has_blocking_wall_at(probe_x, body_pos.y, &solids)
        };

        match fighter.state {
            EnemyAiState::Patrol => {
                // Active sentinel pacing around home post, strictly honoring real platform ledges & walls!
                let patrol_half = 44.0_f32;
                let p_min = (fighter.home_pos.x - patrol_half).max(arena_min_x + 8.0);
                let p_max = (fighter.home_pos.x + patrol_half).min(arena_max_x - 8.0);
                if p_max - p_min > 18.0 && body.state == MovementState::Grounded {
                    let away_from_post = body.position.x < p_min - 6.0 || body.position.x > p_max + 6.0;
                    if body.position.x <= p_min {
                        body.facing = 1.0;
                    } else if body.position.x >= p_max {
                        body.facing = -1.0;
                    }
                    if !can_step_dir(body.facing, 10.0) {
                        if away_from_post && fighter.leash_bounds.is_none() {
                            // A pursuer that can't walk back to its post takes up a new one here.
                            fighter.home_pos.x = body.position.x;
                        }
                        body.facing = -body.facing;
                    }
                    if can_step_dir(body.facing, 10.0) {
                        let pace = body.facing * fighter.archetype.move_speed() * 0.42;
                        body.ground_speed = pace;
                        body.velocity.x = pace;
                    } else {
                        body.ground_speed = 0.0;
                        body.velocity.x = 0.0;
                    }
                } else {
                    body.ground_speed *= (1.0 - dt * 6.0).max(0.0);
                }
                if dist <= aggro_range {
                    fighter.state = EnemyAiState::Chase;
                    fighter.lost_sight_timer = 0.0;
                }
            }
            EnemyAiState::Chase => {
                if in_arena {
                    if dist > aggro_range * 1.25 {
                        fighter.state = EnemyAiState::Patrol;
                        continue;
                    }
                } else {
                    if dist <= aggro_range {
                        fighter.lost_sight_timer = 0.0;
                    } else {
                        fighter.lost_sight_timer += dt;
                    }
                    if dist > 1200.0 || fighter.lost_sight_timer >= PURSUIT_GIVE_UP_SECS {
                        fighter.lost_sight_timer = 0.0;
                        fighter.stuck_timer = 0.0;
                        fighter.state = EnemyAiState::Patrol;
                        continue;
                    }
                }

                let desired_dir = if delta.x.abs() > 8.0 {
                    delta.x.signum()
                } else {
                    body.facing
                };
                body.facing = desired_dir;

                // ArcaneZoner kites back to mid-range and Phase-Blinks safely onto walkable floor when rushed!
                if fighter.archetype == EnemyArchetype::ArcaneZoner {
                    if dist < 72.0 && fighter.special_cooldown <= 0.0 {
                        let from = body.position;
                        let retreat_dir = -desired_dir;
                        let mut target_x =
                            (body.position.x + retreat_dir * 125.0).clamp(arena_min_x, arena_max_x);
                        if has_geometry {
                            // Step inward until landing point sits safely on walkable ground
                            let mut found_safe = None;
                            for frac in [1.0_f32, 0.78, 0.56, 0.35] {
                                let cand = (body.position.x + retreat_dir * 125.0 * frac)
                                    .clamp(arena_min_x, arena_max_x);
                                let cand_walkable = if g_sign < 0.0 {
                                    has_walkable_ceiling_at(cand, contact_y, &solids, &one_ways)
                                } else {
                                    has_walkable_ground_at(cand, feet_y, &solids, &one_ways, &slopes)
                                };
                                if cand_walkable
                                    && !has_blocking_wall_at(cand, body.position.y, &solids)
                                {
                                    found_safe = Some(cand);
                                    break;
                                }
                            }
                            if let Some(safe) = found_safe {
                                target_x = safe;
                            } else {
                                target_x = body.position.x;
                            }
                        }
                        if (target_x - body.position.x).abs() > 16.0 {
                            body.position.x = target_x;
                            body.velocity = Vec2::new(retreat_dir * 32.0, 85.0 * g_sign);
                            body.ground_speed = 0.0;
                            body.state = MovementState::Airborne;
                            fighter.special_cooldown = 2.6;
                            commands.entity(entity).insert(Invulnerable::new(0.20));
                            vis_events.write(CombatVisualEvent::EnemyBlink {
                                from,
                                to: body.position,
                            });
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position,
                                max_radius: 30.0,
                                color_rgb: [3.6, 0.55, 5.2],
                            });
                            continue;
                        }
                    }

                    let move_dir = if dist < 115.0 {
                        -desired_dir
                    } else if dist > 235.0 {
                        desired_dir
                    } else {
                        0.0
                    };
                    let at_edge = (body.position.x <= chase_min_x && move_dir < 0.0)
                        || (body.position.x >= chase_max_x && move_dir > 0.0)
                        || (body.state == MovementState::Grounded
                            && move_dir != 0.0
                            && !can_step_dir(move_dir, 12.0));
                    let target_spd = if at_edge {
                        0.0
                    } else {
                        move_dir * fighter.archetype.move_speed()
                    };
                    if body.state == MovementState::Grounded {
                        body.ground_speed = target_spd;
                        body.velocity.x = target_spd;
                    } else {
                        body.velocity.x = body.velocity.x.lerp(target_spd, (dt * 4.0).min(1.0));
                    }

                    if dist <= fighter.archetype.attack_range()
                        && delta.y.abs() < 115.0
                        && fighter.special_cooldown <= 0.0
                        && active_attackers < MAX_ACTIVE_ATTACKERS
                    {
                        active_attackers += 1;
                        body.ground_speed = 0.0;
                        body.velocity.x *= 0.20;
                        // Alternate: 1st cast = Aimed Arcane Orb (2), 2nd cast = Arcane Pillar Eruption (7)!
                        if fighter.pattern_counter.is_multiple_of(2) {
                            fighter.attack_variant = 2;
                        } else {
                            fighter.attack_variant = 7;
                        }
                        fighter.pattern_counter = fighter.pattern_counter.wrapping_add(1);
                        fighter.state = EnemyAiState::Telegraph {
                            remaining: fighter.archetype.telegraph_secs(),
                        };
                    }
                    continue;
                }

                // Melee pursuers drop through one-way floors to reach Levy below. Outside arenas
                // only upright fighters do (ceiling walkers keep to their ceiling).
                if is_melee
                    && (in_arena || g_sign > 0.0)
                    && body.state == MovementState::Grounded
                    && body.on_one_way
                    && delta.y < -28.0
                    && has_floor_below(body.position.x, feet_y, &solids, &one_ways, &slopes)
                {
                    body.drop_through_timer = 0.22;
                    body.state = MovementState::Airborne;
                    body.on_one_way = false;
                    body.position.y -= 3.0;
                    body.ground_speed = 0.0;
                    body.velocity = Vec2::new(
                        desired_dir * fighter.archetype.move_speed() * 0.85,
                        -95.0,
                    );
                    continue;
                }

                // Attack tokens: while two others are already swinging, melee fighters close to
                // just outside striking range and wait for an opening instead of piling in.
                let may_attack = active_attackers < MAX_ACTIVE_ATTACKERS;
                let hold_dist = fighter.archetype.attack_range() + 34.0;
                let waiting_turn = is_melee
                    && !may_attack
                    && delta.x.abs() < hold_dist
                    && delta.y.abs() < 60.0;
                let mut run_dir = if waiting_turn {
                    if delta.x.abs() < hold_dist - 22.0 {
                        -desired_dir * 0.4
                    } else {
                        0.0
                    }
                } else if fighter.hold_timer > 0.0 {
                    0.0
                } else {
                    desired_dir
                };

                // Read the terrain ahead: run on, jump a lip or gap, step down, or stop.
                let mut want_jump = false;
                if body.state == MovementState::Grounded && run_dir != 0.0 && has_geometry {
                    let step = if g_sign < 0.0 {
                        if can_step_dir(run_dir, 12.0) {
                            PursuitStep::Run
                        } else {
                            PursuitStep::Stop
                        }
                    } else if in_arena {
                        // Arena rules: step off upper catwalks towards Levy, never off the deck.
                        let arena_can_step_down = is_melee
                            && body.on_one_way
                            && delta.y < -18.0
                            && has_floor_below(
                                body_pos.x + run_dir.signum() * (body_half_x + 14.0),
                                feet_y,
                                &solids,
                                &one_ways,
                                &slopes,
                            );
                        if can_step_dir(run_dir, 12.0) || arena_can_step_down {
                            PursuitStep::Run
                        } else {
                            PursuitStep::Stop
                        }
                    } else {
                        plan_pursuit_step(
                            body.position,
                            body.half_extents,
                            run_dir,
                            is_melee && delta.y < -18.0,
                            &solids,
                            &one_ways,
                            &slopes,
                        )
                    };
                    match step {
                        PursuitStep::Run | PursuitStep::DropDown => {}
                        PursuitStep::Jump if fighter.jump_cooldown <= 0.0 && is_melee => {
                            want_jump = true;
                        }
                        PursuitStep::Jump | PursuitStep::Stop => run_dir = 0.0,
                    }
                }
                if (body.position.x <= chase_min_x && run_dir < 0.0)
                    || (body.position.x >= chase_max_x && run_dir > 0.0)
                {
                    run_dir = 0.0;
                    want_jump = false;
                }
                let speed = fighter.archetype.move_speed();
                let target_spd = run_dir * speed;

                if body.state == MovementState::Grounded {
                    body.ground_speed = target_spd;
                    body.velocity.x = target_spd;

                    // Stuck: pushing forward but not moving (a lip, a missed jump, a crowd).
                    if target_spd.abs() > 1.0 && moved_x < 0.25 && !want_jump {
                        fighter.stuck_timer += dt;
                    } else {
                        fighter.stuck_timer = (fighter.stuck_timer - dt * 2.0).max(0.0);
                    }
                    if fighter.stuck_timer >= ENEMY_STUCK_GIVE_UP_SECS {
                        // Route blocked: hold this ground for a beat rather than grinding a wall.
                        fighter.stuck_timer = 0.0;
                        fighter.hold_timer = 1.2;
                    } else if fighter.stuck_timer >= ENEMY_STUCK_HOP_SECS
                        && fighter.jump_cooldown <= 0.0
                        && g_sign > 0.0
                    {
                        want_jump = true;
                    }

                    // Melee fighters hop up onto platforms Levy stands on.
                    let can_hop = if in_arena {
                        is_melee
                    } else {
                        matches!(
                            fighter.archetype,
                            EnemyArchetype::LightStriker | EnemyArchetype::ShadowAssassin
                        ) || (is_melee && g_sign > 0.0)
                    };
                    let hop_min_dy = if in_arena { 32.0 } else { 40.0 };
                    let hop_max_dx = if in_arena { 165.0 } else { 150.0 };
                    // Outside arenas, only hop when there is something within reach to land on.
                    let ledge_within_reach = in_arena
                        || g_sign < 0.0
                        || [0.0_f32, 40.0, 80.0, 120.0].iter().any(|&ahead| {
                            walkable_top_near(
                                body_pos.x + desired_dir * ahead,
                                feet_y + 56.0,
                                34.0,
                                26.0,
                                &solids,
                                &one_ways,
                                &slopes,
                            )
                            .is_some()
                        });
                    if want_jump {
                        body.velocity.y = ENEMY_PURSUIT_JUMP_VY * g_sign;
                        let carry = if run_dir != 0.0 { run_dir } else { desired_dir };
                        body.velocity.x = carry.signum() * speed.max(165.0);
                        body.ground_speed = body.velocity.x;
                        body.state = MovementState::Airborne;
                        fighter.jump_cooldown = 0.75;
                        fighter.stuck_timer = 0.0;
                    } else if can_hop
                        && delta.y * g_sign > hop_min_dy
                        && delta.x.abs() < hop_max_dx
                        && ledge_within_reach
                        && (in_arena || can_step_dir(desired_dir, 14.0) || delta.x.abs() < 44.0)
                        && fighter.jump_cooldown <= 0.0
                    {
                        body.velocity.y = (if in_arena { 435.0 } else { 405.0 }) * g_sign;
                        body.state = MovementState::Airborne;
                        fighter.jump_cooldown = match fighter.archetype {
                            EnemyArchetype::ShadowAssassin => 0.85,
                            EnemyArchetype::LightStriker => 1.15,
                            _ => 1.35,
                        };
                    }
                } else {
                    // Keep a jump's carry: only steer when slowing would not cut the jump short.
                    let carrying = body.velocity.x.signum() == target_spd.signum()
                        && body.velocity.x.abs() > target_spd.abs();
                    if !carrying {
                        body.velocity.x = body.velocity.x.lerp(target_spd, (dt * 4.5).min(1.0));
                    }
                }

                if !may_attack {
                    continue;
                }

                match fighter.archetype {
                    EnemyArchetype::HeavyBrawler => {
                        if dist <= 78.0
                            && delta.y.abs() < 38.0
                            && body.state == MovementState::Grounded
                            && fighter.special_cooldown <= 0.0
                        {
                            body.ground_speed = 0.0;
                            body.velocity.x = 0.0;
                            // Alternate between Seismic Ground Stomp (1) & 360° Whirlwind Greataxe Spin (6)!
                            if fighter.pattern_counter.is_multiple_of(2) {
                                fighter.attack_variant = 1;
                                fighter.state = EnemyAiState::Telegraph { remaining: 0.56 };
                            } else {
                                fighter.attack_variant = 6;
                                fighter.state = EnemyAiState::Telegraph { remaining: 0.56 };
                                vis_events.write(CombatVisualEvent::ShockwaveRing {
                                    pos: body.position,
                                    max_radius: 36.0,
                                    color_rgb: [5.0, 2.0, 0.35],
                                });
                            }
                            fighter.pattern_counter = fighter.pattern_counter.wrapping_add(1);
                        } else if dist <= fighter.archetype.attack_range() && delta.y.abs() < 36.0 {
                            body.ground_speed = 0.0;
                            body.velocity.x *= 0.25;
                            fighter.attack_variant = 0;
                            fighter.state = EnemyAiState::Telegraph {
                                remaining: fighter.archetype.telegraph_secs(),
                            };
                        }
                    }
                    EnemyArchetype::ShadowAssassin => {
                        if (56.0..=172.0).contains(&dist)
                            && delta.y.abs() < 46.0
                            && fighter.special_cooldown <= 0.0
                        {
                            body.ground_speed *= 0.2;
                            body.velocity.x *= 0.2;
                            // Alternate Shadow Dash-Through (3) & Smoke Backflip Kunai Throw (8)!
                            if fighter.pattern_counter.is_multiple_of(2) {
                                fighter.attack_variant = 3;
                                fighter.state = EnemyAiState::Telegraph {
                                    remaining: fighter.archetype.telegraph_secs(),
                                };
                            } else {
                                fighter.attack_variant = 8;
                                fighter.state = EnemyAiState::Telegraph { remaining: 0.26 };
                            }
                            fighter.pattern_counter = fighter.pattern_counter.wrapping_add(1);
                        } else if body.state == MovementState::Airborne
                            && delta.y < -30.0
                            && delta.x.abs() < 64.0
                            && fighter.special_cooldown <= 0.0
                        {
                            fighter.attack_variant = 3;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.22 };
                        } else if dist <= 44.0 && delta.y.abs() < 34.0 {
                            body.ground_speed = 0.0;
                            body.velocity.x *= 0.25;
                            fighter.attack_variant = 0;
                            fighter.state = EnemyAiState::Telegraph { remaining: 0.28 };
                        }
                    }
                    EnemyArchetype::LightStriker => {
                        if dist <= 34.0
                            && delta.y.abs() < 30.0
                            && body.state == MovementState::Grounded
                            && fighter.special_cooldown <= 0.0
                        {
                            // Agile Backstep Evade Roll — only if walkable ground exists behind!
                            let back = -desired_dir;
                            let safe_x = (body.position.x + back * 36.0).clamp(arena_min_x, arena_max_x);
                            if (safe_x - body.position.x).abs() > 12.0 && can_step_dir(back, 22.0) {
                                body.ground_speed = back * 210.0;
                                body.velocity.x = body.ground_speed;
                                fighter.attack_variant = 5;
                                fighter.special_cooldown = 2.4;
                                commands.entity(entity).insert(Invulnerable::new(0.18));
                                vis_events.write(CombatVisualEvent::ShockwaveRing {
                                    pos: body.position,
                                    max_radius: 22.0,
                                    color_rgb: [4.6, 1.4, 0.8],
                                });
                                fighter.state = EnemyAiState::Attacking { remaining: 0.22 };
                                continue;
                            }
                        }
                        if dist <= fighter.archetype.attack_range() && delta.y.abs() < 36.0 {
                            body.ground_speed = 0.0;
                            body.velocity.x *= 0.25;
                            fighter.attack_variant = 0;
                            fighter.state = EnemyAiState::Telegraph {
                                remaining: fighter.archetype.telegraph_secs(),
                            };
                        }
                    }
                    EnemyArchetype::ArcaneZoner
                    | EnemyArchetype::FoundryBoss
                    | EnemyArchetype::CryoBoss
                    | EnemyArchetype::VoltBoss
                    | EnemyArchetype::ArchitectBoss => {
                        if dist <= fighter.archetype.attack_range() && delta.y.abs() < 36.0 {
                            body.ground_speed = 0.0;
                            body.velocity.x *= 0.25;
                            fighter.attack_variant = 0;
                            fighter.state = EnemyAiState::Telegraph {
                                remaining: fighter.archetype.telegraph_secs(),
                            };
                        }
                    }
                }
                if fighter.is_attacking() {
                    active_attackers += 1;
                }
            }
            EnemyAiState::Telegraph { mut remaining } => {
                body.ground_speed *= (1.0 - dt * 10.0).max(0.0);
                remaining -= dt;
                if remaining <= 0.0 {
                    match fighter.attack_variant {
                        1 => {
                            let slam_pos = Vec2::new(body.position.x, contact_y + 10.0 * g_sign);
                            commands.spawn((
                                Name::new("BrawlerSeismicStomp"),
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 52.0,
                                    damage: 19.0,
                                    base_kb: 235.0,
                                    kb_scale: 2.9,
                                    momentum_mult: 0.0,
                                    angle_deg: 74.0,
                                    attacker_speed: 0.0,
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 6,
                                },
                                Transform::from_xyz(slam_pos.x, slam_pos.y, 1.5),
                            ));
                            vis_events.write(CombatVisualEvent::GroundSlam { pos: slam_pos });
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: slam_pos,
                                max_radius: 58.0,
                                color_rgb: [4.8, 1.6, 0.35],
                            });
                            fighter.special_cooldown = 3.2;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.22 };
                        }
                        2 => {
                            let aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            let origin = body.position + Vec2::new(body.facing * 18.0, 6.0 * g_sign);
                            commands.spawn((
                                Name::new("ArcanePlasmaOrb"),
                                TurretProjectile {
                                    velocity: aim_dir * 235.0,
                                    is_arcane: true,
                                    is_magma_wave: false,
                                    is_cryo_wave: false,
                                    is_volt_wave: false,
                                    is_golden_lance: false,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 8.0,
                                    damage: 11.0,
                                    base_kb: 165.0,
                                    kb_scale: 1.8,
                                    momentum_mult: 0.0,
                                    angle_deg: 34.0,
                                    attacker_speed: 0.0,
                                    facing: aim_dir.x.signum(),
                                    lifetime: Timer::from_seconds(1.8, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.0),
                                Visibility::default(),
                            ));
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: origin,
                                max_radius: 26.0,
                                color_rgb: [3.8, 0.55, 5.2],
                            });
                            fighter.special_cooldown = 1.65;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.20 };
                        }
                        3 => {
                            let dive = body.state == MovementState::Airborne && delta.y * g_sign < -20.0;
                            let dash_vx = if dive || can_step_dir(body.facing, 18.0) {
                                body.facing * 305.0
                            } else {
                                0.0
                            };
                            body.ground_speed = dash_vx;
                            body.velocity.x = dash_vx;
                            if dive {
                                body.velocity.y = -320.0 * g_sign;
                            }
                            let offset = Vec2::new(22.0, (if dive { -8.0 } else { 2.0 }) * g_sign);
                            let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                            commands.spawn((
                                Name::new("ShadowBlitzHitbox"),
                                AttachedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset,
                                    radius: 16.0,
                                    damage: 12.0,
                                    base_kb: 175.0,
                                    kb_scale: 2.1,
                                    momentum_mult: 0.25,
                                    angle_deg: if dive { -45.0 } else { 32.0 },
                                    attacker_speed: body.speed(),
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.18, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 4,
                                },
                                Transform::from_xyz(pos.x, pos.y, 1.0),
                            ));
                            vis_events.write(CombatVisualEvent::SideBlitz {
                                pos: body.position,
                                facing: body.facing,
                            });
                            vis_events.write(CombatVisualEvent::SlashArc {
                                pos,
                                facing: body.facing,
                                angle_rad: if dive { -0.65 } else { 0.0 },
                                radius: 26.0,
                                heavy: true,
                                color_rgb: [4.6, 0.45, 3.6],
                            });
                            fighter.special_cooldown = 2.4;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.20 };
                        }
                        // 6: Iron Brawler 360° Whirlwind Greataxe Spin!
                        6 => {
                            body.ground_speed = if body.state != MovementState::Grounded
                                || can_step_dir(body.facing, 14.0)
                            {
                                body.facing * 125.0
                            } else {
                                0.0
                            };
                            body.velocity.x = body.ground_speed;
                            commands.spawn((
                                Name::new("BrawlerWhirlwindHitbox"),
                                AttachedHitbox,
                                DualSidedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::new(0.0, 2.0),
                                    radius: 34.0,
                                    damage: 16.0,
                                    base_kb: 235.0,
                                    kb_scale: 2.7,
                                    momentum_mult: 0.18,
                                    angle_deg: 50.0,
                                    attacker_speed: 125.0,
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.48, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: true,
                                    min_hitstop_frames: 5,
                                },
                                Transform::from_xyz(body.position.x, body.position.y + 2.0, 1.5),
                            ));
                            vis_events.write(CombatVisualEvent::CycloneSpin {
                                pos: body.position + Vec2::new(0.0, 2.0),
                                radius: 38.0,
                                color_rgb: [5.0, 1.9, 0.35],
                            });
                            fighter.special_cooldown = 3.2;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.50 };
                        }
                        // 7: Plasma Arcanist Arcane Pillar Eruption (telegraphed ground rune under P1!)
                        7 => {
                            let rune_pos = Vec2::new(p_pos.x.clamp(arena_min_x, arena_max_x), p_pos.y - 16.0);
                            commands.spawn((
                                Name::new("PendingArcanePillar"),
                                PendingArcanePillar {
                                    owner: entity,
                                    pos: rune_pos,
                                    timer: 0.62,
                                    is_cryo: false,
                                    is_volt: false,
                                },
                            ));
                            vis_events.write(CombatVisualEvent::ArcanePillarTelegraph {
                                pos: rune_pos,
                                duration: 0.62,
                            });
                            fighter.special_cooldown = 2.2;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.24 };
                        }
                        // 8: Shadow Assassin Smoke Backflip + Crimson Kunai Bolt (stay on platform!)
                        8 => {
                            let back = -body.facing;
                            if can_step_dir(back, 36.0) {
                                body.ground_speed = back * 185.0;
                                body.velocity = Vec2::new(back * 185.0, 165.0 * g_sign);
                            } else {
                                body.ground_speed = 0.0;
                                body.velocity = Vec2::new(0.0, 155.0 * g_sign);
                            }
                            body.state = MovementState::Airborne;
                            commands.entity(entity).insert(Invulnerable::new(0.16));
                            let aim_dir = (p_pos - body.position)
                                .normalize_or(Vec2::new(body.facing, 0.0));
                            let origin = body.position + Vec2::new(body.facing * 16.0, 4.0 * g_sign);
                            commands.spawn((
                                Name::new("AssassinKunaiBolt"),
                                TurretProjectile {
                                    velocity: aim_dir * 310.0,
                                    is_arcane: false,
                                    is_magma_wave: false,
                                    is_cryo_wave: false,
                                    is_volt_wave: false,
                                    is_golden_lance: false,
                                },
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset: Vec2::ZERO,
                                    radius: 7.0,
                                    damage: 10.0,
                                    base_kb: 155.0,
                                    kb_scale: 1.6,
                                    momentum_mult: 0.0,
                                    angle_deg: 28.0,
                                    attacker_speed: 0.0,
                                    facing: aim_dir.x.signum(),
                                    lifetime: Timer::from_seconds(1.2, TimerMode::Once),
                                    piercing: false,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: false,
                                    min_hitstop_frames: 3,
                                },
                                Transform::from_xyz(origin.x, origin.y, 3.0),
                                Visibility::default(),
                            ));
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: body.position,
                                max_radius: 24.0,
                                color_rgb: [4.6, 0.45, 3.4],
                            });
                            fighter.special_cooldown = 2.1;
                            fighter.state = EnemyAiState::Attacking { remaining: 0.24 };
                        }
                        _ => {
                            let is_heavy = fighter.archetype == EnemyArchetype::HeavyBrawler;
                            let lunge = if is_heavy { 110.0 } else { 190.0 };
                            body.ground_speed = if body.state != MovementState::Grounded
                                || can_step_dir(body.facing, 12.0)
                            {
                                body.facing * lunge
                            } else {
                                0.0
                            };
                            body.velocity.x = body.ground_speed;

                            let offset = Vec2::new(if is_heavy { 26.0 } else { 22.0 }, 2.0 * g_sign);
                            let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                            commands.spawn((
                                Name::new("EnemyMeleeHitbox"),
                                AttachedHitbox,
                                Hitbox {
                                    owner: entity,
                                    team: Team::Enemy,
                                    offset,
                                    radius: if is_heavy { 18.0 } else { 14.0 },
                                    damage: if is_heavy { 17.0 } else { 10.0 },
                                    base_kb: if is_heavy { 210.0 } else { 145.0 },
                                    kb_scale: if is_heavy { 2.6 } else { 1.8 },
                                    momentum_mult: 0.25,
                                    angle_deg: 35.0,
                                    attacker_speed: body.speed(),
                                    facing: body.facing,
                                    lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                                    piercing: true,
                                    despawn_on_expire: true,
                                    recoil_bounce_vy: None,
                                    hit_entities: HashSet::new(),
                                    is_charged: is_heavy,
                                    min_hitstop_frames: if is_heavy { 5 } else { 3 },
                                },
                                Transform::from_xyz(pos.x, pos.y, 1.0),
                            ));
                            vis_events.write(CombatVisualEvent::SlashArc {
                                pos,
                                facing: body.facing,
                                angle_rad: 0.0,
                                radius: if is_heavy { 26.0 } else { 20.0 },
                                heavy: is_heavy,
                                color_rgb: if is_heavy {
                                    [4.8, 1.4, 0.35]
                                } else {
                                    [4.6, 0.65, 0.55]
                                },
                            });

                            fighter.state = EnemyAiState::Attacking { remaining: 0.16 };
                        }
                    }
                } else {
                    fighter.state = EnemyAiState::Telegraph { remaining };
                }
            }
            EnemyAiState::Attacking { mut remaining } => {
                // Never let a grounded enemy melee lunge, dash, whirlwind, or evade step off a cliff!
                if body.state == MovementState::Grounded && body.ground_speed.abs() > 1.0 {
                    let move_dir = body.ground_speed.signum();
                    let at_edge = (body.position.x <= arena_min_x + 4.0 && move_dir < 0.0)
                        || (body.position.x >= arena_max_x - 4.0 && move_dir > 0.0)
                        || !can_step_dir(move_dir, 10.0);
                    if at_edge {
                        body.ground_speed = 0.0;
                        body.velocity.x = 0.0;
                    }
                }
                remaining -= dt;
                if remaining <= 0.0 {
                    // Rogue Striker chains a crisp 2nd cross-slash (`variant 4`) if player stays close!
                    if fighter.archetype == EnemyArchetype::LightStriker
                        && fighter.attack_variant == 0
                        && dist <= 56.0
                        && delta.y.abs() < 36.0
                    {
                        fighter.attack_variant = 4;
                        body.facing = if delta.x.abs() > 4.0 {
                            delta.x.signum()
                        } else {
                            body.facing
                        };
                        body.ground_speed = if body.state != MovementState::Grounded
                            || can_step_dir(body.facing, 12.0)
                        {
                            body.facing * 175.0
                        } else {
                            0.0
                        };
                        body.velocity.x = body.ground_speed;
                        let offset = Vec2::new(24.0, 4.0);
                        let pos = body.position + Vec2::new(offset.x * body.facing, offset.y);
                        commands.spawn((
                            Name::new("RogueComboFinisherHitbox"),
                            AttachedHitbox,
                            Hitbox {
                                owner: entity,
                                team: Team::Enemy,
                                offset,
                                radius: 16.0,
                                damage: 11.0,
                                base_kb: 185.0,
                                kb_scale: 2.2,
                                momentum_mult: 0.25,
                                angle_deg: 46.0,
                                attacker_speed: body.speed(),
                                facing: body.facing,
                                lifetime: Timer::from_seconds(0.14, TimerMode::Once),
                                piercing: true,
                                despawn_on_expire: true,
                                recoil_bounce_vy: None,
                                hit_entities: HashSet::new(),
                                is_charged: false,
                                min_hitstop_frames: 4,
                            },
                            Transform::from_xyz(pos.x, pos.y, 1.0),
                        ));
                        vis_events.write(CombatVisualEvent::SlashArc {
                            pos,
                            facing: body.facing,
                            angle_rad: 0.45,
                            radius: 24.0,
                            heavy: true,
                            color_rgb: [5.0, 1.1, 0.55],
                        });
                        fighter.state = EnemyAiState::Attacking { remaining: 0.16 };
                        continue;
                    }

                    let rec = match fighter.archetype {
                        EnemyArchetype::HeavyBrawler => 0.78,
                        EnemyArchetype::ArcaneZoner => 0.58,
                        EnemyArchetype::ShadowAssassin => 0.42,
                        EnemyArchetype::LightStriker => 0.42,
                        EnemyArchetype::FoundryBoss
                        | EnemyArchetype::CryoBoss
                        | EnemyArchetype::VoltBoss
                        | EnemyArchetype::ArchitectBoss => 0.72,
                    };
                    fighter.state = EnemyAiState::Recovery { remaining: rec };
                } else {
                    fighter.state = EnemyAiState::Attacking { remaining };
                }
            }
            EnemyAiState::Recovery { mut remaining } => {
                body.ground_speed *= (1.0 - dt * 8.0).max(0.0);
                remaining -= dt;
                if remaining <= 0.0 {
                    fighter.attack_variant = 0;
                    fighter.state = EnemyAiState::Chase;
                } else {
                    fighter.state = EnemyAiState::Recovery { remaining };
                }
            }
        }
    }
}

/// Detonates delayed Plasma Arcanist ground runes into vertical violet Arcane Pillar Eruptions!
fn tick_pending_arcane_pillars(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut pillars: Query<(Entity, &mut PendingArcanePillar)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    for (entity, mut pillar) in &mut pillars {
        pillar.timer -= dt;
        if pillar.timer <= 0.0 {
            let erupt_pos = pillar.pos + Vec2::new(0.0, 32.0);
            commands.spawn((
                Name::new("ArcanePillarHitbox"),
                DualSidedHitbox,
                Hitbox {
                    owner: pillar.owner,
                    team: Team::Enemy,
                    offset: Vec2::ZERO,
                    radius: 26.0,
                    damage: 14.0,
                    base_kb: 225.0,
                    kb_scale: 2.3,
                    momentum_mult: 0.0,
                    angle_deg: 82.0,
                    attacker_speed: 0.0,
                    facing: 1.0,
                    lifetime: Timer::from_seconds(0.16, TimerMode::Once),
                    piercing: true,
                    despawn_on_expire: true,
                    recoil_bounce_vy: None,
                    hit_entities: HashSet::new(),
                    is_charged: true,
                    min_hitstop_frames: 5,
                },
                Transform::from_xyz(erupt_pos.x, erupt_pos.y, 2.0),
            ));
            vis_events.write(CombatVisualEvent::ArcanePillarErupt { pos: pillar.pos });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: pillar.pos + Vec2::new(0.0, 10.0),
                max_radius: 42.0,
                color_rgb: if pillar.is_volt {
                    [3.6, 1.4, 5.8]
                } else if pillar.is_cryo {
                    [0.42, 3.8, 5.6]
                } else {
                    [4.2, 0.75, 5.4]
                },
            });
            commands.entity(entity).despawn();
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_wall_turrets(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    comms: Option<Res<StoryCommsState>>,
    players: Query<&KinematicBody, (With<Player>, Without<WallTurret>)>,
    mut score: ResMut<ArenaScore>,
    mut turrets: Query<(
        Entity,
        &mut WallTurret,
        &mut KinematicBody,
        &mut DamagePercent,
    )>,
) {
    if comms.as_deref().is_some_and(StoryCommsState::is_boss_intro_active) {
        return;
    }
    let dt = fixed_time.delta_secs();
    let player_pos = players.single().map(|p| p.position).ok();

    for (entity, mut turret, mut body, mut percent) in &mut turrets {
        body.position = turret.home_pos;
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        body.state = MovementState::Grounded;

        if turret.disabled_timer > 0.0 {
            turret.disabled_timer = (turret.disabled_timer - dt).max(0.0);
            if turret.disabled_timer <= 0.0 {
                percent.0 = 0.0;
                turret.fire_timer = turret.fire_interval * 0.7;
            }
            continue;
        }

        if percent.0 >= turret.hp_threshold {
            turret.disabled_timer = 6.5;
            percent.0 = 0.0;
            score.turrets_destroyed += 1;
            commands
                .entity(entity)
                .remove::<Hitstun>()
                .remove::<Hitstop>()
                .insert(Invulnerable::new(6.5));
            continue;
        }

        let in_range = player_pos.is_some_and(|p| (p - turret.home_pos).length() < 340.0);
        if !in_range {
            turret.fire_timer = turret.fire_interval * 0.6;
            continue;
        }

        turret.fire_timer -= dt;
        if turret.fire_timer <= 0.0 {
            turret.fire_timer = turret.fire_interval;
            let origin = turret.home_pos + Vec2::new(turret.facing * 14.0, 0.0);
            commands.spawn((
                Name::new("TurretOrb"),
                TurretProjectile {
                    velocity: Vec2::new(turret.facing * 205.0, 0.0),
                    is_arcane: false,
                    is_magma_wave: false,
                    is_cryo_wave: false,
                    is_volt_wave: false,
                    is_golden_lance: false,
                },
                Hitbox {
                    owner: entity,
                    team: Team::Enemy,
                    offset: Vec2::ZERO,
                    radius: 6.0,
                    damage: 9.0,
                    base_kb: 140.0,
                    kb_scale: 1.2,
                    momentum_mult: 0.0,
                    angle_deg: 30.0,
                    attacker_speed: 0.0,
                    facing: turret.facing,
                    lifetime: Timer::from_seconds(1.5, TimerMode::Once),
                    piercing: false,
                    despawn_on_expire: true,
                    recoil_bounce_vy: None,
                    hit_entities: HashSet::new(),
                    is_charged: false,
                    min_hitstop_frames: 3,
                },
                Transform::from_xyz(origin.x, origin.y, 3.0),
                Visibility::default(),
            ));
        }
    }
}

fn advance_turret_projectiles(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    solids: Query<&SolidRect>,
    mut orbs: Query<(Entity, &TurretProjectile, &Hitbox, &mut Transform)>,
) {
    let dt = fixed_time.delta_secs();
    let solid_list: Vec<SolidRect> = solids.iter().copied().collect();

    for (entity, proj, hb, mut tf) in &mut orbs {
        tf.translation.x += proj.velocity.x * dt;
        tf.translation.y += proj.velocity.y * dt;

        let p = tf.translation.truncate();
        let hit_wall = solid_list.iter().any(|rect| {
            // Ground-skimming magma, cryo, volt, & golden lance waves ignore floor decks underneath them, only stopping at walls/gates
            if (proj.is_magma_wave || proj.is_cryo_wave || proj.is_volt_wave || proj.is_golden_lance)
                && rect.half_extents.x > rect.half_extents.y * 1.4
            {
                return false;
            }
            let min = rect.min();
            let max = rect.max();
            p.x + hb.radius >= min.x
                && p.x - hb.radius <= max.x
                && p.y + hb.radius >= min.y
                && p.y - hb.radius <= max.y
        });
        if hit_wall {
            commands.entity(entity).despawn();
        }
    }
}

/// Applies non-instant-death spike hazard knockback + brief i-frames (`SPEC.MD` Zone B).
#[allow(clippy::type_complexity)]
fn resolve_spike_hazards(
    mut commands: Commands,
    world_era: Res<WorldEra>,
    spikes: Query<(&SpikeHazard, Option<&PhaseEra>)>,
    mut players: Query<
        (
            Entity,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&SnowmobileRider>,
            Option<&Invulnerable>,
            Option<&StunImmunity>,
        ),
        With<Player>,
    >,
    mut hit_events: MessageWriter<CombatHitEvent>,
) {
    let active_era = world_era.active;
    for (player_entity, mut body, mut percent, maybe_rider, invuln, stun_immunity) in &mut players {
        if invuln.is_some_and(Invulnerable::is_active) {
            continue;
        }
        let mounted = maybe_rider.is_some_and(|r| r.mounted);
        for (spike, era) in &spikes {
            if !era.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era) {
                continue;
            }
            if spike.overlaps(body.position, body.half_extents) {
                percent.0 += spike.damage;
                let kb_vec = if mounted {
                    // Spikes hurt & jolt the snowmobile upward while keeping forward flow playable!
                    Vec2::new((body.velocity.x * 0.65).max(165.0), spike.knockback_vy + 25.0)
                } else {
                    Vec2::new(-body.facing * 135.0, spike.knockback_vy)
                };
                body.velocity = kb_vec;
                body.ground_speed = kb_vec.x;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
                body.coyote_timer = 0.0;

                if stun_immunity.is_some_and(StunImmunity::is_active) {
                    commands.entity(player_entity).insert((
                        Invulnerable::new(1.1),
                        Hitstop::from_frames(3),
                    ));
                } else {
                    commands.entity(player_entity).insert((
                        Invulnerable::new(1.1),
                        Hitstun::new(if mounted { 0.14 } else { 0.22 }),
                        Hitstop::from_frames(3),
                    ));
                }

                hit_events.write(CombatHitEvent {
                    attacker: player_entity,
                    target: player_entity,
                    hit_pos: body.position - Vec2::new(0.0, body.half_extents.y * 0.5),
                    damage: spike.damage,
                    target_percent_after: percent.0,
                    knockback_mag: kb_vec.length(),
                    knockback_vec: kb_vec,
                    hitstop_frames: 3,
                    is_charged: false,
                });
                break;
            }
        }
    }
}

/// Where an active lockdown's gates stand, for [`contain_lockdown_arena_fighters`].
#[derive(Debug, Clone, Copy)]
struct ArenaSeal {
    encounter: Entity,
    left_gate: SolidRect,
    right_gate: Option<SolidRect>,
    /// Right edge of the encounter zone: how far the arena runs when no right gate closes it.
    zone_max_x: f32,
}

impl ArenaSeal {
    fn of(encounter: Entity, enc: &LockdownEncounter) -> Self {
        Self {
            encounter,
            left_gate: enc.left_gate_rect(),
            right_gate: enc.right_gate_rect(),
            zone_max_x: enc.max_x,
        }
    }

    /// Whether a fighter centred at `pos` stands in the arena: between the gates' inner faces
    /// and within their height.
    fn holds(&self, pos: Vec2) -> bool {
        let inner_left = self.left_gate.max().x;
        let inner_right = self.right_gate.map_or(self.zone_max_x, |g| g.min().x);
        pos.x > inner_left
            && pos.x < inner_right
            && pos.y >= self.left_gate.min().y
            && pos.y <= self.left_gate.max().y
    }
}

fn overlaps_rect(body: &KinematicBody, rect: &SolidRect) -> bool {
    let d = (body.position - rect.center).abs();
    let reach = body.half_extents + rect.half_extents;
    d.x < reach.x - 0.01 && d.y < reach.y - 0.01
}

/// Keeps fighters sealed into an active lockdown between its gates, and everyone else out of
/// them. Runs straight after the physics step, so whatever moved a body this tick (a knock or a
/// jump over a gate, a blink, a throw out of a grab, a launch too fast for the collider), a
/// sealed fighter never ends it on the far side of a gate.
///
/// - A sealed fighter past a gate's inner face is put back on it and loses the velocity that
///   carried it out. An enemy still flying into the gate at [`LOCKDOWN_SLAM_KO_SPEED`] slammed
///   into it, and gets the wall-slam KO.
/// - Any other fighter found standing in the arena (an enemy that respawned there, say) is
///   sealed in from then on.
/// - Anyone else in a gate's footprint (an enemy that was beside the gate when it closed) is put
///   back outside. Nobody is ever moved into an arena.
/// - Only `x` is constrained, so ring-outs off the top or down a pit still count.
#[allow(clippy::type_complexity)]
fn contain_lockdown_arena_fighters(
    mut commands: Commands,
    encounters: Query<(Entity, &LockdownEncounter)>,
    mut fighters: Query<
        (
            Entity,
            &mut KinematicBody,
            Option<&mut Transform>,
            Option<&LockdownSealed>,
            Option<&Hitstun>,
            Has<Player>,
            Has<Grabbed>,
        ),
        Or<(With<Player>, With<EnemyFighter>)>,
    >,
    mut wall_slam_events: MessageWriter<WallSlamKillEvent>,
) {
    const EPS: f32 = 0.01;
    let seals: Vec<ArenaSeal> = encounters
        .iter()
        .filter(|(_, enc)| enc.phase == EncounterPhase::Active)
        .map(|(e, enc)| ArenaSeal::of(e, enc))
        .collect();

    for (entity, mut body, transform, sealed, hitstun, is_player, grabbed) in &mut fighters {
        let mut seal =
            sealed.and_then(|s| seals.iter().find(|a| a.encounter == s.encounter).copied());
        if sealed.is_some() && seal.is_none() {
            // That lockdown has cleared (or was reset by a retry).
            commands.entity(entity).remove::<LockdownSealed>();
        }
        // A held enemy goes where Levy holds it (he is sealed himself); the throw or escape that
        // frees it is caught here the next tick. A body inside a Rift Gate is out of play.
        if grabbed || body.rift_transit.is_some() {
            continue;
        }
        if seal.is_none()
            && let Some(found) = seals.iter().find(|a| a.holds(body.position))
        {
            commands.entity(entity).insert(LockdownSealed {
                encounter: found.encounter,
            });
            seal = Some(*found);
        }

        let start_x = body.position.x;
        let hx = body.half_extents.x;
        if let Some(seal) = seal {
            let faces = [
                Some((-1_i8, seal.left_gate.max().x)),
                seal.right_gate.map(|right| (1_i8, right.min().x)),
            ];
            for (dir, face) in faces.into_iter().flatten() {
                let side = f32::from(dir);
                let limit = face - side * hx;
                if (body.position.x - limit) * side <= EPS {
                    continue;
                }
                let slammed = !is_player
                    && hitstun.is_some_and(Hitstun::is_active)
                    && body.velocity.x * side >= LOCKDOWN_SLAM_KO_SPEED;
                if slammed {
                    wall_slam_events.write(WallSlamKillEvent {
                        entity,
                        pos: Vec2::new(face, body.position.y),
                        wall_dir: dir,
                    });
                }
                body.position.x = limit;
                if body.velocity.x * side > 0.0 {
                    body.velocity.x = 0.0;
                }
                if body.ground_speed * side > 0.0 {
                    body.ground_speed = 0.0;
                }
            }
        } else {
            for arena in &seals {
                if overlaps_rect(&body, &arena.left_gate) {
                    body.position.x = arena.left_gate.min().x - hx;
                    body.velocity.x = body.velocity.x.min(0.0);
                    body.ground_speed = body.ground_speed.min(0.0);
                }
                if let Some(right) = arena.right_gate
                    && overlaps_rect(&body, &right)
                {
                    body.position.x = right.max().x + hx;
                    body.velocity.x = body.velocity.x.max(0.0);
                    body.ground_speed = body.ground_speed.max(0.0);
                }
            }
        }

        if body.position.x != start_x
            && let Some(mut tf) = transform
        {
            tf.translation.x = body.position.x;
        }
    }
}

/// Instant Smash KO blast when a regular enemy is slammed at high launch velocity into an
/// active Lockdown Gate energy laser wall! Bosses bounce cleanly instead of dying early.
fn handle_lockdown_wall_slam_kos(
    mut commands: Commands,
    mut slam_events: MessageReader<WallSlamKillEvent>,
    enemies: Query<(&EnemyFighter, &DamagePercent, Option<&BossState>)>,
    mut score: ResMut<ArenaScore>,
    mut ko_events: MessageWriter<BlastZoneKoEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let mut despawned: HashSet<Entity> = HashSet::new();
    for ev in slam_events.read() {
        if despawned.contains(&ev.entity) {
            continue;
        }
        let Ok((fighter, percent, maybe_boss)) = enemies.get(ev.entity) else {
            continue;
        };
        if maybe_boss.is_some() || fighter.archetype.is_boss() {
            continue;
        }
        despawned.insert(ev.entity);
        score.ko_count += 1;

        let edge = if ev.wall_dir < 0 {
            BlastEdge::Left
        } else {
            BlastEdge::Right
        };
        ko_events.write(BlastZoneKoEvent {
            is_player: false,
            archetype: Some(fighter.archetype),
            ko_pos: ev.pos,
            edge,
            final_percent: percent.0,
        });
        vis_events.write(CombatVisualEvent::KillSpark {
            pos: ev.pos,
            knockback_dir: Vec2::new(ev.wall_dir as f32, 0.2).normalize(),
        });
        vis_events.write(CombatVisualEvent::ShockwaveRing {
            pos: ev.pos,
            max_radius: 78.0,
            color_rgb: [5.8, 1.35, 0.55],
        });

        if fighter.respawns {
            commands.spawn((
                Name::new("PendingEnemyRespawn"),
                PendingEnemyRespawn {
                    archetype: fighter.archetype,
                    home_pos: fighter.home_pos,
                    timer: Timer::from_seconds(ENEMY_KO_RESPAWN_SECS, TimerMode::Once),
                },
            ));
        }

        commands.entity(ev.entity).despawn();
    }
}

/// Checks if any [`EnemyFighter`] has been knocked outside a [`BlastZone`] or off a chasm pit,
/// triggering a Smash KO event, score increment, and optional 3-second respawn.
#[allow(clippy::type_complexity)]
fn check_blast_zone_kos(
    mut commands: Commands,
    blast_zones: Query<&BlastZone>,
    enc_status: Res<EncounterStatus>,
    enemies: Query<(
        Entity,
        &EnemyFighter,
        &KinematicBody,
        &DamagePercent,
        Option<&LaunchTrail>,
        Option<&Hitstun>,
    )>,
    mut score: ResMut<ArenaScore>,
    mut ko_events: MessageWriter<BlastZoneKoEvent>,
) {
    let maybe_zone = blast_zones.iter().next();
    let open_stage = enc_status.camera_lock_center.is_none();

    for (entity, fighter, body, percent, trail, hitstun) in &enemies {
        let screen_ko = trail
            .filter(|_| open_stage && hitstun.is_some_and(Hitstun::is_active))
            .and_then(|t| screen_ko_edge(t.origin, body.position, 1.0));
        let ko_edge = if let Some(zone) = maybe_zone
            && zone.contains(fighter.home_pos)
        {
            if body.position.y + body.half_extents.y >= zone.max.y {
                Some(BlastEdge::Top)
            } else if !zone.contains(body.position) {
                Some(zone.crossed_edge(body.position))
            } else {
                None
            }
        } else if body.position.y < -150.0 {
            Some(BlastEdge::Bottom)
        } else if body.position.y > 560.0 {
            Some(BlastEdge::Top)
        } else if body.position.x < -380.0 {
            Some(BlastEdge::Left)
        } else {
            None
        };

        if let Some(edge) = ko_edge.or(screen_ko) {
            score.ko_count += 1;

            ko_events.write(BlastZoneKoEvent {
                is_player: false,
                archetype: Some(fighter.archetype),
                ko_pos: body.position,
                edge,
                final_percent: percent.0,
            });

            if fighter.respawns {
                commands.spawn((
                    Name::new("PendingEnemyRespawn"),
                    PendingEnemyRespawn {
                        archetype: fighter.archetype,
                        home_pos: fighter.home_pos,
                        timer: Timer::from_seconds(ENEMY_KO_RESPAWN_SECS, TimerMode::Once),
                    },
                ));
            }

            commands.entity(entity).despawn();
        }
    }
}

/// An enemy held in hitstun for [`STUNLOCK_BREAK_SECS`] breaks free: it drops its hitstun,
/// ignores hitstun for [`STUNLOCK_BREAK_ARMOR_SECS`] and its shockwave pushes Levy back.
/// Bosses, grabbed enemies and BREAKER ART victims are left alone.
#[allow(clippy::type_complexity)]
fn break_enemy_stunlocks(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    supers: Query<&BreakerArtState>,
    mut enemies: Query<
        (Entity, &mut StunChain, &KinematicBody, Option<&Hitstun>),
        (Without<BossState>, Without<Grabbed>, Without<Player>),
    >,
    mut players: Query<&mut KinematicBody, (With<Player>, Without<EnemyFighter>)>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    let super_active = supers.iter().any(|s| s.active);
    for (entity, mut chain, body, hitstun) in &mut enemies {
        let in_hitstun = hitstun.is_some_and(Hitstun::is_active);
        if super_active || !chain.tick(in_hitstun, dt) {
            continue;
        }
        commands
            .entity(entity)
            .remove::<Hitstun>()
            .remove::<LaunchTumble>()
            .remove::<LaunchTrail>()
            .insert(StunImmunity::new(STUNLOCK_BREAK_ARMOR_SECS));
        vis_events.write(CombatVisualEvent::ShockwaveRing {
            pos: body.position,
            max_radius: STUNLOCK_BREAK_PUSH_RADIUS,
            color_rgb: [1.0, 0.92, 0.62],
        });
        for mut player in &mut players {
            let away = player.position - body.position;
            if away.length_squared() > STUNLOCK_BREAK_PUSH_RADIUS * STUNLOCK_BREAK_PUSH_RADIUS {
                continue;
            }
            let dir = if away.x.abs() < 1.0 { -body.facing } else { away.x.signum() };
            player.velocity = Vec2::new(dir * 300.0, 170.0);
            player.ground_speed = player.velocity.x;
            player.state = MovementState::Airborne;
            player.on_one_way = false;
        }
    }
}

fn tick_pending_enemy_respawns(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut pending: Query<(Entity, &mut PendingEnemyRespawn)>,
) {
    let dt = Duration::from_secs_f32(fixed_time.delta_secs());
    for (entity, mut respawn) in &mut pending {
        respawn.timer.tick(dt);
        if respawn.timer.is_finished() {
            spawn_enemy_fighter(&mut commands, respawn.archetype, respawn.home_pos, true);
            commands.entity(entity).despawn();
        }
    }
}
