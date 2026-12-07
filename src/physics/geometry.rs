//! Pure 2D collision geometry primitives and deterministic sensor queries.
//!
//! Completely decoupled from rendering (`MinimalPlugins`-safe).

use bevy::prelude::*;

/// Maximum terrain slope angle (`45°`) that the player snaps to naturally while grounded.
pub const MAX_WALKABLE_SLOPE_COS: f32 = std::f32::consts::FRAC_1_SQRT_2; // cos(45°) ≈ 0.7071

/// Axis-aligned solid block (floors, walls, ceilings, solid platforms).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SolidRect {
    pub center: Vec2,
    pub half_extents: Vec2,
}

/// Marker identifying a low-friction Mirror-Ice solid deck or cryo slope (`Stage 2: Cryo Conduit`),
/// granting silky Smash momentum slides, faster sprint ceilings, and accelerated downhill slopes!
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IceSurface;

/// Marker attached to energy Lockdown Gate barriers (`LockdownGate`) so high-speed Smash wall
/// slams into laser walls trigger an explosive instant KO instead of a normal wall-bounce!
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockdownBarrier;

/// Marker identifying an overhead solid ceiling slab (e.g. Stage 4 inverted-gravity chambers and
/// The Architect's celestial ceiling) so decorative downward support pillars are never spawned
/// slicing vertically through the playable arena below.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CeilingSlab;

impl SolidRect {
    pub fn new(center: Vec2, size: Vec2) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
        }
    }

    pub fn from_min_max(min: Vec2, max: Vec2) -> Self {
        Self {
            center: (min + max) * 0.5,
            half_extents: (max - min) * 0.5,
        }
    }

    pub fn min(&self) -> Vec2 {
        self.center - self.half_extents
    }

    pub fn max(&self) -> Vec2 {
        self.center + self.half_extents
    }
}

/// Angled walkable terrain slope segment (`start.x < end.x`) for Sonic momentum & alignment.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SlopeSegment {
    pub start: Vec2,
    pub end: Vec2,
}

impl SlopeSegment {
    /// Creates a slope segment ordered left-to-right (`start.x <= end.x`).
    pub fn new(a: Vec2, b: Vec2) -> Self {
        if a.x <= b.x {
            Self { start: a, end: b }
        } else {
            Self { start: b, end: a }
        }
    }

    /// Unit surface normal pointing upward (`normal.y > 0`).
    pub fn normal(&self) -> Vec2 {
        let d = self.end - self.start;
        let len = d.length();
        if len <= 1e-5 {
            return Vec2::Y;
        }
        let n = Vec2::new(-d.y / len, d.x / len);
        if n.y >= 0.0 { n } else { -n }
    }

    /// Slope inclination angle `theta` in radians (`> 0` uphill right, `< 0` downhill right).
    pub fn angle_rad(&self) -> f32 {
        let d = self.end - self.start;
        d.y.atan2(d.x)
    }

    /// Evaluates surface Y at `x` if `x` lies within the segment's horizontal span.
    pub fn sample_y(&self, x: f32) -> Option<f32> {
        let dx = self.end.x - self.start.x;
        if dx.abs() <= 1e-5 || x < self.start.x - 0.5 || x > self.end.x + 0.5 {
            return None;
        }
        let t = ((x - self.start.x) / dx).clamp(0.0, 1.0);
        Some(self.start.y + (self.end.y - self.start.y) * t)
    }
}

/// Smash-style one-way drop-through platform solid only from above.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct OneWayPlatform {
    pub center: Vec2,
    pub half_width: f32,
    pub thickness: f32,
}

impl OneWayPlatform {
    pub fn new(center: Vec2, width: f32, thickness: f32) -> Self {
        Self {
            center,
            half_width: width * 0.5,
            thickness,
        }
    }

    pub fn top_y(&self) -> f32 {
        self.center.y + self.thickness * 0.5
    }

    pub fn min_x(&self) -> f32 {
        self.center.x - self.half_width
    }

    pub fn max_x(&self) -> f32 {
        self.center.x + self.half_width
    }
}

/// Lifecycle state of a Stage 2 Collapsing Ice Ledge ([`CollapsingPlatform`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CollapsingPlatformState {
    Intact,
    /// Visibly cracking & shaking; shatters when `remaining <= 0.0`.
    Cracking { remaining: f32 },
    /// Shattered & non-solid; reforms cleanly when `respawn_remaining <= 0.0`.
    Broken { respawn_remaining: f32 },
}

/// Stage 2 (*The Cryo Conduit*) Collapsing Ice Ledge paired with a [`OneWayPlatform`].
/// Shatters `0.85s` after Levy or an enemy stands on it, then reforms `3.0s` later!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CollapsingPlatform {
    pub break_delay: f32,
    pub reform_delay: f32,
    pub state: CollapsingPlatformState,
    pub base_center: Vec2,
}

impl CollapsingPlatform {
    pub fn new(base_center: Vec2) -> Self {
        Self {
            break_delay: 0.85,
            reform_delay: 3.0,
            state: CollapsingPlatformState::Intact,
            base_center,
        }
    }

    pub fn is_solid(&self) -> bool {
        !matches!(self.state, CollapsingPlatformState::Broken { .. })
    }

    pub fn is_cracking(&self) -> bool {
        matches!(self.state, CollapsingPlatformState::Cracking { .. })
    }

    pub fn crack_progress(&self) -> f32 {
        match self.state {
            CollapsingPlatformState::Intact => 0.0,
            CollapsingPlatformState::Cracking { remaining } => {
                (1.0 - (remaining / self.break_delay.max(0.01))).clamp(0.0, 1.0)
            }
            CollapsingPlatformState::Broken { .. } => 1.0,
        }
    }

    pub fn reset(&mut self) {
        self.state = CollapsingPlatformState::Intact;
    }
}

/// Lifecycle phase of a Stage 3 (*Orbital Spire*) Mute-City-style Sky-Shuttle arena flyby.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransitHazardPhase {
    Idle { remaining: f32 },
    /// Flashing amber lane warning across `[min_x, max_x]` (`1.2s`).
    Telegraph { remaining: f32 },
    /// High-speed drone/shuttle streaking horizontally across mid-stage (`shuttle_x` center).
    Sweeping { shuttle_x: f32 },
}

/// Stage 3 (*Orbital Spire*) telegraphed horizontal Sky-Shuttle / Hazard Flyby (`Mute City` feel).
/// Usable as a brief high-speed moving roof from above, or a deadly knockback hazard from the sides!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ArenaTransitHazard {
    pub min_x: f32,
    pub max_x: f32,
    pub lane_y: f32,
    pub shuttle_half_size: Vec2,
    pub speed: f32,
    pub dir: f32,
    pub idle_secs: f32,
    pub telegraph_secs: f32,
    pub phase: TransitHazardPhase,
    pub last_delta_x: f32,
}

impl ArenaTransitHazard {
    pub fn new(min_x: f32, max_x: f32, lane_y: f32, speed: f32, initial_delay: f32) -> Self {
        Self {
            min_x,
            max_x,
            lane_y,
            shuttle_half_size: Vec2::new(44.0, 10.0),
            speed: speed.max(120.0),
            dir: -1.0,
            idle_secs: 4.0,
            telegraph_secs: 1.2,
            phase: TransitHazardPhase::Idle {
                remaining: initial_delay.max(0.1),
            },
            last_delta_x: 0.0,
        }
    }

    pub fn is_telegraphing(&self) -> bool {
        matches!(self.phase, TransitHazardPhase::Telegraph { .. })
    }

    pub fn is_sweeping(&self) -> bool {
        matches!(self.phase, TransitHazardPhase::Sweeping { .. })
    }

    pub fn shuttle_x(&self) -> Option<f32> {
        match self.phase {
            TransitHazardPhase::Sweeping { shuttle_x } => Some(shuttle_x),
            _ => None,
        }
    }

    pub fn roof_top_y(&self) -> f32 {
        self.lane_y + self.shuttle_half_size.y
    }

    pub fn reset(&mut self) {
        self.dir = -1.0;
        self.last_delta_x = 0.0;
        self.phase = TransitHazardPhase::Idle {
            remaining: self.idle_secs * 0.5,
        };
    }
}

/// Phase-cycling state of a Stage 4 Architect shifting boss platform ([`DynamicBossPlatform`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DynamicPlatformPhase {
    Solid,
    /// `0.75s` flickering wireframe telegraph warning before the platform phases out.
    TelegraphDespawn { remaining: f32 },
    /// Temporarily phased out (`non-solid`) before rematerializing.
    PhasedOut { remaining: f32 },
}

/// Stage 4 (*Architect's Throne*) dynamic shifting boss arena platform paired with a [`OneWayPlatform`].
/// Smoothly glides into distinct Phase 1 / Phase 2 / Phase 3 formations and cycles with a `0.75s`
/// flickering wireframe telegraph before phasing out so Levy is never unfairly dropped!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DynamicBossPlatform {
    pub slot: u8,
    pub pos_phase1: Vec2,
    pub pos_phase2: Vec2,
    pub pos_phase3: Vec2,
    pub glide_speed: f32,
    pub cycle_timer: f32,
    pub solid_secs: f32,
    pub telegraph_secs: f32,
    pub phased_out_secs: f32,
    pub state: DynamicPlatformPhase,
    pub active_boss_phase: u8,
    pub drift_phase: f32,
    pub last_delta: Vec2,
}

impl DynamicBossPlatform {
    pub fn new(slot: u8, pos_phase1: Vec2, pos_phase2: Vec2, pos_phase3: Vec2) -> Self {
        // Stagger cycle_timer per slot so at least 2-3 platforms always remain solid!
        let stagger = (slot as f32) * 2.4;
        Self {
            slot,
            pos_phase1,
            pos_phase2,
            pos_phase3,
            glide_speed: 155.0,
            cycle_timer: (6.4 - stagger).max(1.8),
            solid_secs: 6.4,
            telegraph_secs: 0.75,
            phased_out_secs: 2.2,
            state: DynamicPlatformPhase::Solid,
            active_boss_phase: 1,
            drift_phase: (slot as f32) * 1.57,
            last_delta: Vec2::ZERO,
        }
    }

    pub fn target_for_phase(&self, phase: u8) -> Vec2 {
        match phase {
            1 => self.pos_phase1,
            2 => self.pos_phase2,
            _ => self.pos_phase3,
        }
    }

    pub fn is_solid(&self) -> bool {
        !matches!(self.state, DynamicPlatformPhase::PhasedOut { .. })
    }

    pub fn is_telegraphing_despawn(&self) -> bool {
        matches!(self.state, DynamicPlatformPhase::TelegraphDespawn { .. })
    }

    pub fn reset(&mut self) {
        let stagger = (self.slot as f32) * 2.4;
        self.active_boss_phase = 1;
        self.state = DynamicPlatformPhase::Solid;
        self.cycle_timer = (self.solid_secs - stagger).max(1.8);
        self.drift_phase = (self.slot as f32) * 1.57;
        self.last_delta = Vec2::ZERO;
    }
}

/// Sonic-style speed booster pad that accelerates grounded/passing players cleanly into loops.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BoostPad {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub direction: Vec2,
    pub target_speed: f32,
}

impl BoostPad {
    pub fn new(center: Vec2, size: Vec2, direction: Vec2, target_speed: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            direction: direction.normalize_or(Vec2::X),
            target_speed,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Deterministic Mega Man oscillating moving platform driving an attached [`OneWayPlatform`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MovingPlatform {
    /// Starting center position (`t = 0`).
    pub origin: Vec2,
    /// Total end-to-end travel offset (`origin` <-> `origin + travel`).
    pub travel: Vec2,
    /// Oscillation angular frequency (`rad/s`).
    pub speed: f32,
    /// Current oscillation phase (`rad`).
    pub phase: f32,
    /// Displacement applied during the most recent `FixedUpdate` tick (used to carry grounded riders).
    pub last_delta: Vec2,
}

impl MovingPlatform {
    pub fn new(origin: Vec2, travel: Vec2, speed: f32) -> Self {
        Self {
            origin,
            travel,
            speed,
            phase: 0.0,
            last_delta: Vec2::ZERO,
        }
    }

    /// Evaluates the platform center at its current `phase`.
    pub fn current_center(&self) -> Vec2 {
        let frac = 0.5 - 0.5 * self.phase.cos();
        self.origin + self.travel * frac
    }
}

/// Non-instant-death spike hazard dealing small damage, Smash knockback, and brief i-frames.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SpikeHazard {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub damage: f32,
    pub knockback_vy: f32,
}

impl SpikeHazard {
    pub fn new(center: Vec2, size: Vec2) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            damage: 8.0,
            knockback_vy: 330.0,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x * 0.85
            && dy <= self.half_extents.y + body_half.y * 0.9
    }
}

/// Pneumatic Foundry Spring Launcher that catapults fighters high into upper routes or aerial combos!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct JumpPad {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub launch_vy: f32,
}

impl JumpPad {
    pub fn new(center: Vec2, size: Vec2, launch_vy: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            launch_vy: launch_vy.max(460.0),
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Interactive glowing Foundry Checkpoint Pylon (ignites cyan on touch, saves respawn, heals -25%).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CheckpointBeacon {
    pub id: u32,
    pub pos: Vec2,
    pub activated: bool,
    /// When `true` (Stage 2 Snowmobile staging checkpoint), respawning at this checkpoint
    /// places Levy already mounted on the 2085 Snowmobile so he can never be stranded on foot!
    pub snowmobile_checkpoint: bool,
}

impl CheckpointBeacon {
    pub fn new(id: u32, pos: Vec2) -> Self {
        Self {
            id,
            pos,
            activated: false,
            snowmobile_checkpoint: false,
        }
    }

    pub fn new_snowmobile(id: u32, pos: Vec2) -> Self {
        Self {
            id,
            pos,
            activated: false,
            snowmobile_checkpoint: true,
        }
    }
}

/// Stage 2 (*Alpine Snowmobile Run*) staging pad entity; touching or pressing interact mounts Levy!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SnowmobileSpawn {
    pub pos: Vec2,
    pub half_extents: Vec2,
    pub mounted: bool,
}

impl SnowmobileSpawn {
    pub fn new(pos: Vec2) -> Self {
        Self {
            pos,
            half_extents: Vec2::new(34.0, 26.0),
            mounted: false,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.pos.x).abs();
        let dy = (body_center.y - (self.pos.y + self.half_extents.y * 0.5)).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }

    pub fn reset(&mut self) {
        self.mounted = false;
    }
}

/// Stage 2 cliff-kicker dismount trigger that vaults Levy heroically back onto foot while the
/// unmanned snowmobile rockets forward and explodes through an ice barricade!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SnowmobileDismountZone {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub eject_velocity: Vec2,
    pub triggered: bool,
}

impl SnowmobileDismountZone {
    pub fn new(center: Vec2, size: Vec2, eject_velocity: Vec2) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            eject_velocity,
            triggered: false,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }

    pub fn reset(&mut self) {
        self.triggered = false;
    }
}

/// Unmanned 2085 Snowmobile rocketing forward after Levy vaults off at [`SnowmobileDismountZone`],
/// exploding dramatically through any [`BreakableWall`] ice barricade in its path!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RunawaySnowmobile {
    pub pos: Vec2,
    pub velocity: Vec2,
    pub lifetime: f32,
}

/// Kind of stage collectible pickup scattered along sightlines, combat lanes, and secret vaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CollectibleKind {
    /// Floating Foundry Energy Core (jump sightline breadcrumb, -5% Smash heal + score).
    EnergyCore,
    /// Hidden Golden Data Relic (3 hidden per stage — unlocks S-Rank!).
    SecretRelic,
    /// Emerald Nano-Repair Canister (-40% Smash damage heal!).
    HealCanister,
}

/// Collectible world pickup entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CollectibleItem {
    pub kind: CollectibleKind,
    pub pos: Vec2,
    pub bob_phase: f32,
    /// When `true` on a [`CollectibleKind::HealCanister`] (final pre-boss staging canister),
    /// restores Levy all the way to `0%`; mid-stage canisters restore `-40%` (clamped at `0%`).
    pub full_reset: bool,
}

impl CollectibleItem {
    pub fn new(kind: CollectibleKind, pos: Vec2) -> Self {
        Self {
            kind,
            pos,
            bob_phase: (pos.x * 0.03 + pos.y * 0.02).rem_euclid(std::f32::consts::TAU),
            full_reset: false,
        }
    }

    /// Creates a final pre-boss full-repair canister that wipes Levy's damage cleanly to `0%`.
    pub fn pre_boss_full_heal(pos: Vec2) -> Self {
        Self {
            kind: CollectibleKind::HealCanister,
            pos,
            bob_phase: (pos.x * 0.03 + pos.y * 0.02).rem_euclid(std::f32::consts::TAU),
            full_reset: true,
        }
    }

    pub fn pickup_radius(&self) -> f32 {
        match self.kind {
            CollectibleKind::EnergyCore => 16.0,
            CollectibleKind::SecretRelic => 20.0,
            CollectibleKind::HealCanister => 18.0,
        }
    }
}

/// Cracked destructible Foundry bulkhead blocking secret vaults & speedrun shortcuts (`SolidRect` + `Hurtbox`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BreakableWall {
    pub hp: f32,
    pub max_hp: f32,
    pub center: Vec2,
    pub size: Vec2,
}

impl BreakableWall {
    pub fn new(center: Vec2, size: Vec2, max_hp: f32) -> Self {
        Self {
            hp: max_hp.max(10.0),
            max_hp: max_hp.max(10.0),
            center,
            size,
        }
    }

    pub fn hp_ratio(&self) -> f32 {
        (self.hp / self.max_hp.max(1.0)).clamp(0.0, 1.0)
    }
}

/// Lifecycle phase of a rhythmic [`TimedHazardBeam`] magma/plasma vent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HazardBeamPhase {
    Off,
    Telegraph,
    Active,
}

/// Rhythmic Mega Man X magma/laser Foundry vent cycling cleanly: `Off -> Telegraph -> Active`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TimedHazardBeam {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub off_secs: f32,
    pub telegraph_secs: f32,
    pub active_secs: f32,
    pub timer: f32,
    pub damage: f32,
}

impl TimedHazardBeam {
    pub fn new(center: Vec2, size: Vec2, phase_offset: f32) -> Self {
        let off_secs = 1.65;
        let telegraph_secs = 0.60;
        let active_secs = 1.15;
        let total = off_secs + telegraph_secs + active_secs;
        Self {
            center,
            half_extents: size * 0.5,
            off_secs,
            telegraph_secs,
            active_secs,
            timer: phase_offset.rem_euclid(total),
            damage: 11.0,
        }
    }

    pub fn cycle_secs(&self) -> f32 {
        self.off_secs + self.telegraph_secs + self.active_secs
    }

    pub fn phase(&self) -> HazardBeamPhase {
        let t = self.timer.rem_euclid(self.cycle_secs());
        if t < self.off_secs {
            HazardBeamPhase::Off
        } else if t < self.off_secs + self.telegraph_secs {
            HazardBeamPhase::Telegraph
        } else {
            HazardBeamPhase::Active
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x * 0.8 && dy <= self.half_extents.y + body_half.y * 0.85
    }
}

/// Lifecycle phase of a Stage 3 (*The Orbital Spire*) live platform [`LightningStrikeHazard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightningStrikePhase {
    Idle,
    /// `0.65s` crackling electric-violet/white vertical sightline + ground scorch spark ring.
    Telegraph,
    /// `0.18s` active high-voltage sky-to-platform bolt damaging BOTH Levy and enemies!
    Striking,
}

/// Stage 3 (*The Orbital Spire*) live storm lightning bolt hitting walkable outdoor platforms.
/// Supports both cyclic storm cadence and proximity-triggered strike zones, dealing heavy `%`
/// damage + upward Smash knockback to both Levy AND any enemies knocked into the column!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LightningStrikeHazard {
    /// Bottom contact point on the walkable platform surface (`x`, `floor_y`).
    pub strike_pos: Vec2,
    pub column_half_width: f32,
    pub column_height: f32,
    pub idle_secs: f32,
    pub telegraph_secs: f32,
    pub active_secs: f32,
    pub timer: f32,
    pub initial_phase_offset: f32,
    /// When `true`, rests in `Idle` until Levy enters `trigger_radius` horizontally, then fires!
    pub zone_triggered: bool,
    pub trigger_radius: f32,
    pub armed: bool,
    pub damage: f32,
    pub knockback_vy: f32,
    /// Monotonically increments each time a bolt discharges (prevents double-hitting per bolt).
    pub strike_seq: u32,
}

impl LightningStrikeHazard {
    pub fn new(
        strike_pos: Vec2,
        phase_offset: f32,
        idle_secs: f32,
        zone_triggered: bool,
    ) -> Self {
        let idle = idle_secs.max(1.2);
        let telegraph_secs = 0.65;
        let active_secs = 0.18;
        let total = idle + telegraph_secs + active_secs;
        let timer = if zone_triggered {
            0.0
        } else {
            phase_offset.rem_euclid(total)
        };
        Self {
            strike_pos,
            column_half_width: 22.0,
            column_height: 270.0,
            idle_secs: idle,
            telegraph_secs,
            active_secs,
            timer,
            initial_phase_offset: phase_offset,
            zone_triggered,
            trigger_radius: 280.0,
            armed: !zone_triggered,
            damage: 16.0,
            knockback_vy: 410.0,
            strike_seq: 0,
        }
    }

    pub fn cycle_secs(&self) -> f32 {
        self.idle_secs + self.telegraph_secs + self.active_secs
    }

    pub fn phase(&self) -> LightningStrikePhase {
        if self.zone_triggered && !self.armed {
            return LightningStrikePhase::Idle;
        }
        let t = self.timer.rem_euclid(self.cycle_secs());
        if t < self.idle_secs {
            LightningStrikePhase::Idle
        } else if t < self.idle_secs + self.telegraph_secs {
            LightningStrikePhase::Telegraph
        } else {
            LightningStrikePhase::Striking
        }
    }

    pub fn telegraph_progress(&self) -> f32 {
        if self.phase() != LightningStrikePhase::Telegraph {
            return 0.0;
        }
        let t = self.timer.rem_euclid(self.cycle_secs()) - self.idle_secs;
        (t / self.telegraph_secs.max(0.01)).clamp(0.0, 1.0)
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let col_center_y = self.strike_pos.y + self.column_height * 0.5;
        let dx = (body_center.x - self.strike_pos.x).abs();
        let dy = (body_center.y - col_center_y).abs();
        dx <= self.column_half_width + body_half.x * 0.85
            && dy <= self.column_height * 0.5 + body_half.y * 0.85
    }

    pub fn reset(&mut self) {
        self.armed = !self.zone_triggered;
        self.timer = if self.zone_triggered {
            0.0
        } else {
            self.initial_phase_offset.rem_euclid(self.cycle_secs())
        };
        self.strike_seq = 0;
    }
}

/// Lifecycle phase of a cyclic [`WindZone`] storm updraft / crosswind volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindZonePhase {
    Off,
    Telegraph,
    Active,
}

/// Stage 3 (*The Orbital Spire*) directional wind volume applying deterministic 60 Hz updrafts
/// or crosswinds with optional cyclic on/off + `0.5s` visual wind-streak telegraph.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct WindZone {
    pub center: Vec2,
    pub half_extents: Vec2,
    /// Unit force direction (`(0, 1)` = updraft, `(+-1, 0)` = crosswind).
    pub direction: Vec2,
    /// Acceleration magnitude (`px/s^2`).
    pub force: f32,
    /// Duration (`s`) wind blows at full strength (`<= 0` means continuous).
    pub on_secs: f32,
    /// Duration (`s`) wind rests (`<= 0` means always active!).
    pub off_secs: f32,
    /// Visual wind-streak telegraph window (`s`) right before becoming Active.
    pub telegraph_secs: f32,
    pub timer: f32,
}

impl WindZone {
    pub fn new(
        center: Vec2,
        size: Vec2,
        direction: Vec2,
        force: f32,
        on_secs: f32,
        off_secs: f32,
        phase_offset: f32,
    ) -> Self {
        let dir = direction.normalize_or(Vec2::Y);
        let on = on_secs.max(0.5);
        let off = off_secs.max(0.0);
        let tele = if off > 0.0 { 0.5_f32.min(off) } else { 0.0 };
        let total = on + off;
        let timer = if total > 0.0 {
            phase_offset.rem_euclid(total)
        } else {
            0.0
        };
        Self {
            center,
            half_extents: size * 0.5,
            direction: dir,
            force: force.max(100.0),
            on_secs: on,
            off_secs: off,
            telegraph_secs: tele,
            timer,
        }
    }

    pub fn cycle_secs(&self) -> f32 {
        self.on_secs + self.off_secs
    }

    pub fn phase(&self) -> WindZonePhase {
        if self.off_secs <= 0.001 {
            return WindZonePhase::Active;
        }
        let t = self.timer.rem_euclid(self.cycle_secs());
        if t < self.on_secs {
            WindZonePhase::Active
        } else if t >= self.cycle_secs() - self.telegraph_secs {
            WindZonePhase::Telegraph
        } else {
            WindZonePhase::Off
        }
    }

    pub fn is_active(&self) -> bool {
        self.phase() == WindZonePhase::Active
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Stage 3 (*The Orbital Spire*) extended electrified floor strip accelerating Levy to `1.45x`
/// base sprint speed (`~783 px/s`) with electric-violet sparks for massive open-air sky jumps!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MagRail {
    pub center: Vec2,
    pub half_extents: Vec2,
    /// Horizontal acceleration direction (`+1.0` right, `-1.0` left).
    pub direction_x: f32,
    /// High-velocity target speed (`px/s`, default `1.45 * sprint_max_speed`).
    pub target_speed: f32,
}

impl MagRail {
    pub fn new(center: Vec2, size: Vec2, direction_x: f32, target_speed: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            direction_x: if direction_x < 0.0 { -1.0 } else { 1.0 },
            target_speed: target_speed.max(620.0),
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y + 4.0
    }
}

/// Stage 3 Sector 6 signature rising multi-platform combat transit lift (`ElevatorShaft`).
/// Activates when Levy steps aboard, carries riders smoothly upward at 60 Hz, and triggers
/// 2 open-air sky-blast combat waves while ascending!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ElevatorShaft {
    pub id: u32,
    pub center_x: f32,
    pub width: f32,
    pub start_y: f32,
    pub end_y: f32,
    pub current_y: f32,
    pub speed: f32,
    pub active: bool,
    pub completed: bool,
    pub last_dy: f32,
    pub spawned_wave1: bool,
    pub spawned_wave2: bool,
    /// How long (`s`) Levy has stood on ground below this climbing lift (knocked off onto its
    /// dock, say); see `return_lift_for_a_stranded_rider` in `src/level`.
    pub left_behind_secs: f32,
}

/// Width (`px`) of each of a lift's two riding shelves.
pub const LIFT_SHELF_WIDTH: f32 = 112.0;

impl ElevatorShaft {
    /// Horizontal offset of the lift's two riding shelves from its center: 105 px, pulled in on
    /// narrower decks so a shelf never overhangs the deck. A landing can then sit one tile from
    /// the deck without a rider on a shelf tip catching its underside on the way up.
    pub fn shelf_offset(&self) -> f32 {
        (self.width * 0.5 - LIFT_SHELF_WIDTH * 0.5).min(105.0)
    }

    pub fn new(id: u32, center_x: f32, width: f32, start_y: f32, end_y: f32, speed: f32) -> Self {
        Self {
            id,
            center_x,
            width: width.max(120.0),
            start_y,
            end_y: end_y.max(start_y + 40.0),
            current_y: start_y,
            speed: speed.max(20.0),
            active: false,
            completed: false,
            last_dy: 0.0,
            spawned_wave1: false,
            spawned_wave2: false,
            left_behind_secs: 0.0,
        }
    }

    pub fn progress(&self) -> f32 {
        let span = (self.end_y - self.start_y).max(1.0);
        ((self.current_y - self.start_y) / span).clamp(0.0, 1.0)
    }

    pub fn reset(&mut self) {
        self.current_y = self.start_y;
        self.active = false;
        self.completed = false;
        self.last_dy = 0.0;
        self.spawned_wave1 = false;
        self.spawned_wave2 = false;
        self.left_behind_secs = 0.0;
    }
}

/// Attached Smash side platform riding rigidly above an [`ElevatorShaft`] main deck!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ElevatorDeckChild {
    pub shaft_entity: Entity,
    pub local_offset: Vec2,
}

/// Active temporal reality in Stage 4 (*AEGIS PRIME — THE TEMPORAL FRACTURE*).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldEraKind {
    #[default]
    Era2085,
    Era1700,
}

impl WorldEraKind {
    pub fn toggled(self) -> Self {
        match self {
            WorldEraKind::Era2085 => WorldEraKind::Era1700,
            WorldEraKind::Era1700 => WorldEraKind::Era2085,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WorldEraKind::Era2085 => "2085 ORDER",
            WorldEraKind::Era1700 => "1700s RIFT",
        }
    }
}

/// Tag attached to Stage 4 platforms, blocks, and hazards controlling which temporal era makes them solid.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhaseEra {
    #[default]
    Both,
    Era2085,
    Era1700,
}

impl PhaseEra {
    pub fn is_solid_in(self, active: WorldEraKind) -> bool {
        match self {
            PhaseEra::Both => true,
            PhaseEra::Era2085 => active == WorldEraKind::Era2085,
            PhaseEra::Era1700 => active == WorldEraKind::Era1700,
        }
    }

    pub fn parse_ldtk(s: &str) -> Self {
        if s.eq_ignore_ascii_case("era2085") || s.eq_ignore_ascii_case("2085") {
            PhaseEra::Era2085
        } else if s.eq_ignore_ascii_case("era1700") || s.eq_ignore_ascii_case("1700") {
            PhaseEra::Era1700
        } else {
            PhaseEra::Both
        }
    }
}

/// Global authoritative Stage 4 temporal phase resource (`Era2085` <-> `Era1700`).
#[derive(Resource, Debug, Clone, Copy)]
pub struct WorldEra {
    pub active: WorldEraKind,
    /// Remaining duration of the crisp 3-frame (`~0.055s`) chromatic era-shift screen flash.
    pub shift_flash_timer: f32,
    /// Cooldown preventing a single melee sweep from double-toggling a [`ChronoBell`].
    pub shift_cooldown: f32,
    /// Remaining seconds until the next automatic [`TemporalPulseZone`] flip (when inside telegraph).
    pub pulse_countdown: Option<f32>,
    /// Set to `true` on the exact `FixedUpdate` tick an era flip happens so anti-crush ejection runs.
    pub just_shifted: bool,
}

impl Default for WorldEra {
    fn default() -> Self {
        Self {
            active: WorldEraKind::Era2085,
            shift_flash_timer: 0.0,
            shift_cooldown: 0.0,
            pulse_countdown: None,
            just_shifted: false,
        }
    }
}

impl WorldEra {
    pub fn toggle(&mut self) {
        self.active = self.active.toggled();
        self.shift_flash_timer = 0.06;
        self.shift_cooldown = 0.22;
        self.just_shifted = true;
    }

    pub fn set(&mut self, era: WorldEraKind) {
        if self.active != era {
            self.active = era;
            self.shift_flash_timer = 0.06;
            self.shift_cooldown = 0.22;
            self.just_shifted = true;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Interactive floating golden-cyan Chrono Bell in Stage 4; shooting or slashing it snaps `WorldEra`!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ChronoBell {
    pub center: Vec2,
    pub radius: f32,
    pub cooldown: f32,
    pub ring_anim_timer: f32,
}

impl ChronoBell {
    pub fn new(center: Vec2) -> Self {
        Self {
            center,
            radius: 22.0,
            cooldown: 0.0,
            ring_anim_timer: 0.0,
        }
    }
}

/// Stage 4 Sector 5 rhythmic `3.0s` Temporal Pulse volume automatically toggling `WorldEra`
/// with a clear `0.8s` countdown telegraph!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TemporalPulseZone {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub period_secs: f32,
    pub telegraph_secs: f32,
    pub timer: f32,
}

impl TemporalPulseZone {
    pub fn new(center: Vec2, size: Vec2, period_secs: f32, telegraph_secs: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            period_secs: period_secs.max(1.2),
            telegraph_secs: telegraph_secs.clamp(0.2, 1.5),
            timer: 0.0,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Stage 4 crimson-gold energy ribbon that flips fighter `gravity_sign` (`+1.0` <-> `-1.0`)!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct GravityFlipGate {
    pub center: Vec2,
    pub half_extents: Vec2,
    /// Target gravity sign (`-1.0` inverted ceiling run, `+1.0` normal, `0.0` toggle).
    pub target_sign: f32,
}

impl GravityFlipGate {
    pub fn new(center: Vec2, size: Vec2, target_sign: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            target_sign,
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Stage 4 Low-G Singularity volume reducing effective gravity (`gravity_scale = 0.48` default).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LowGZone {
    pub center: Vec2,
    pub half_extents: Vec2,
    pub gravity_scale: f32,
}

impl LowGZone {
    pub fn new(center: Vec2, size: Vec2, gravity_scale: f32) -> Self {
        Self {
            center,
            half_extents: size * 0.5,
            gravity_scale: gravity_scale.clamp(0.25, 0.95),
        }
    }

    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let dx = (body_center.x - self.center.x).abs();
        let dy = (body_center.y - self.center.y).abs();
        dx <= self.half_extents.x + body_half.x && dy <= self.half_extents.y + body_half.y
    }
}

/// Stage 4 swirling violet-to-crimson hazard Singularity Well applying smooth inverse-distance pull forces
/// to fighters and Buster projectiles within `radius`.
/// Striking an active orb with a melee slash, dash attack, or Charged Buster grants Levy
/// **RIFT OVERCHARGE** (`1.5x` damage & `1.3x` Smash KB for `6.0s`) and surges enemy pull (`1.6x`)!
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SingularityWell {
    pub center: Vec2,
    pub radius: f32,
    /// Peak radial pull acceleration (`px/s^2`) near the inner rim.
    pub strength: f32,
    /// Optional finite lifetime (`Some(secs)`) for Architect boss / Core Diamond transient wells.
    pub temp_lifetime: Option<f32>,
    /// Internal `2.0s` per-orb cooldown before this orb can re-trigger Rift Overcharge.
    pub overcharge_cooldown: f32,
    /// Remaining duration (`1.5s`) of intensified `1.6x` enemy gravity pull after orb activation!
    pub surge_timer: f32,
    /// Visual rim flare animation timer (`0.55s`) on activation.
    pub flare_timer: f32,
}

impl SingularityWell {
    pub fn new(center: Vec2, radius: f32, strength: f32) -> Self {
        Self {
            center,
            radius: radius.max(36.0),
            strength: strength.max(80.0),
            temp_lifetime: None,
            overcharge_cooldown: 0.0,
            surge_timer: 0.0,
            flare_timer: 0.0,
        }
    }

    pub fn temporary(center: Vec2, radius: f32, strength: f32, lifetime_secs: f32) -> Self {
        Self {
            center,
            radius: radius.max(36.0),
            strength: strength.max(80.0),
            temp_lifetime: Some(lifetime_secs.max(0.1)),
            overcharge_cooldown: 0.0,
            surge_timer: 0.0,
            flare_timer: 0.0,
        }
    }

    /// Triggers this Singularity Orb's Overcharge flare, `2.0s` re-trigger cooldown,
    /// and `1.5s` intensified `1.6x` gravity pull surge on nearby enemies!
    pub fn trigger_overcharge(&mut self) {
        self.overcharge_cooldown = 2.0;
        self.surge_timer = 1.5;
        self.flare_timer = 0.55;
    }

    /// Returns `1.6` while this orb's enemy pull surge is active, otherwise `1.0`.
    pub fn enemy_pull_mult(&self) -> f32 {
        if self.surge_timer > 0.0 { 1.6 } else { 1.0 }
    }

    /// Deterministic inverse-distance radial pull acceleration (`px/s^2`) at `pos`.
    pub fn pull_accel(&self, pos: Vec2) -> Vec2 {
        let delta = self.center - pos;
        let dist_sq = delta.length_squared();
        if dist_sq <= 1e-4 || dist_sq >= self.radius * self.radius {
            return Vec2::ZERO;
        }
        let dist = dist_sq.sqrt();
        // Smooth radial falloff that peaks smoothly near the core without singular spikes
        let norm_falloff = (1.0 - (dist / self.radius)).clamp(0.0, 1.0);
        let inv_boost = (self.radius / dist.max(28.0)).min(2.2);
        let mag = self.strength * (0.35 + 0.65 * norm_falloff) * inv_boost.sqrt();
        (delta / dist) * mag
    }

    pub fn pull_accel_scaled(&self, pos: Vec2, mult: f32) -> Vec2 {
        self.pull_accel(pos) * mult
    }
}

/// How long Levy is held inside an entry [`RiftGate`] before he is fired out of its partner (`s`).
pub const RIFT_TRANSIT_SECS: f32 = 0.2;
/// After coming out of a gate, no gate can capture Levy for this long (`s`).
pub const RIFT_REENTRY_COOLDOWN_SECS: f32 = 0.6;
/// After a trip through a *two-way* pair, no gate captures Levy for this long (`s`), so the gate
/// he arrives at can't send him straight back while he is still finding his feet.
pub const RIFT_TWO_WAY_REARM_SECS: f32 = 1.5;
/// Gap left between the gate's capture disc and Levy's collider when he is placed at an exit (`px`).
pub const RIFT_EXIT_CLEARANCE: f32 = 2.0;

/// A paired **Rift Gate** portal. Two gates share a `link_id`: touching one pulls Levy in, holds
/// him for [`RIFT_TRANSIT_SECS`], then fires him out of the other along that gate's own exit
/// direction at its `exit_speed`. Each gate's exit settings apply when Levy comes *out* of it.
/// Player-only movement tech (enemies ignore it), unlike the violet [`SingularityWell`] hazards.
///
/// Marking one gate of a pair `exit_only` makes the pair one-way (see [`RiftGateRole`]): the other
/// gate is the ENTRY that teleports, and the exit is an arrival ring Levy simply passes through.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RiftGate {
    /// Gates with the same id form a pair.
    pub link_id: u32,
    pub center: Vec2,
    /// Radius of the capture disc (`px`).
    pub radius: f32,
    /// Unit direction Levy is launched along when he comes out of this gate.
    pub exit_dir: Vec2,
    /// Launch speed (`px/s`) when Levy comes out of this gate.
    pub exit_speed: f32,
    /// Arrival only: Levy is fired out of this gate, but touching it never sends him anywhere.
    pub exit_only: bool,
}

/// What a [`RiftGate`] does, given its own `exit_only` flag and its partner's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiftGateRole {
    /// Neither gate is exit-only: each sends Levy to the other.
    TwoWay,
    /// The spinning vortex of a one-way pair: touching it sends Levy out of its exit.
    Entry,
    /// The arrival ring of a one-way pair: Levy comes out of it and can walk through it freely.
    Exit,
    /// No partner, or both gates are exit-only: the gate does nothing.
    Inert,
}

impl RiftGateRole {
    /// Whether touching a gate with this role can send Levy anywhere.
    pub fn captures(self) -> bool {
        matches!(self, Self::TwoWay | Self::Entry)
    }
}

impl RiftGate {
    /// Capture radius used when a level doesn't give one (`px`).
    pub const DEFAULT_RADIUS: f32 = 24.0;

    /// `exit_angle_deg` is measured counter-clockwise from +X (`90` fires straight up).
    pub fn new(link_id: u32, center: Vec2, radius: f32, exit_angle_deg: f32, exit_speed: f32) -> Self {
        let angle = exit_angle_deg.to_radians();
        Self {
            link_id,
            center,
            radius: radius.clamp(12.0, 48.0),
            exit_dir: Vec2::new(angle.cos(), angle.sin()),
            exit_speed: exit_speed.clamp(0.0, 1400.0),
            exit_only: false,
        }
    }

    /// The same gate, marked arrival only (the exit of a one-way pair).
    pub fn as_exit_only(mut self) -> Self {
        self.exit_only = true;
        self
    }

    /// This gate's role in its pair (`partner` = the other gate with the same `link_id`).
    pub fn role(&self, partner: Option<&RiftGate>) -> RiftGateRole {
        match partner {
            None => RiftGateRole::Inert,
            Some(p) => match (self.exit_only, p.exit_only) {
                (false, false) => RiftGateRole::TwoWay,
                (false, true) => RiftGateRole::Entry,
                (true, false) => RiftGateRole::Exit,
                (true, true) => RiftGateRole::Inert,
            },
        }
    }

    /// Exit direction as degrees counter-clockwise from +X.
    pub fn exit_angle_deg(&self) -> f32 {
        self.exit_dir.y.atan2(self.exit_dir.x).to_degrees()
    }

    /// Whether a body's AABB touches the gate's capture disc.
    pub fn overlaps(&self, body_center: Vec2, body_half: Vec2) -> bool {
        let closest = self
            .center
            .clamp(body_center - body_half, body_center + body_half);
        closest.distance_squared(self.center) <= self.radius * self.radius
    }

    /// Where a body with `body_half` extents comes out: just past the capture disc along
    /// `exit_dir`, so it starts outside the gate it is leaving.
    pub fn exit_position(&self, body_half: Vec2) -> Vec2 {
        let reach = body_half.x * self.exit_dir.x.abs() + body_half.y * self.exit_dir.y.abs();
        self.center + self.exit_dir * (self.radius + reach + RIFT_EXIT_CLEARANCE)
    }

    /// Launch velocity when coming out of this gate.
    pub fn exit_velocity(&self) -> Vec2 {
        self.exit_dir * self.exit_speed
    }
}

/// A body travelling through a [`RiftGate`] pair: held at the entry gate, then fired out of `exit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiftTransit {
    /// Seconds spent inside the rift so far.
    pub elapsed: f32,
    /// Body position at the moment it was captured (it is drawn from here to the gate's center).
    pub entry_from: Vec2,
    pub entry_center: Vec2,
    /// The partner gate the body will come out of, and its geometry at capture time.
    pub exit_gate: Entity,
    pub exit: RiftGate,
}

impl RiftTransit {
    /// `0.0` at capture, `1.0` when the body is fired out.
    pub fn progress(&self) -> f32 {
        (self.elapsed / RIFT_TRANSIT_SECS).clamp(0.0, 1.0)
    }
}

/// Result of a dual foot downward ground-sensor cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundHit {
    pub surface_y: f32,
    pub normal: Vec2,
    pub is_one_way: bool,
    pub is_slope: bool,
    pub is_ice: bool,
}

/// Casts dual downward ground sensors from left/right foot bounds against solid blocks,
/// walkable slopes (`<= 45°`), and one-way platforms.
#[allow(clippy::too_many_arguments)]
pub fn cast_dual_foot_sensors(
    pos: Vec2,
    half_extents: Vec2,
    prev_feet_y: f32,
    vel_y: f32,
    was_grounded: bool,
    drop_through_active: bool,
    solids: &[SolidRect],
    slopes: &[SlopeSegment],
    one_ways: &[OneWayPlatform],
) -> Option<GroundHit> {
    cast_dual_foot_sensors_with_ice(
        pos,
        half_extents,
        prev_feet_y,
        vel_y,
        was_grounded,
        drop_through_active,
        solids,
        &[],
        slopes,
        &[],
        one_ways,
    )
}

/// Extended dual downward ground-sensor cast tracking whether the landed solid or slope
/// carries the low-friction [`IceSurface`] surface property.
#[allow(clippy::too_many_arguments)]
pub fn cast_dual_foot_sensors_with_ice(
    pos: Vec2,
    half_extents: Vec2,
    prev_feet_y: f32,
    vel_y: f32,
    was_grounded: bool,
    drop_through_active: bool,
    solids: &[SolidRect],
    solid_ice: &[bool],
    slopes: &[SlopeSegment],
    slope_ice: &[bool],
    one_ways: &[OneWayPlatform],
) -> Option<GroundHit> {
    let feet_y = pos.y - half_extents.y;
    let sensor_inset = (half_extents.x * 0.72).max(2.0);
    let foot_xs = [pos.x - sensor_inset, pos.x + sensor_inset];

    // Allow generous downward snap when already grounded (for high-speed downhill slopes),
    // and tight capture when airborne & falling.
    let snap_below = if was_grounded { 14.0 } else { 2.5 };
    let step_above = if was_grounded { 12.0 } else { 4.0 };
    let max_surface_y = prev_feet_y.max(feet_y) + step_above;
    let min_surface_y = feet_y - snap_below;

    let mut best: Option<GroundHit> = None;
    let mut consider = |hit: GroundHit| {
        if hit.surface_y < min_surface_y || hit.surface_y > max_surface_y {
            return;
        }
        let replace = match best {
            None => true,
            Some(prev) => {
                // Prefer higher surface, breaking ties in favor of slopes for smooth transitions.
                hit.surface_y > prev.surface_y + 0.01
                    || ((hit.surface_y - prev.surface_y).abs() <= 0.01 && hit.is_slope)
            }
        };
        if replace {
            best = Some(hit);
        }
    };

    for &fx in &foot_xs {
        // 1. Solid AABB top faces
        for (idx, rect) in solids.iter().enumerate() {
            let min = rect.min();
            let max = rect.max();
            if fx >= min.x && fx <= max.x {
                // Require previous feet to be at/above top face (with small step margin)
                // so lateral wall contacts never snap the player onto the roof.
                if prev_feet_y >= max.y - step_above && (was_grounded || vel_y <= 0.0) {
                    consider(GroundHit {
                        surface_y: max.y,
                        normal: Vec2::Y,
                        is_one_way: false,
                        is_slope: false,
                        is_ice: solid_ice.get(idx).copied().unwrap_or(false),
                    });
                }
            }
        }

        // 2. Walkable slope segments (up to 45°)
        for (idx, slope) in slopes.iter().enumerate() {
            let normal = slope.normal();
            if normal.y < MAX_WALKABLE_SLOPE_COS - 1e-3 {
                continue;
            }
            if let Some(sy) = slope.sample_y(fx)
                && (was_grounded || vel_y <= 25.0)
            {
                consider(GroundHit {
                    surface_y: sy,
                    normal,
                    is_one_way: false,
                    is_slope: true,
                    is_ice: slope_ice.get(idx).copied().unwrap_or(false),
                });
            }
        }

        // 3. One-way drop-through platforms (disabled while drop-through timer is active)
        if !drop_through_active && (was_grounded || vel_y <= 0.0) {
            for plat in one_ways {
                if fx >= plat.min_x() && fx <= plat.max_x() {
                    let top = plat.top_y();
                    if prev_feet_y >= top - 4.0 {
                        consider(GroundHit {
                            surface_y: top,
                            normal: Vec2::Y,
                            is_one_way: true,
                            is_slope: false,
                            is_ice: false,
                        });
                    }
                }
            }
        }
    }

    best
}

/// Resolves horizontal overlap against solid AABB walls using separated-axis swept bounds
/// (`prev_x` -> `pos.x`), returning `(new_x, hit_wall_dir)`.
///
/// Crucially ignores `SolidRect`s that the body was already spanning horizontally (e.g. a wide
/// floor beneath a falling body) so vertical landings can NEVER eject a fighter horizontally.
pub fn resolve_horizontal_solids(
    prev_x: f32,
    pos: Vec2,
    half_extents: Vec2,
    solids: &[SolidRect],
    step_clearance: f32,
) -> (f32, Option<i8>) {
    let (x, hit) =
        resolve_horizontal_solids_indexed(prev_x, pos, half_extents, solids, step_clearance);
    (x, hit.map(|(dir, _)| dir))
}

/// Extended horizontal solid resolution also returning the index of the impacted [`SolidRect`]
/// so Smash wall-bounce & Lockdown Barrier slam-KO physics can distinguish laser gates from stone walls.
///
/// The move is swept: a body fast enough to start on one side of a solid and end the step
/// wholly past the other side (a high-% launch covers 40+ px a tick) is stopped at the face it
/// hit instead of tunnelling through.
pub fn resolve_horizontal_solids_indexed(
    prev_x: f32,
    pos: Vec2,
    half_extents: Vec2,
    solids: &[SolidRect],
    step_clearance: f32,
) -> (f32, Option<(i8, usize)>) {
    let mut x = pos.x;
    let mut hit_info: Option<(i8, usize)> = None;
    let body_bottom = pos.y - half_extents.y + step_clearance;
    let body_top = pos.y + half_extents.y - 2.0;

    for (idx, rect) in solids.iter().enumerate() {
        let min = rect.min();
        let max = rect.max();
        if body_top <= min.y || body_bottom >= max.y {
            continue;
        }

        // Only push out horizontally if the body approached from outside the left or right face
        // (small 6px margin allows minor sub-step / moving-platform seam resolution without
        // ever teleporting a body across a wide floor).
        let came_from_left = prev_x + half_extents.x <= min.x + 6.0;
        let came_from_right = prev_x - half_extents.x >= max.x - 6.0;

        let overlap = (half_extents.x + rect.half_extents.x) - (x - rect.center.x).abs();
        if overlap <= 0.0 {
            if came_from_left && x - half_extents.x >= max.x {
                x = min.x - half_extents.x;
                hit_info = Some((1, idx));
            } else if came_from_right && x + half_extents.x <= min.x {
                x = max.x + half_extents.x;
                hit_info = Some((-1, idx));
            }
            continue;
        }

        if came_from_left {
            x = min.x - half_extents.x;
            hit_info = Some((1, idx));
        } else if came_from_right {
            x = max.x + half_extents.x;
            hit_info = Some((-1, idx));
        } else if overlap <= 8.0 {
            // Shallow lateral penetration (e.g., thin wall contact): push out via nearest edge
            if x < rect.center.x {
                x = min.x - half_extents.x;
                hit_info = Some((1, idx));
            } else {
                x = max.x + half_extents.x;
                hit_info = Some((-1, idx));
            }
        }
    }

    (x, hit_info)
}

/// Resolves upward ceiling contact against solid AABB undersides.
pub fn resolve_ceiling_solids(
    pos: Vec2,
    half_extents: Vec2,
    vel_y: f32,
    solids: &[SolidRect],
) -> (f32, bool) {
    if vel_y <= 0.0 {
        return (pos.y, false);
    }

    let mut y = pos.y;
    let mut hit_ceiling = false;
    let body_left = pos.x - half_extents.x + 2.0;
    let body_right = pos.x + half_extents.x - 2.0;

    for rect in solids {
        let min = rect.min();
        let max = rect.max();
        if body_right <= min.x || body_left >= max.x {
            continue;
        }
        let body_top = y + half_extents.y;
        let body_bottom = y - half_extents.y;
        if body_top > min.y && body_bottom < min.y {
            y = min.y - half_extents.y;
            hit_ceiling = true;
        }
    }

    (y, hit_ceiling)
}

/// Probes left (`-1`) and right (`+1`) wall sensors for Mega Man wall-slide / wall-jump.
pub fn probe_wall_contact(
    pos: Vec2,
    half_extents: Vec2,
    preferred_dir: f32,
    solids: &[SolidRect],
) -> Option<i8> {
    const PROBE_MARGIN: f32 = 2.5;
    let torso_bottom = pos.y - half_extents.y * 0.45;
    let torso_top = pos.y + half_extents.y * 0.55;

    let mut left_hit = false;
    let mut right_hit = false;

    for rect in solids {
        let min = rect.min();
        let max = rect.max();
        if torso_top <= min.y || torso_bottom >= max.y {
            continue;
        }
        let right_edge = pos.x + half_extents.x;
        let left_edge = pos.x - half_extents.x;

        if right_edge + PROBE_MARGIN >= min.x && right_edge <= max.x {
            right_hit = true;
        }
        if left_edge - PROBE_MARGIN <= max.x && left_edge >= min.x {
            left_hit = true;
        }
    }

    match (left_hit, right_hit) {
        (true, true) => {
            if preferred_dir < 0.0 {
                Some(-1)
            } else {
                Some(1)
            }
        }
        (true, false) => Some(-1),
        (false, true) => Some(1),
        (false, false) => None,
    }
}

/// Casts dual upward ceiling sensors for inverted-gravity (`gravity_sign < 0.0`) ceiling running!
#[allow(clippy::too_many_arguments)]
pub fn cast_dual_ceiling_sensors(
    pos: Vec2,
    half_extents: Vec2,
    prev_top_y: f32,
    vel_y: f32,
    was_grounded: bool,
    drop_through_active: bool,
    solids: &[SolidRect],
    one_ways: &[OneWayPlatform],
) -> Option<GroundHit> {
    if !was_grounded && vel_y < -4.0 {
        return None;
    }

    let top_y = pos.y + half_extents.y;
    let sensor_inset = (half_extents.x * 0.72).max(2.0);
    let left_x = pos.x - sensor_inset;
    let right_x = pos.x + sensor_inset;

    let snap_up = if was_grounded { 14.0 } else { 4.0 };
    let penetration_up = if was_grounded { 12.0 } else { 18.0 };

    let mut best_hit: Option<GroundHit> = None;
    let mut consider = |surface_y: f32, is_one_way: bool| {
        if surface_y < top_y - penetration_up || surface_y > top_y + snap_up {
            return;
        }
        // Choose the lowest ceiling underside (smallest surface_y) above the body's top!
        let replace = match best_hit {
            None => true,
            Some(prev) => surface_y < prev.surface_y - 0.01,
        };
        if replace {
            best_hit = Some(GroundHit {
                surface_y,
                normal: -Vec2::Y,
                is_one_way,
                is_slope: false,
                is_ice: false,
            });
        }
    };

    for solid in solids {
        let smin = solid.min();
        let smax = solid.max();
        if right_x < smin.x + 0.5 || left_x > smax.x - 0.5 {
            continue;
        }
        let underside_y = smin.y;
        if was_grounded || prev_top_y <= underside_y + 10.0 {
            consider(underside_y, false);
        }
    }

    if !drop_through_active {
        for plat in one_ways {
            if right_x < plat.min_x() + 0.5 || left_x > plat.max_x() - 0.5 {
                continue;
            }
            let underside_y = plat.center.y - plat.thickness * 0.5;
            if prev_top_y <= underside_y + 5.0 && top_y >= underside_y - 4.0 {
                consider(underside_y, true);
            }
        }
    }

    best_hit
}

/// Resolves head bumps against floors when falling downward during an inverted-gravity jump (`gravity_sign < 0.0`).
pub fn resolve_floor_head_bump(
    pos: Vec2,
    half_extents: Vec2,
    vel_y: f32,
    solids: &[SolidRect],
) -> (f32, bool) {
    if vel_y >= 0.0 {
        return (pos.y, false);
    }

    let mut best_y = pos.y;
    let mut hit_floor = false;
    let body_left = pos.x - half_extents.x + 2.0;
    let body_right = pos.x + half_extents.x - 2.0;

    for solid in solids {
        let smin = solid.min();
        let smax = solid.max();
        if body_right <= smin.x || body_left >= smax.x {
            continue;
        }

        let head_y = best_y - half_extents.y;
        let top_y = best_y + half_extents.y;
        if head_y < smax.y && top_y > smax.y && head_y > smin.y {
            best_y = smax.y + half_extents.y;
            hit_floor = true;
        }
    }

    (best_y, hit_floor)
}

/// Anti-crush safety ejection: if a Stage 4 `TemporalPhase` shift solidifies a block overlapping
/// a fighter AABB, cleanly pushes the body out along the minimum-penetration axis toward the nearest open edge!
pub fn eject_body_from_solids(
    mut pos: Vec2,
    half_extents: Vec2,
    solids: &[SolidRect],
) -> (Vec2, bool) {
    let mut ejected = false;
    for _pass in 0..3 {
        let mut moved_pass = false;
        for solid in solids {
            let smin = solid.min();
            let smax = solid.max();
            let bmin = pos - half_extents;
            let bmax = pos + half_extents;

            let overlap_x = bmax.x.min(smax.x) - bmin.x.max(smin.x);
            let overlap_y = bmax.y.min(smax.y) - bmin.y.max(smin.y);
            if overlap_x > 0.5 && overlap_y > 0.5 {
                let push_up = smax.y - bmin.y;
                let push_down = bmax.y - smin.y;
                let push_right = smax.x - bmin.x;
                let push_left = bmax.x - smin.x;

                let min_push = push_up.min(push_down).min(push_right).min(push_left);
                if (min_push - push_up).abs() < 1e-3 {
                    pos.y += push_up + 0.5;
                } else if (min_push - push_down).abs() < 1e-3 {
                    pos.y -= push_down + 0.5;
                } else if (min_push - push_right).abs() < 1e-3 {
                    pos.x += push_right + 0.5;
                } else {
                    pos.x -= push_left + 0.5;
                }
                ejected = true;
                moved_pass = true;
            }
        }
        if !moved_pass {
            break;
        }
    }
    (pos, ejected)
}
