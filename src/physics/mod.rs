//! Custom 2D kinematic physics, slope alignment, Sonic 360° loop spline traversal,
//! Mega Man variable jump / coyote time / jump buffering / wall-jump, and Smash
//! one-way drop-through platforms.
//!
//! Architectural invariant: this module is completely decoupled from rendering,
//! windows, and textures so all simulation tests run deterministically in
//! `FixedUpdate` (60 Hz) with `MinimalPlugins`.

pub mod geometry;
pub mod loop_spline;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use leafwing_input_manager::prelude::ActionState;

use crate::combat::{
    AirDodgeState, AttackState, CounterStance, GroundDodgeState, Hitstop, Hitstun, Hurtbox,
    MeteorDiveState, ShieldState, SmashChargeState,
};
use crate::enemies::WallTurret;
use crate::input::{
    ControlConfig, DpadCalibration, DpadWizardState, LiveRawGamepadState, PlayerAction,
    ShieldButtonMode,
};
use crate::player::{Player, PlayerRespawnState};
use crate::state::{AppState, StageRestartEvent, StageSwitchEvent};

pub use geometry::{
    ArenaTransitHazard, BoostPad, BreakableWall, CeilingSlab, CheckpointBeacon, ChronoBell,
    CollectibleItem, CollectibleKind, CollapsingPlatform, CollapsingPlatformState,
    DynamicBossPlatform, DynamicPlatformPhase, ElevatorDeckChild, ElevatorShaft, GravityFlipGate,
    GroundHit, HazardBeamPhase, IceSurface, JumpPad, LIFT_SHELF_WIDTH, LightningStrikeHazard,
    LightningStrikePhase, LockdownBarrier, LowGZone, MAX_WALKABLE_SLOPE_COS, MagRail,
    MovingPlatform, OneWayPlatform, PhaseEra, RIFT_EXIT_CLEARANCE, RIFT_REENTRY_COOLDOWN_SECS,
    RIFT_TRANSIT_SECS, RIFT_TWO_WAY_REARM_SECS, RiftGate, RiftGateRole, RiftTransit,
    RunawaySnowmobile, SingularityWell, SlopeSegment, SnowmobileDismountZone, SnowmobileSpawn,
    SolidRect, SpikeHazard, TemporalPulseZone, TimedHazardBeam, TransitHazardPhase, WindZone,
    WindZonePhase, WorldEra, WorldEraKind,
};
pub use loop_spline::{LoopSpline, SplineSample};

/// Gameplay movement / defense feedback event emitted deterministically in `FixedUpdate`
/// for SFX (`GameAudioPlugin`) and dust/spark particles (`RenderingPlugin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementFxKind {
    Jump,
    WallJump,
    WallBounce,
    Land,
    BoostPad,
    JumpPad,
    Checkpoint,
    CollectCore,
    CollectRelic,
    CollectHeal,
    WallBreak,
    SpinDashRev,
    SpinDashRelease,
    ShieldBlock,
    AirDodge,
    RollDodge,
    SpotDodge,
    FastFall,
    Taunt,
    DiamondSwitch,
    MagRail,
    VoltBlink,
    EraShift,
    GravityFlip,
    SingularityPulse,
    SnowmobileMount,
    SnowmobileBoost,
    SnowmobileDismount,
    LightningStrike,
    SingularityOvercharge,
    /// Levy is pulled into a [`RiftGate`] (`pos` = that gate's center).
    RiftEnter,
    /// Levy is fired out of the partner [`RiftGate`] (`pos` = that gate's center, `dir` = launch).
    RiftExit,
}

/// Message emitted on crisp kinematic & defensive state transitions.
#[derive(Message, Debug, Clone, Copy)]
pub struct MovementEvent {
    pub entity: Entity,
    pub kind: MovementFxKind,
    pub pos: Vec2,
    pub dir: Vec2,
}

/// Horizontal speed (`px/s`) at which a launched enemy hitting a [`LockdownBarrier`] is KO'd
/// by the slam; slower knocks bounce off the gate.
pub const LOCKDOWN_SLAM_KO_SPEED: f32 = 240.0;

/// Message emitted when a high-velocity launched enemy slams into a [`LockdownBarrier`] laser gate,
/// allowing `EnemiesPlugin` to trigger an explosive Smash instant-KO blast!
#[derive(Message, Debug, Clone, Copy)]
pub struct WallSlamKillEvent {
    pub entity: Entity,
    pub pos: Vec2,
    pub wall_dir: i8,
}

/// Tunable kinematic physics parameters for Sonic flow + Mega Man precision + Smash feel.
#[derive(Resource, Debug, Clone)]
pub struct PhysicsConfig {
    /// Downward gravitational acceleration (`px/s^2`).
    pub gravity: f32,
    /// Terminal free-fall speed (`px/s`).
    pub max_fall_speed: f32,
    /// Standard horizontal run speed (`px/s`).
    pub run_max_speed: f32,
    /// High-speed Sonic sprint / boost top speed (`px/s`).
    pub sprint_max_speed: f32,
    /// Ground horizontal acceleration (`px/s^2`).
    pub ground_accel: f32,
    /// Extra acceleration when holding Spin Dash / Boost (`px/s^2`).
    pub boost_accel: f32,
    /// Ground deceleration when no horizontal input is pressed (`px/s^2`).
    pub ground_friction: f32,
    /// Ground turning/skid deceleration (`px/s^2`).
    pub ground_turn_decel: f32,
    /// Air horizontal acceleration (`px/s^2`).
    pub air_accel: f32,
    /// Air drag when no input is pressed (`px/s^2`).
    pub air_drag: f32,
    /// Slope gravity scale (`a = -gravity * sin(theta) * slope_gravity_mult`).
    pub slope_gravity_mult: f32,
    /// Initial upward jump velocity (`px/s`).
    pub jump_velocity: f32,
    /// Controlled Smash double-jump upward velocity (`px/s`).
    pub double_jump_velocity: f32,
    /// Multiplier applied to upward velocity on early Jump release (50% per SPEC).
    pub variable_jump_cut: f32,
    /// Coyote time window after walking off a ledge (`0.09s` per SPEC).
    pub coyote_time: f32,
    /// Pre-landing jump buffer window (`0.10s` per SPEC).
    pub jump_buffer_time: f32,
    /// Duration one-way drop-through collision stays disabled (`0.15s` per SPEC).
    pub drop_through_duration: f32,
    /// Max downward speed while sliding down a vertical wall (`px/s`).
    pub wall_slide_max_fall: f32,
    /// Horizontal wall-jump launch speed away from wall (`px/s`).
    pub wall_jump_vx: f32,
    /// Vertical wall-jump launch speed (`px/s`).
    pub wall_jump_vy: f32,
    /// Grace window to trigger a wall-jump after nudging away from wall (`s`).
    pub wall_coyote_time: f32,
    /// Brief steering lock after wall-jump so the player arcs cleanly off vertical shafts (`s`).
    pub wall_jump_lock_time: f32,
    /// Tangential gravity multiplier while locked to a 360° loop spline.
    pub loop_gravity_factor: f32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            gravity: 1180.0,
            max_fall_speed: 620.0,
            run_max_speed: 250.0,
            sprint_max_speed: 540.0,
            ground_accel: 960.0,
            boost_accel: 1350.0,
            ground_friction: 820.0,
            ground_turn_decel: 1650.0,
            air_accel: 1400.0,
            air_drag: 160.0,
            slope_gravity_mult: 1.0,
            jump_velocity: 430.0,
            double_jump_velocity: 405.0,
            variable_jump_cut: 0.5,
            coyote_time: 0.09,
            jump_buffer_time: 0.10,
            drop_through_duration: 0.15,
            wall_slide_max_fall: 110.0,
            wall_jump_vx: 220.0,
            wall_jump_vy: 435.0,
            wall_coyote_time: 0.09,
            wall_jump_lock_time: 0.055,
            loop_gravity_factor: 0.22,
        }
    }
}

/// Authoritative kinematic movement state for the player (and future fighters).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum MovementState {
    #[default]
    Airborne,
    Grounded,
    /// Crouched Sonic Spin Dash rev-up (`charge` in `0.0..=1.0`); releases into a high-speed burst.
    SpinCharging {
        charge: f32,
    },
    WallSliding {
        /// `-1` = wall on left, `+1` = wall on right.
        wall_dir: i8,
    },
    LoopLocked {
        spline_id: u32,
        progress: f32,
        speed: f32,
    },
}

/// Frame-sampled player control intent consumed deterministically inside `FixedUpdate`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PlayerIntent {
    pub move_axis: Vec2,
    pub jump_just_pressed: bool,
    pub jump_held: bool,
    pub jump_just_released: bool,
    pub boost_held: bool,
    pub boost_just_pressed: bool,
    pub guard_held: bool,
    pub guard_just_pressed: bool,
    pub down_just_pressed: bool,
    pub left_just_pressed: bool,
    pub right_just_pressed: bool,
    pub up_just_pressed: bool,
    pub melee_just_pressed: bool,
    pub melee_held: bool,
    pub melee_just_released: bool,
    pub heavy_just_pressed: bool,
    pub heavy_held: bool,
    pub c_stick_axis: Vec2,
    pub c_stick_just_flicked: bool,
    pub special_just_pressed: bool,
    pub special_held: bool,
    pub buster_just_pressed: bool,
    pub buster_held: bool,
    pub taunt_just_pressed: bool,
    pub cycle_diamond_just_pressed: bool,
    pub cycle_diamond_prev_just_pressed: bool,
    prev_down_held: bool,
    prev_left_held: bool,
    prev_right_held: bool,
    prev_up_held: bool,
    prev_jump_held: bool,
    prev_boost_held: bool,
    prev_guard_held: bool,
    prev_melee_held: bool,
    prev_heavy_held: bool,
    prev_c_stick_active: bool,
    prev_special_held: bool,
    prev_buster_held: bool,
    prev_taunt_held: bool,
    prev_cycle_diamond_held: bool,
    prev_cycle_diamond_prev_held: bool,
}

/// Marker opting an entity out of Leafwing action-state copying so headless simulation
/// tests can drive [`PlayerIntent`] directly with exact frame-level precision.
#[derive(Component, Debug, Default)]
pub struct ManualPlayerIntent;

/// Custom 2D kinematic physics body (no rigid-body solver).
#[derive(Component, Debug, Clone)]
pub struct KinematicBody {
    /// Center position of the AABB collider in virtual world pixels.
    pub position: Vec2,
    /// Current velocity (`px/s`).
    pub velocity: Vec2,
    /// Collider half-width and half-height (`px`).
    pub half_extents: Vec2,
    /// Current movement state (`Grounded`, `Airborne`, `WallSliding`, `LoopLocked`).
    pub state: MovementState,
    /// Signed speed along the ground surface tangent (`px/s`).
    pub ground_speed: f32,
    /// Unit surface normal under feet when grounded (or `Vec2::Y` airborne).
    pub ground_normal: Vec2,
    /// Visual tilt angle in radians matching slope inclination or 360° loop tangent.
    pub visual_angle: f32,
    /// Facing direction (`+1.0` right, `-1.0` left).
    pub facing: f32,
    /// Remaining coyote jump window (`s`).
    pub coyote_timer: f32,
    /// Remaining pre-landing jump buffer (`s`).
    pub jump_buffer_timer: f32,
    /// Remaining time during which one-way drop-through platforms are ignored (`s`).
    pub drop_through_timer: f32,
    /// Continuous hold timer while pressing deliberate Down (`<= -0.75`) on a one-way platform (`s`).
    pub down_hold_timer: f32,
    /// Post-landing grace lockout (`0.18s`) preventing accidental drop-throughs on touchdown.
    pub landing_drop_lock_timer: f32,
    /// Tracks whether Down was already held on touchdown; must release & freshly press Down to drop!
    pub down_was_held_on_land: bool,
    /// Remaining grace window to wall-jump after touching a vertical wall (`s`).
    pub wall_coyote_timer: f32,
    /// Last contacted wall side (`-1` left, `+1` right).
    pub last_wall_dir: i8,
    /// Brief steering lock after wall-jumping (`s`).
    pub wall_jump_lock_timer: f32,
    /// Cooldown preventing immediate re-capture into a loop right after exiting (`s`).
    pub loop_exit_cooldown: f32,
    /// Ensures variable-jump 50% upward velocity cut applies at most once per jump ascent.
    pub jump_cut_applied: bool,
    /// Whether the player is currently standing on a one-way platform.
    pub on_one_way: bool,
    /// Whether the body is currently standing on a low-friction Mirror-Ice [`IceSurface`].
    pub on_ice: bool,
    /// Periodic visual/audio rev pulse timer while Spin Charging.
    pub spin_rev_fx_timer: f32,
    /// Remaining mid-air Smash double jumps (refreshes to `1` on landing or wall-slide).
    pub air_jumps_remaining: u8,
    /// Stage 4 Gravity Inversion sign (`+1.0` normal downward gravity, `-1.0` inverted ceiling gravity).
    pub gravity_sign: f32,
    /// Stage 4 Low-G Singularity gravity scale (`1.0` normal, `0.48` Low-G zone, `0.55` Architect Phase 3).
    pub gravity_scale: f32,
    /// Brief cooldown preventing rapid oscillation when passing through a [`GravityFlipGate`].
    pub gravity_flip_cooldown: f32,
    /// When `true` (e.g., Stage 4 Final Boss *THE ARCHITECT*), skips gravity pull and ground
    /// sticking so the fighter flies and levitates smoothly in 2D space!
    pub levitating: bool,
    /// [`RiftGate`] trip in progress: the body is held inside the entry gate until it is fired
    /// out of the partner gate.
    pub rift_transit: Option<RiftTransit>,
    /// Time (`s`) before any [`RiftGate`] can capture this body again after it came out of one.
    pub rift_cooldown: f32,
    /// The gate this body last came out of. It never re-captures the body while the body is
    /// still leaving it (inside its disc or within the cooldown).
    pub rift_ignore_gate: Option<Entity>,
    /// Seconds since this body was last fired out of a [`RiftGate`] (huge if it never was).
    pub rift_since_exit: f32,
}

/// [`KinematicBody::rift_since_exit`] for a body that has not come out of a gate.
pub const RIFT_SINCE_EXIT_NEVER: f32 = 1.0e6;

impl Default for KinematicBody {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            half_extents: Vec2::new(10.0, 18.0),
            state: MovementState::Airborne,
            ground_speed: 0.0,
            ground_normal: Vec2::Y,
            visual_angle: 0.0,
            facing: 1.0,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            drop_through_timer: 0.0,
            down_hold_timer: 0.0,
            landing_drop_lock_timer: 0.0,
            down_was_held_on_land: false,
            wall_coyote_timer: 0.0,
            last_wall_dir: 0,
            wall_jump_lock_timer: 0.0,
            loop_exit_cooldown: 0.0,
            jump_cut_applied: false,
            on_one_way: false,
            on_ice: false,
            spin_rev_fx_timer: 0.0,
            air_jumps_remaining: 0,
            gravity_sign: 1.0,
            gravity_scale: 1.0,
            gravity_flip_cooldown: 0.0,
            levitating: false,
            rift_transit: None,
            rift_cooldown: 0.0,
            rift_ignore_gate: None,
            rift_since_exit: RIFT_SINCE_EXIT_NEVER,
        }
    }
}

impl KinematicBody {
    pub fn at(position: Vec2) -> Self {
        Self {
            position,
            ..default()
        }
    }

    pub fn feet_y(&self) -> f32 {
        self.position.y - self.half_extents.y
    }

    /// Y coordinate of the feet contact surface (`bottom` in normal gravity, `top` when inverted).
    pub fn contact_y(&self) -> f32 {
        if self.gravity_sign < 0.0 {
            self.position.y + self.half_extents.y
        } else {
            self.position.y - self.half_extents.y
        }
    }

    pub fn is_gravity_inverted(&self) -> bool {
        self.gravity_sign < 0.0
    }

    /// Current scalar speed (`px/s`) useful for Sonic afterimages & Smash momentum scaling.
    pub fn speed(&self) -> f32 {
        match self.state {
            MovementState::LoopLocked { speed, .. } => speed.abs(),
            MovementState::SpinCharging { .. } => 0.0,
            MovementState::Grounded => self.ground_speed.abs().max(self.velocity.length()),
            MovementState::Airborne | MovementState::WallSliding { .. } => self.velocity.length(),
        }
    }
}

/// System set sampling input actions into [`PlayerIntent`] at the start of `FixedUpdate`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputSyncSystems;

/// System set ordering deterministic 60 Hz gameplay physics inside `FixedUpdate`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PhysicsSystems;

/// Tracks whether analog LT/RT triggers have been observed at rest (`< 0.15`) so macOS
/// uncalibrated `0.50` resting-midpoint triggers never lock Shield or Boost on,
/// plus automatic simultaneous D-Pad Right / Shield conflict lockout!
#[derive(Resource, Debug, Default)]
pub struct GamepadTriggerCalibration {
    pub lt2_calibrated: bool,
    pub rt2_calibrated: bool,
    /// Latched true when D-Pad Right and a gamepad Shield input rise on the exact same tick
    /// (protects against mis-mapped hardware/OS profiles where D-Pad Right also fires LB/LT!).
    pub dpad_right_shield_lockout: bool,
}

/// Standard on-foot player collider half-extents (`px`).
pub const PLAYER_FOOT_HALF_EXTENTS: Vec2 = Vec2::new(10.0, 18.0);

/// Wider horizontal half-extents while riding the Stage 2 2085 Snowmobile (same `18.0` vertical
/// half-extent so mounting/dismounting never shifts boot/tread ground contact height!).
pub const SNOWMOBILE_HALF_EXTENTS: Vec2 = Vec2::new(16.0, 18.0);

/// Live vehicle rider state attached to the [`Player`] for Stage 2's Snowmobile set-piece.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SnowmobileRider {
    /// `true` while Levy is actively riding the 2085 Alpine Snowmobile.
    pub mounted: bool,
    /// Remaining active Turbo Boost burst timer (`s`, triggered by `RT` / Dash).
    pub turbo_timer: f32,
    /// Cooldown (`s`) before the next Turbo Boost burst can trigger.
    pub turbo_cooldown: f32,
    /// Remaining heroic airborne vault-flip timer (`s`) after launching off a [`SnowmobileDismountZone`].
    pub dismount_flip_timer: f32,
}

impl SnowmobileRider {
    pub fn is_boosting(&self) -> bool {
        self.mounted && self.turbo_timer > 0.0
    }

    pub fn mount(&mut self, body: &mut KinematicBody) {
        self.mounted = true;
        self.turbo_timer = 0.0;
        self.turbo_cooldown = 0.0;
        self.dismount_flip_timer = 0.0;
        body.facing = 1.0;
        body.half_extents = SNOWMOBILE_HALF_EXTENTS;
        body.drop_through_timer = 0.0;
        body.wall_coyote_timer = 0.0;
        body.wall_jump_lock_timer = 0.0;
        if body.ground_speed < 340.0 {
            body.ground_speed = 340.0;
            body.velocity.x = body.velocity.x.max(340.0);
        }
    }

    pub fn dismount(&mut self, body: &mut KinematicBody, flip_secs: f32) {
        self.mounted = false;
        self.turbo_timer = 0.0;
        self.turbo_cooldown = 0.0;
        self.dismount_flip_timer = flip_secs.max(0.0);
        body.half_extents = PLAYER_FOOT_HALF_EXTENTS;
        body.visual_angle = 0.0;
        body.air_jumps_remaining = 1;
    }

    pub fn reset(&mut self, body: &mut KinematicBody) {
        self.mounted = false;
        self.turbo_timer = 0.0;
        self.turbo_cooldown = 0.0;
        self.dismount_flip_timer = 0.0;
        body.half_extents = PLAYER_FOOT_HALF_EXTENTS;
    }
}

/// Tracks whether the active checkpoint belongs to Stage 2's Snowmobile sector so losing a Stock
/// into a glacial chasm always respawns Levy already mounted on the Snowmobile!
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SnowmobileCheckpointState {
    pub respawn_mounted: bool,
}

/// Optional Stage 4 Boss arena gravity override (used by THE ARCHITECT's Phase 2 Inversion
/// and Phase 3 Low-G Singularity!).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct BossGravityOverride {
    /// When `Some(scale)`, forces Low-G gravity scaling across the boss arena (`0.55` in Phase 3).
    pub low_g_scale: Option<f32>,
}

/// Plugin registering deterministic 60 Hz kinematic physics systems.
pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhysicsConfig>()
            .init_resource::<GamepadTriggerCalibration>()
            .init_resource::<WorldEra>()
            .init_resource::<BossGravityOverride>()
            .init_resource::<SnowmobileCheckpointState>()
            .add_message::<MovementEvent>()
            .add_message::<WallSlamKillEvent>()
            .add_systems(OnEnter(AppState::Title), reset_stage4_physics_state)
            .add_systems(Update, reset_stage4_physics_on_restart_or_switch)
            .add_systems(
                FixedUpdate,
                sync_player_intent_from_actions
                    .in_set(InputSyncSystems)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (
                    advance_moving_platforms,
                    advance_wind_zones_and_elevators,
                    advance_collapsing_and_dynamic_platforms,
                    advance_stage4_temporal_and_gravity_fields,
                    step_rift_gates,
                    step_kinematic_physics,
                    apply_fighter_pushbox_separation,
                )
                    .chain()
                    .in_set(PhysicsSystems)
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

fn reset_stage4_physics_state(
    mut world_era: ResMut<WorldEra>,
    mut boss_grav: ResMut<BossGravityOverride>,
    mut snow_cp: ResMut<SnowmobileCheckpointState>,
) {
    world_era.reset();
    *boss_grav = BossGravityOverride::default();
    snow_cp.respawn_mounted = false;
}

fn reset_stage4_physics_on_restart_or_switch(
    mut restarts: MessageReader<StageRestartEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    mut world_era: ResMut<WorldEra>,
    mut boss_grav: ResMut<BossGravityOverride>,
    mut snow_cp: ResMut<SnowmobileCheckpointState>,
    mut bodies: Query<&mut KinematicBody, With<Player>>,
) {
    if restarts.read().next().is_some() || switches.read().next().is_some() {
        world_era.reset();
        *boss_grav = BossGravityOverride::default();
        snow_cp.respawn_mounted = false;
        for mut body in &mut bodies {
            body.gravity_sign = 1.0;
            body.gravity_scale = 1.0;
            body.gravity_flip_cooldown = 0.0;
            body.rift_transit = None;
            body.rift_cooldown = 0.0;
            body.rift_ignore_gate = None;
            body.rift_since_exit = RIFT_SINCE_EXIT_NEVER;
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_player_intent_from_actions(
    mut cal: ResMut<GamepadTriggerCalibration>,
    control_cfg: Res<ControlConfig>,
    dpad_cal: Res<DpadCalibration>,
    wizard: Res<DpadWizardState>,
    raw_gp: Res<LiveRawGamepadState>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    gamepads: Query<&Gamepad>,
    mut query: Query<
        (&ActionState<PlayerAction>, &mut PlayerIntent),
        (With<Player>, Without<ManualPlayerIntent>),
    >,
) {
    // Freeze player movement/actions while the 4-step D-Pad calibration wizard is open
    if wizard.active {
        for (_, mut intent) in &mut query {
            intent.move_axis = Vec2::ZERO;
            intent.jump_just_pressed = false;
            intent.jump_held = false;
            intent.jump_just_released = false;
            intent.boost_held = false;
            intent.boost_just_pressed = false;
            intent.guard_held = false;
            intent.guard_just_pressed = false;
            intent.down_just_pressed = false;
            intent.left_just_pressed = false;
            intent.right_just_pressed = false;
            intent.up_just_pressed = false;
            intent.melee_just_pressed = false;
            intent.melee_held = false;
            intent.melee_just_released = false;
            intent.heavy_just_pressed = false;
            intent.heavy_held = false;
            intent.c_stick_axis = Vec2::ZERO;
            intent.c_stick_just_flicked = false;
            intent.special_just_pressed = false;
            intent.special_held = false;
            intent.buster_just_pressed = false;
            intent.buster_held = false;
            intent.taunt_just_pressed = false;
            intent.cycle_diamond_just_pressed = false;
            intent.cycle_diamond_prev_just_pressed = false;
        }
        return;
    }

    // Priority 1: User-calibrated raw D-Pad profile (fixes ANY hardware/OS HID remapping!)
    let mut direct_dpad = if dpad_cal.is_active() {
        dpad_cal.sample_vector(&raw_gp)
    } else {
        Vec2::ZERO
    };
    let mut direct_lt2_active = false;
    let mut direct_rt2_active = false;
    let allow_lt2_shield = matches!(
        control_cfg.shield_mode,
        ShieldButtonMode::LbAndLt | ShieldButtonMode::LtOnly
    );

    for gp in &gamepads {
        if direct_dpad == Vec2::ZERO {
            let mut dx = 0.0_f32;
            let mut dy = 0.0_f32;
            if gp.pressed(GamepadButton::DPadLeft) {
                dx -= 1.0;
            }
            if gp.pressed(GamepadButton::DPadRight) {
                dx += 1.0;
            }
            if gp.pressed(GamepadButton::DPadUp) {
                dy += 1.0;
            }
            if gp.pressed(GamepadButton::DPadDown) {
                dy -= 1.0;
            }
            if dx != 0.0 || dy != 0.0 {
                direct_dpad = Vec2::new(dx, dy);
            } else {
                let dpad_v = gp.dpad();
                if dpad_v.length_squared() > 0.04 {
                    direct_dpad = dpad_v;
                }
            }
        }

        if allow_lt2_shield && !dpad_cal.claims_button(GamepadButton::LeftTrigger2) {
            let lt2 = gp.get(GamepadButton::LeftTrigger2).unwrap_or(0.0);
            if lt2 < 0.15 {
                cal.lt2_calibrated = true;
            }
            if cal.lt2_calibrated && lt2 >= 0.78 {
                direct_lt2_active = true;
            }
        }

        if !dpad_cal.claims_button(GamepadButton::RightTrigger2) {
            let rt2 = gp.get(GamepadButton::RightTrigger2).unwrap_or(0.0);
            if rt2 < 0.15 {
                cal.rt2_calibrated = true;
            }
            if cal.rt2_calibrated && rt2 >= 0.78 {
                direct_rt2_active = true;
            }
        }
    }

    // If calibrated D-Pad claims LB/LeftTrigger, completely suppress LB from activating Shield!
    let lb_claimed_by_dpad = dpad_cal.claims_button(GamepadButton::LeftTrigger);
    let keyboard_guard_held = keys.as_ref().is_some_and(|k| {
        k.pressed(KeyCode::KeyQ) || k.pressed(KeyCode::KeyF) || k.pressed(KeyCode::ControlRight)
    });

    for (actions, mut intent) in &mut query {
        let raw_axis = if direct_dpad != Vec2::ZERO {
            direct_dpad
        } else {
            actions.clamped_axis_pair(&PlayerAction::Move)
        };
        // Apply crisp analog stick deadzone so controller drift never walks or turns on its own
        let axis = Vec2::new(
            if raw_axis.x.abs() >= 0.22 { raw_axis.x } else { 0.0 },
            if raw_axis.y.abs() >= 0.22 { raw_axis.y } else { 0.0 },
        );
        let down_held = axis.y <= -0.72;
        let up_held = axis.y > 0.55;
        let left_held = axis.x < -0.55;
        let right_held = axis.x > 0.55;

        let up_just_pressed = up_held && !intent.prev_up_held;
        let jump_btn_held = actions.pressed(&PlayerAction::Jump);
        let jump_held = jump_btn_held || (control_cfg.tap_jump && up_held);
        let jump_just_pressed = (jump_btn_held && !intent.prev_jump_held)
            || (control_cfg.tap_jump && up_just_pressed);

        // Digital keys/bumpers report 1.0; analog triggers must pass rest-calibration >= 0.78
        let leafwing_boost = actions.pressed(&PlayerAction::SpinDash)
            && actions.clamped_button_value(&PlayerAction::SpinDash) >= 0.85;
        let boost_held = leafwing_boost || direct_rt2_active;

        let leafwing_guard = if lb_claimed_by_dpad {
            keyboard_guard_held
        } else {
            actions.pressed(&PlayerAction::Guard)
        };
        let raw_guard_held = leafwing_guard || direct_lt2_active;

        // Hardware/OS conflict guard: if D-Pad Right AND gamepad Shield both rise on the exact
        // same tick (and Shield wasn't already held to Roll-Dodge), suppress Shield until D-Pad Right releases!
        let dpad_right_pressed = direct_dpad.x > 0.5;
        let dpad_right_rising = dpad_right_pressed && !intent.prev_right_held;
        let guard_rising = raw_guard_held && !intent.prev_guard_held;
        if dpad_right_rising && guard_rising && !keyboard_guard_held {
            cal.dpad_right_shield_lockout = true;
        }
        if !dpad_right_pressed {
            cal.dpad_right_shield_lockout = false;
        }
        let guard_held = if cal.dpad_right_shield_lockout && !keyboard_guard_held {
            false
        } else {
            raw_guard_held
        };

        let melee_held = actions.pressed(&PlayerAction::MeleeAttack);
        let heavy_held = actions.pressed(&PlayerAction::HeavySmash);
        let raw_c_stick = actions.clamped_axis_pair(&PlayerAction::SmashStick);
        let c_stick_active = raw_c_stick.length_squared() >= 0.52 * 0.52;
        let c_stick_axis = if c_stick_active {
            raw_c_stick
        } else {
            Vec2::ZERO
        };
        let special_held = actions.pressed(&PlayerAction::Special);
        let buster_held = actions.pressed(&PlayerAction::Buster);
        let taunt_held = actions.pressed(&PlayerAction::Taunt);
        let cycle_diamond_held = actions.pressed(&PlayerAction::CycleDiamond);
        let cycle_diamond_prev_held = actions.pressed(&PlayerAction::CycleDiamondPrev);

        // Edge-detect strictly inside FixedUpdate so multi-tick render frames can NEVER double-fire an action!
        intent.move_axis = axis;
        intent.jump_just_pressed = jump_just_pressed;
        intent.jump_held = jump_held;
        intent.jump_just_released = !jump_btn_held && intent.prev_jump_held;
        intent.boost_held = boost_held;
        intent.boost_just_pressed = boost_held && !intent.prev_boost_held;
        intent.guard_held = guard_held;
        intent.guard_just_pressed = guard_held && !intent.prev_guard_held;
        intent.down_just_pressed = down_held && !intent.prev_down_held;
        intent.left_just_pressed = left_held && !intent.prev_left_held;
        intent.right_just_pressed = right_held && !intent.prev_right_held;
        intent.up_just_pressed = up_just_pressed;
        intent.melee_just_pressed = melee_held && !intent.prev_melee_held;
        intent.melee_held = melee_held;
        intent.melee_just_released = !melee_held && intent.prev_melee_held;
        intent.heavy_just_pressed = heavy_held && !intent.prev_heavy_held;
        intent.heavy_held = heavy_held;
        intent.c_stick_axis = c_stick_axis;
        intent.c_stick_just_flicked = c_stick_active && !intent.prev_c_stick_active;
        intent.special_just_pressed = special_held && !intent.prev_special_held;
        intent.special_held = special_held;
        intent.buster_just_pressed = buster_held && !intent.prev_buster_held;
        intent.buster_held = buster_held;
        intent.taunt_just_pressed = taunt_held && !intent.prev_taunt_held;
        intent.cycle_diamond_just_pressed = cycle_diamond_held && !intent.prev_cycle_diamond_held;
        intent.cycle_diamond_prev_just_pressed =
            cycle_diamond_prev_held && !intent.prev_cycle_diamond_prev_held;

        intent.prev_down_held = down_held;
        intent.prev_left_held = left_held;
        intent.prev_right_held = right_held;
        intent.prev_up_held = up_held;
        intent.prev_jump_held = jump_btn_held;
        intent.prev_boost_held = boost_held;
        intent.prev_guard_held = guard_held;
        intent.prev_melee_held = melee_held;
        intent.prev_heavy_held = heavy_held;
        intent.prev_c_stick_active = c_stick_active;
        intent.prev_special_held = special_held;
        intent.prev_buster_held = buster_held;
        intent.prev_taunt_held = taunt_held;
        intent.prev_cycle_diamond_held = cycle_diamond_held;
        intent.prev_cycle_diamond_prev_held = cycle_diamond_prev_held;
    }
}

/// Advances oscillating [`MovingPlatform`] entities deterministically, carries grounded riders
/// by the exact per-tick `(delta_x, delta_y)`, and sweeps foot AABBs against upward-moving
/// surfaces so fast vertical lifts NEVER tunnel through a fighter's feet!
#[allow(clippy::type_complexity)]
fn advance_moving_platforms(
    fixed_time: Res<Time<Fixed>>,
    config: Res<PhysicsConfig>,
    mut platforms: Query<(
        &mut MovingPlatform,
        &mut OneWayPlatform,
        Option<&mut Transform>,
    )>,
    mut riders: Query<
        (&mut KinematicBody, Option<&mut Transform>),
        (Without<MovingPlatform>, Without<BreakableWall>),
    >,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let mut moved: Vec<(OneWayPlatform, OneWayPlatform, Vec2)> = Vec::new();
    for (mut mp, mut plat, maybe_tf) in &mut platforms {
        let prev_plat = *plat;
        let prev = plat.center;
        mp.phase += mp.speed * dt;
        let next = mp.current_center();
        let delta = next - prev;
        mp.last_delta = delta;
        plat.center = next;
        if let Some(mut tf) = maybe_tf {
            tf.translation.x = next.x;
            tf.translation.y = next.y;
        }
        moved.push((prev_plat, *plat, delta));
    }

    if moved.is_empty() {
        return;
    }

    for (mut body, mut maybe_tf) in &mut riders {
        if body.is_gravity_inverted() {
            continue;
        }
        let feet_y = body.feet_y();
        let hx = body.half_extents.x * 0.85;
        for &(prev_plat, next_plat, delta) in &moved {
            let prev_top = prev_plat.top_y();
            let next_top = next_plat.top_y();
            let min_x = prev_plat.min_x().min(next_plat.min_x());
            let max_x = prev_plat.max_x().max(next_plat.max_x());
            let on_x = body.position.x + hx >= min_x && body.position.x - hx <= max_x;
            if !on_x {
                continue;
            }
            if body.state == MovementState::Grounded {
                if (feet_y - prev_top).abs() <= 6.5 + delta.y.abs() {
                    body.position += delta;
                    if delta.y > 0.0 {
                        let min_y = next_top + body.half_extents.y;
                        if body.position.y < min_y {
                            body.position.y = min_y;
                        }
                    }
                    if let Some(ref mut tf) = maybe_tf {
                        tf.translation.x = body.position.x;
                        tf.translation.y = body.position.y;
                    }
                    break;
                }
            } else if delta.y > 0.0 && body.drop_through_timer <= 0.0 {
                // Swept upward foot intercept: catch airborne/descending riders before the rising
                // platform surface can sweep past their feet!
                let lift_vy = delta.y / dt;
                let swept_feet_low = feet_y + body.velocity.y.min(0.0) * dt;
                let swept_feet_high = feet_y;
                if body.velocity.y <= lift_vy + 25.0
                    && swept_feet_high >= prev_top - 4.0
                    && swept_feet_low <= next_top + 2.5
                {
                    body.position.x += delta.x;
                    body.position.y = next_top + body.half_extents.y;
                    body.velocity.y = 0.0;
                    body.ground_speed = body.velocity.x;
                    body.ground_normal = Vec2::Y;
                    body.state = MovementState::Grounded;
                    body.on_one_way = true;
                    body.coyote_timer = config.coyote_time;
                    body.air_jumps_remaining = 1;
                    if let Some(ref mut tf) = maybe_tf {
                        tf.translation.x = body.position.x;
                        tf.translation.y = body.position.y;
                    }
                    break;
                }
            }
        }
    }
}

/// Advances cyclic [`WindZone`] timers and rising [`ElevatorShaft`] combat lifts
/// deterministically at 60 Hz, carrying grounded fighters by exact `dy` and sweeping
/// airborne/falling foot AABBs so fast upward lifts NEVER tunnel through feet!
#[allow(clippy::type_complexity)]
fn advance_wind_zones_and_elevators(
    fixed_time: Res<Time<Fixed>>,
    config: Res<PhysicsConfig>,
    mut wind_zones: Query<&mut WindZone>,
    mut shafts: Query<(
        Entity,
        &mut ElevatorShaft,
        Option<&mut SolidRect>,
        Option<&mut OneWayPlatform>,
        Option<&mut Transform>,
    )>,
    mut deck_children: Query<
        (&ElevatorDeckChild, &mut OneWayPlatform, Option<&mut Transform>),
        Without<ElevatorShaft>,
    >,
    mut riders: Query<
        (&mut KinematicBody, Option<&mut Transform>, Has<Player>),
        (
            Without<ElevatorShaft>,
            Without<ElevatorDeckChild>,
            Without<BreakableWall>,
        ),
    >,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    for mut wz in &mut wind_zones {
        if wz.on_secs > 0.0 && wz.off_secs > 0.0 {
            let cycle = wz.cycle_secs();
            wz.timer = (wz.timer + dt).rem_euclid(cycle);
        }
    }

    // Collect player positions so stepping onto an idle ElevatorShaft activates the ascent!
    let player_feet: Vec<(f32, f32)> = riders
        .iter()
        .filter_map(|(b, _, is_p)| {
            if is_p && b.state == MovementState::Grounded {
                Some((b.position.x, b.feet_y()))
            } else {
                None
            }
        })
        .collect();

    // Tuple: (min_x, max_x, prev_top, next_top, dy, is_one_way)
    let mut moved_surfaces: Vec<(f32, f32, f32, f32, f32, bool)> = Vec::new();
    let mut shaft_heights: Vec<(Entity, f32, f32, f32)> = Vec::new();

    for (shaft_entity, mut shaft, mut maybe_solid, mut maybe_oneway, maybe_tf) in &mut shafts {
        let (min_x, max_x, cur_top, thickness, is_one_way) = if let Some(ref rect) = maybe_solid {
            (
                rect.min().x,
                rect.max().x,
                rect.max().y,
                rect.half_extents.y * 2.0,
                false,
            )
        } else if let Some(ref plat) = maybe_oneway {
            (plat.min_x(), plat.max_x(), plat.top_y(), plat.thickness, true)
        } else {
            (
                shaft.center_x - shaft.width * 0.5,
                shaft.center_x + shaft.width * 0.5,
                shaft.current_y,
                16.0,
                false,
            )
        };

        if !shaft.active && !shaft.completed {
            for &(px, pfy) in &player_feet {
                let on_x = px >= min_x - 6.0 && px <= max_x + 6.0;
                let on_y = (pfy - cur_top).abs() <= 10.0;
                if on_x && on_y {
                    shaft.active = true;
                    break;
                }
            }
        }

        if shaft.active && !shaft.completed {
            let prev_top = cur_top;
            let prev_y = shaft.current_y;
            shaft.current_y = (shaft.current_y + shaft.speed * dt).min(shaft.end_y);
            if shaft.current_y >= shaft.end_y - 0.01 {
                shaft.current_y = shaft.end_y;
                shaft.completed = true;
            }
            let dy = shaft.current_y - prev_y;
            shaft.last_dy = dy;
            let next_center_y = shaft.current_y - thickness * 0.5;
            if let Some(ref mut rect) = maybe_solid {
                rect.center.y = next_center_y;
            }
            if let Some(ref mut plat) = maybe_oneway {
                plat.center.y = next_center_y;
            }
            if let Some(mut tf) = maybe_tf {
                tf.translation.y = next_center_y;
            }
            if dy.abs() > 1e-5 {
                moved_surfaces.push((min_x, max_x, prev_top, shaft.current_y, dy, is_one_way));
                shaft_heights.push((shaft_entity, shaft.center_x, shaft.current_y, dy));
            }
        } else {
            shaft.last_dy = 0.0;
        }
    }

    // Sync upper multi-platform combat shelves attached to each rising ElevatorShaft
    if !shaft_heights.is_empty() {
        for (child, mut plat, maybe_tf) in &mut deck_children {
            if let Some(&(_, cx, cur_y, dy)) = shaft_heights
                .iter()
                .find(|&&(e, _, _, _)| e == child.shaft_entity)
            {
                let prev_top = plat.top_y();
                plat.center.x = cx + child.local_offset.x;
                plat.center.y = cur_y + child.local_offset.y - plat.thickness * 0.5;
                if let Some(mut tf) = maybe_tf {
                    tf.translation.x = plat.center.x;
                    tf.translation.y = plat.center.y;
                }
                moved_surfaces.push((plat.min_x(), plat.max_x(), prev_top, plat.top_y(), dy, true));
            }
        }
    }

    if moved_surfaces.is_empty() {
        return;
    }

    for (mut body, mut maybe_tf, _) in &mut riders {
        if body.is_gravity_inverted() {
            continue;
        }
        let feet_y = body.feet_y();
        let hx = body.half_extents.x * 0.85;
        for &(min_x, max_x, prev_top, next_top, dy, is_one_way) in &moved_surfaces {
            let on_x = body.position.x + hx >= min_x && body.position.x - hx <= max_x;
            if !on_x {
                continue;
            }
            if body.state == MovementState::Grounded {
                if (feet_y - prev_top).abs() <= 7.5 + dy.abs() {
                    body.position.y += dy;
                    if dy > 0.0 {
                        let min_y = next_top + body.half_extents.y;
                        if body.position.y < min_y {
                            body.position.y = min_y;
                        }
                    }
                    body.on_one_way = is_one_way;
                    if let Some(ref mut tf) = maybe_tf {
                        tf.translation.y = body.position.y;
                    }
                    break;
                }
            } else if dy > 0.0 && (!is_one_way || body.drop_through_timer <= 0.0) {
                // Swept upward elevator catch: solid elevator decks NEVER let feet tunnel through
                // even during fast ascents, downward aerials, or landing transitions!
                let lift_vy = dy / dt;
                let swept_feet_low = feet_y + body.velocity.y.min(0.0) * dt;
                let swept_feet_high = feet_y;
                if body.velocity.y <= lift_vy + 35.0
                    && swept_feet_high >= prev_top - 6.0
                    && swept_feet_low <= next_top + 3.0
                {
                    body.position.y = next_top + body.half_extents.y;
                    body.velocity.y = 0.0;
                    body.ground_speed = body.velocity.x;
                    body.ground_normal = Vec2::Y;
                    body.state = MovementState::Grounded;
                    body.on_one_way = is_one_way;
                    body.coyote_timer = config.coyote_time;
                    body.air_jumps_remaining = 1;
                    if let Some(ref mut tf) = maybe_tf {
                        tf.translation.y = body.position.y;
                    }
                    break;
                }
            }
        }
    }
}

/// Advances Stage 2 [`CollapsingPlatform`] ice ledges, Stage 3 [`ArenaTransitHazard`] sky-shuttle
/// flyby timings/roofs, and Stage 4 [`DynamicBossPlatform`] shifting boss arena formations
/// deterministically inside 60 Hz `FixedUpdate`.
#[allow(clippy::type_complexity)]
fn advance_collapsing_and_dynamic_platforms(
    fixed_time: Res<Time<Fixed>>,
    mut collapsing_q: Query<
        (&mut CollapsingPlatform, &OneWayPlatform),
        (Without<DynamicBossPlatform>, Without<ArenaTransitHazard>),
    >,
    mut dynamic_q: Query<
        (&mut DynamicBossPlatform, &mut OneWayPlatform, Option<&mut Transform>),
        (Without<CollapsingPlatform>, Without<ArenaTransitHazard>),
    >,
    mut transit_q: Query<
        (
            &mut ArenaTransitHazard,
            Option<&mut OneWayPlatform>,
            Option<&mut Transform>,
        ),
        (Without<CollapsingPlatform>, Without<DynamicBossPlatform>),
    >,
    mut riders: Query<
        (&mut KinematicBody, Option<&mut Transform>),
        (
            Without<BreakableWall>,
            Without<DynamicBossPlatform>,
            Without<ArenaTransitHazard>,
        ),
    >,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    // 1. Stage 2 Collapsing Ice Ledges: shatter 0.85s after any fighter stands on them, reform 3.0s later!
    let mut newly_broken_spans: Vec<(f32, f32, f32)> = Vec::new();
    for (mut ledge, plat) in &mut collapsing_q {
        match ledge.state {
            CollapsingPlatformState::Intact => {
                let top = plat.top_y();
                let min_x = plat.min_x();
                let max_x = plat.max_x();
                let stepped_on = riders.iter().any(|(b, _)| {
                    b.state == MovementState::Grounded
                        && !b.is_gravity_inverted()
                        && (b.feet_y() - top).abs() <= 6.5
                        && b.position.x + b.half_extents.x * 0.85 >= min_x
                        && b.position.x - b.half_extents.x * 0.85 <= max_x
                });
                if stepped_on {
                    ledge.state = CollapsingPlatformState::Cracking {
                        remaining: ledge.break_delay,
                    };
                }
            }
            CollapsingPlatformState::Cracking { mut remaining } => {
                remaining -= dt;
                if remaining <= 0.0 {
                    ledge.state = CollapsingPlatformState::Broken {
                        respawn_remaining: ledge.reform_delay,
                    };
                    newly_broken_spans.push((plat.min_x(), plat.max_x(), plat.top_y()));
                } else {
                    ledge.state = CollapsingPlatformState::Cracking { remaining };
                }
            }
            CollapsingPlatformState::Broken {
                mut respawn_remaining,
            } => {
                respawn_remaining -= dt;
                if respawn_remaining <= 0.0 {
                    ledge.state = CollapsingPlatformState::Intact;
                } else {
                    ledge.state = CollapsingPlatformState::Broken { respawn_remaining };
                }
            }
        }
    }

    // 2. Stage 4 Architect Dynamic Shifting Arena Platforms (glide to phase formation + 0.75s wireframe cycle!)
    // Tuple: (min_x, max_x, prev_top, prev_bottom, delta)
    let mut moved_dynamic: Vec<(f32, f32, f32, f32, Vec2)> = Vec::new();
    for (mut dyn_plat, mut plat, maybe_tf) in &mut dynamic_q {
        let prev_center = plat.center;
        let prev_top = plat.top_y();
        let prev_bottom = plat.center.y - plat.thickness * 0.5;
        let mut target = dyn_plat.target_for_phase(dyn_plat.active_boss_phase);
        if dyn_plat.active_boss_phase >= 3 {
            dyn_plat.drift_phase += dt * 1.45;
            target.x += dyn_plat.drift_phase.sin() * 28.0;
            target.y += (dyn_plat.drift_phase * 1.3).cos() * 14.0;
        }
        let to_target = target - prev_center;
        let step_dist = dyn_plat.glide_speed * dt;
        let next_center = if to_target.length() <= step_dist {
            target
        } else {
            prev_center + to_target.normalize_or_zero() * step_dist
        };
        let delta = next_center - prev_center;
        dyn_plat.last_delta = delta;
        plat.center = next_center;
        if let Some(mut tf) = maybe_tf {
            tf.translation.x = next_center.x;
            tf.translation.y = next_center.y;
        }

        match dyn_plat.state {
            DynamicPlatformPhase::Solid => {
                if delta.length_squared() > 1e-6 {
                    moved_dynamic.push((plat.min_x(), plat.max_x(), prev_top, prev_bottom, delta));
                }
                dyn_plat.cycle_timer -= dt;
                if dyn_plat.cycle_timer <= 0.0 {
                    dyn_plat.state = DynamicPlatformPhase::TelegraphDespawn {
                        remaining: dyn_plat.telegraph_secs,
                    };
                }
            }
            DynamicPlatformPhase::TelegraphDespawn { mut remaining } => {
                if delta.length_squared() > 1e-6 {
                    moved_dynamic.push((plat.min_x(), plat.max_x(), prev_top, prev_bottom, delta));
                }
                remaining -= dt;
                if remaining <= 0.0 {
                    dyn_plat.state = DynamicPlatformPhase::PhasedOut {
                        remaining: dyn_plat.phased_out_secs,
                    };
                    newly_broken_spans.push((plat.min_x(), plat.max_x(), plat.top_y()));
                } else {
                    dyn_plat.state = DynamicPlatformPhase::TelegraphDespawn { remaining };
                }
            }
            DynamicPlatformPhase::PhasedOut { mut remaining } => {
                remaining -= dt;
                if remaining <= 0.0 {
                    dyn_plat.state = DynamicPlatformPhase::Solid;
                    dyn_plat.cycle_timer = dyn_plat.solid_secs;
                } else {
                    dyn_plat.state = DynamicPlatformPhase::PhasedOut { remaining };
                }
            }
        }
    }

    // 3. Stage 3 ArenaTransitHazard Sky-Shuttle Flyby (1.2s amber lane telegraph -> high-speed streak!)
    let mut moved_shuttles: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (mut hazard, maybe_plat, maybe_tf) in &mut transit_q {
        hazard.last_delta_x = 0.0;
        match hazard.phase {
            TransitHazardPhase::Idle { mut remaining } => {
                remaining -= dt;
                if remaining <= 0.0 {
                    hazard.phase = TransitHazardPhase::Telegraph {
                        remaining: hazard.telegraph_secs,
                    };
                } else {
                    hazard.phase = TransitHazardPhase::Idle { remaining };
                }
            }
            TransitHazardPhase::Telegraph { mut remaining } => {
                remaining -= dt;
                if remaining <= 0.0 {
                    let start_x = if hazard.dir > 0.0 {
                        hazard.min_x - hazard.shuttle_half_size.x
                    } else {
                        hazard.max_x + hazard.shuttle_half_size.x
                    };
                    hazard.phase = TransitHazardPhase::Sweeping { shuttle_x: start_x };
                    if let Some(mut plat) = maybe_plat {
                        plat.center = Vec2::new(start_x, hazard.roof_top_y() - plat.thickness * 0.5);
                    }
                    if let Some(mut tf) = maybe_tf {
                        tf.translation.x = start_x;
                        tf.translation.y = hazard.lane_y;
                    }
                } else {
                    hazard.phase = TransitHazardPhase::Telegraph { remaining };
                }
            }
            TransitHazardPhase::Sweeping { shuttle_x } => {
                let dx = hazard.dir * hazard.speed * dt;
                let next_x = shuttle_x + dx;
                hazard.last_delta_x = dx;
                let prev_min_x = shuttle_x - hazard.shuttle_half_size.x;
                let prev_max_x = shuttle_x + hazard.shuttle_half_size.x;
                let finished = (hazard.dir > 0.0 && next_x > hazard.max_x + hazard.shuttle_half_size.x + 24.0)
                    || (hazard.dir < 0.0 && next_x < hazard.min_x - hazard.shuttle_half_size.x - 24.0);
                if finished {
                    hazard.dir = -hazard.dir;
                    hazard.phase = TransitHazardPhase::Idle {
                        remaining: hazard.idle_secs,
                    };
                } else {
                    hazard.phase = TransitHazardPhase::Sweeping { shuttle_x: next_x };
                    moved_shuttles.push((prev_min_x, prev_max_x, hazard.roof_top_y(), dx));
                    if let Some(mut plat) = maybe_plat {
                        plat.center = Vec2::new(next_x, hazard.roof_top_y() - plat.thickness * 0.5);
                    }
                    if let Some(mut tf) = maybe_tf {
                        tf.translation.x = next_x;
                        tf.translation.y = hazard.lane_y;
                    }
                }
            }
        }
    }

    if newly_broken_spans.is_empty() && moved_dynamic.is_empty() && moved_shuttles.is_empty() {
        return;
    }

    for (mut body, mut maybe_tf) in &mut riders {
        if body.levitating {
            continue;
        }
        // Detach grounded riders when their collapsing/phased-out platform vanishes beneath them
        if body.state == MovementState::Grounded && body.on_one_way {
            let feet_y = body.feet_y();
            for &(min_x, max_x, top_y) in &newly_broken_spans {
                if (feet_y - top_y).abs() <= 8.0
                    && body.position.x + body.half_extents.x >= min_x
                    && body.position.x - body.half_extents.x <= max_x
                {
                    body.state = MovementState::Airborne;
                    body.on_one_way = false;
                    break;
                }
            }
        }

        // Carry grounded riders along gliding Architect DynamicBossPlatforms
        if body.state == MovementState::Grounded {
            let hx = body.half_extents.x * 0.85;
            for &(min_x, max_x, prev_top, prev_bottom, delta) in &moved_dynamic {
                let on_x = body.position.x + hx >= min_x && body.position.x - hx <= max_x;
                let on_y = if body.is_gravity_inverted() {
                    ((body.position.y + body.half_extents.y) - prev_bottom).abs()
                        <= 8.0 + delta.y.abs()
                } else {
                    (body.feet_y() - prev_top).abs() <= 8.0 + delta.y.abs()
                };
                if on_x && on_y {
                    body.position += delta;
                    if let Some(ref mut tf) = maybe_tf {
                        tf.translation.x = body.position.x;
                        tf.translation.y = body.position.y;
                    }
                    break;
                }
            }

            // Carry grounded riders standing on top of a streaking Stage 3 Sky-Shuttle roof!
            if !body.is_gravity_inverted() {
                for &(min_x, max_x, roof_y, dx) in &moved_shuttles {
                    if (body.feet_y() - roof_y).abs() <= 7.0
                        && body.position.x + hx >= min_x
                        && body.position.x - hx <= max_x
                    {
                        body.position.x += dx;
                        if let Some(ref mut tf) = maybe_tf {
                            tf.translation.x = body.position.x;
                        }
                        break;
                    }
                }
            }
        }
    }
}

/// Advances Stage 4 (*AEGIS PRIME*) deterministic 60 Hz mechanics:
/// - [`WorldEra`] flash/cooldown timers & [`ChronoBell`] ring timers
/// - Automatic [`TemporalPulseZone`] rhythmic `3.0s` era flips with `0.8s` countdown telegraph
/// - [`GravityFlipGate`] ceiling-run gravity inversions (`+1.0` <-> `-1.0`)
/// - [`LowGZone`] & [`BossGravityOverride`] low-gravity scaling (`0.48x` / `0.55x`)
/// - Temporary [`SingularityWell`] lifetime expiry
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn advance_stage4_temporal_and_gravity_fields(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut world_era: ResMut<WorldEra>,
    boss_grav: Res<BossGravityOverride>,
    mut bells: Query<&mut ChronoBell>,
    mut pulse_zones: Query<&mut TemporalPulseZone>,
    flip_gates: Query<&GravityFlipGate>,
    low_g_zones: Query<&LowGZone>,
    mut singularities: Query<(Entity, &mut SingularityWell)>,
    mut bodies: Query<
        (Entity, &mut KinematicBody, Has<Player>),
        Without<BreakableWall>,
    >,
    mut movement_events: MessageWriter<MovementEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    world_era.shift_flash_timer = (world_era.shift_flash_timer - dt).max(0.0);
    world_era.shift_cooldown = (world_era.shift_cooldown - dt).max(0.0);
    world_era.pulse_countdown = None;

    for mut bell in &mut bells {
        bell.cooldown = (bell.cooldown - dt).max(0.0);
        bell.ring_anim_timer = (bell.ring_anim_timer - dt).max(0.0);
    }

    for (well_e, mut well) in &mut singularities {
        well.overcharge_cooldown = (well.overcharge_cooldown - dt).max(0.0);
        well.surge_timer = (well.surge_timer - dt).max(0.0);
        well.flare_timer = (well.flare_timer - dt).max(0.0);
        if let Some(ref mut life) = well.temp_lifetime {
            *life -= dt;
            if *life <= 0.0 {
                commands.entity(well_e).despawn();
            }
        }
    }

    let has_low_g_volumes = !low_g_zones.is_empty() || boss_grav.low_g_scale.is_some();
    let mut player_snapshots: Vec<(Entity, Vec2, Vec2)> = Vec::new();

    for (entity, mut body, is_player) in &mut bodies {
        body.gravity_flip_cooldown = (body.gravity_flip_cooldown - dt).max(0.0);

        if is_player {
            player_snapshots.push((entity, body.position, body.half_extents));
            if body.gravity_flip_cooldown <= 0.0 {
                for gate in &flip_gates {
                    if gate.overlaps(body.position, body.half_extents) {
                        let desired = if gate.target_sign.abs() < 0.1 {
                            -body.gravity_sign
                        } else if gate.target_sign < 0.0 {
                            -1.0
                        } else {
                            1.0
                        };
                        if (desired - body.gravity_sign).abs() > 0.5 {
                            body.gravity_sign = desired;
                            body.gravity_flip_cooldown = 0.42;
                            body.state = MovementState::Airborne;
                            body.on_one_way = false;
                            body.on_ice = false;
                            body.coyote_timer = 0.0;
                            body.ground_normal = Vec2::new(0.0, desired);
                            body.visual_angle = 0.0;
                            body.velocity.y = -desired * 135.0;
                            movement_events.write(MovementEvent {
                                entity,
                                kind: MovementFxKind::GravityFlip,
                                pos: body.position,
                                dir: Vec2::new(0.0, -desired),
                            });
                            break;
                        }
                    }
                }
            }
        }

        if has_low_g_volumes {
            let mut scale = boss_grav.low_g_scale.unwrap_or(1.0);
            for lg in &low_g_zones {
                if lg.overlaps(body.position, body.half_extents) {
                    scale = scale.min(lg.gravity_scale);
                }
            }
            body.gravity_scale = scale;
        }
    }

    // Advance rhythmic TemporalPulseZones whenever Levy is inside one!
    for mut zone in &mut pulse_zones {
        let player_in = player_snapshots
            .iter()
            .find(|&&(_, pos, half)| zone.overlaps(pos, half))
            .copied();
        if let Some((p_entity, p_pos, _)) = player_in {
            zone.timer += dt;
            let remaining = (zone.period_secs - zone.timer).max(0.0);
            if remaining <= zone.telegraph_secs {
                world_era.pulse_countdown = Some(remaining);
            }
            if zone.timer >= zone.period_secs {
                zone.timer -= zone.period_secs;
                world_era.toggle();
                movement_events.write(MovementEvent {
                    entity: p_entity,
                    kind: MovementFxKind::EraShift,
                    pos: p_pos,
                    dir: Vec2::Y,
                });
            }
        }
    }
}

/// Whether a body is mid-dash: a Plasma Blitz / Volt Blink, an air dodge or a ground roll.
fn is_dashing(
    attack: Option<&AttackState>,
    air_dodge: Option<&AirDodgeState>,
    ground_dodge: Option<&GroundDodgeState>,
) -> bool {
    attack.is_some_and(|a| {
        a.active_move == Some(crate::combat::AttackKind::SideSpecial) && a.active_timer > 0.0
    }) || air_dodge.is_some_and(|d| d.active_timer > 0.0)
        || ground_dodge.is_some_and(GroundDodgeState::is_active)
}

/// Whether touching `gate`, whose role in its pair is `role`, pulls the body in this tick.
/// - The arrival ring of a one-way pair ([`RiftGateRole::Exit`]) never does, nor does a gate
///   without a usable partner.
/// - A one-way entry does as soon as the body's collider touches its disc.
/// - A two-way gate wants a deliberate entry: the body's center must be inside the disc, it must
///   not be moving away from the gate's center, and it must not be mid-dash, so grazing the rim
///   or blitzing through it does nothing.
fn rift_gate_takes(gate: &RiftGate, role: RiftGateRole, body: &KinematicBody, dashing: bool) -> bool {
    if !gate.overlaps(body.position, body.half_extents) {
        return false;
    }
    match role {
        RiftGateRole::Entry => true,
        RiftGateRole::TwoWay => {
            let to_center = gate.center - body.position;
            to_center.length_squared() <= gate.radius * gate.radius
                && body.velocity.dot(to_center) >= 0.0
                && !dashing
        }
        RiftGateRole::Exit | RiftGateRole::Inert => false,
    }
}

/// Paired [`RiftGate`] portals, deterministic at 60 Hz:
/// - Levy (bodies with [`PlayerIntent`] only) touching a gate that can take him (see
///   [`rift_gate_takes`]) is pulled in, unless he is in hitstun, respawning, riding the
///   snowmobile, or still on re-entry cooldown. A stun stops the pull, so a knockback never
///   flings him through a portal; once the pull has him, the rift's i-frames beat any hit.
/// - For [`RIFT_TRANSIT_SECS`] he is held inside it (no gravity, no input), drawn to its center.
/// - He is then placed just outside the partner gate along its exit direction and launched at
///   its exit speed, airborne with his double jump refreshed, facing the way he is fired (away
///   from the gate he entered when fired straight up, and always away from it for a two-way
///   pair). For [`RIFT_REENTRY_COOLDOWN_SECS`] ([`RIFT_TWO_WAY_REARM_SECS`] after a two-way trip)
///   no gate captures him, and the gate he left never does until he has cleared it, so a pair
///   can't bounce him back and forth.
#[allow(clippy::type_complexity)]
fn step_rift_gates(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    world_era: Res<WorldEra>,
    gates_q: Query<(Entity, &RiftGate)>,
    solids_q: Query<(&SolidRect, Option<&PhaseEra>)>,
    mut bodies: Query<
        (
            Entity,
            &mut KinematicBody,
            &mut Transform,
            Has<PlayerIntent>,
            Option<&SnowmobileRider>,
            (
                Option<&Hitstop>,
                Option<&Hitstun>,
                Option<&PlayerRespawnState>,
                Option<&crate::combat::Invulnerable>,
            ),
            (
                Option<&AttackState>,
                Option<&AirDodgeState>,
                Option<&GroundDodgeState>,
            ),
        ),
        Without<BreakableWall>,
    >,
    mut movement_events: MessageWriter<MovementEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    // Sorted so pairing and capture never depend on query iteration order.
    let mut gates: Vec<(Entity, RiftGate)> = gates_q.iter().map(|(e, g)| (e, *g)).collect();
    gates.sort_by_key(|&(e, _)| e);

    for (
        entity,
        mut body,
        mut tf,
        is_player,
        rider,
        (hitstop, hitstun, respawn, invuln),
        (attack, air_dodge, ground_dodge),
    ) in &mut bodies
    {
        if !is_player {
            continue;
        }
        if hitstop.is_some_and(Hitstop::is_active) {
            continue;
        }
        if respawn.is_some_and(|r| r.active) {
            body.rift_transit = None;
            body.rift_ignore_gate = None;
            continue;
        }
        body.rift_cooldown = (body.rift_cooldown - dt).max(0.0);
        body.rift_since_exit = (body.rift_since_exit + dt).min(RIFT_SINCE_EXIT_NEVER);

        if let Some(mut transit) = body.rift_transit {
            if !gates.iter().any(|&(e, _)| e == transit.exit_gate) {
                // The exit gate is gone (stage switch / reload): drop out where he is.
                body.rift_transit = None;
                continue;
            }
            transit.elapsed += dt;
            if transit.elapsed + 1e-4 >= RIFT_TRANSIT_SECS {
                let exit = transit.exit;
                // A one-way pair comes out of its `exit_only` gate; anything else is two-way
                // (the gate he went into could take him, so it is never the exit-only one).
                let two_way = !exit.exit_only;
                let mut pos = exit.exit_position(body.half_extents);
                let solids: Vec<SolidRect> = solids_q
                    .iter()
                    .filter(|(_, era)| {
                        era.copied()
                            .unwrap_or(PhaseEra::Both)
                            .is_solid_in(world_era.active)
                    })
                    .map(|(rect, _)| *rect)
                    .collect();
                pos = geometry::eject_body_from_solids(pos, body.half_extents, &solids).0;
                let launch = exit.exit_velocity();
                body.position = pos;
                body.velocity = launch;
                body.ground_speed = launch.x;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
                body.on_ice = false;
                body.coyote_timer = 0.0;
                body.jump_cut_applied = true;
                body.wall_jump_lock_timer = 0.0;
                body.wall_coyote_timer = 0.0;
                body.ground_normal = Vec2::new(0.0, body.gravity_sign.signum());
                body.visual_angle = 0.0;
                body.air_jumps_remaining = 1;
                let away_from_entry = exit.center.x - transit.entry_center.x;
                if two_way && away_from_entry.abs() > 1.0 {
                    body.facing = away_from_entry.signum();
                } else if exit.exit_dir.x.abs() > 0.1 {
                    body.facing = exit.exit_dir.x.signum();
                } else if away_from_entry.abs() > 1.0 {
                    body.facing = away_from_entry.signum();
                }
                body.rift_transit = None;
                body.rift_cooldown = if two_way {
                    RIFT_TWO_WAY_REARM_SECS
                } else {
                    RIFT_REENTRY_COOLDOWN_SECS
                };
                body.rift_ignore_gate = Some(transit.exit_gate);
                body.rift_since_exit = 0.0;
                movement_events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::RiftExit,
                    pos: exit.center,
                    dir: exit.exit_dir,
                });
            } else {
                let pull = 1.0 - (1.0 - transit.progress()).powi(2);
                body.position = transit.entry_from.lerp(transit.entry_center, pull);
                body.velocity = Vec2::ZERO;
                body.ground_speed = 0.0;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
                body.rift_transit = Some(transit);
            }
            tf.translation.x = body.position.x;
            tf.translation.y = body.position.y;
            continue;
        }

        // The gate he last came out of is forgotten once he has cleared it.
        if let Some(left) = body.rift_ignore_gate {
            let still_inside = gates
                .iter()
                .find(|&&(e, _)| e == left)
                .is_some_and(|(_, g)| g.overlaps(body.position, body.half_extents));
            if !still_inside && body.rift_cooldown <= 0.0 {
                body.rift_ignore_gate = None;
            }
        }

        let can_enter = body.rift_cooldown <= 0.0
            && !hitstun.is_some_and(Hitstun::is_active)
            && !rider.is_some_and(|r| r.mounted)
            && !body.levitating
            && !matches!(body.state, MovementState::LoopLocked { .. });
        if !can_enter {
            continue;
        }
        let dashing = is_dashing(attack, air_dodge, ground_dodge);

        // The closest gate that takes him pulls him in.
        let mut capture: Option<(RiftGate, Entity, RiftGate)> = None;
        let mut best_dist = f32::INFINITY;
        for &(gate_e, gate) in &gates {
            if Some(gate_e) == body.rift_ignore_gate {
                continue;
            }
            let Some(&(partner_e, partner)) = gates
                .iter()
                .find(|&&(e, g)| e != gate_e && g.link_id == gate.link_id)
            else {
                continue;
            };
            if !rift_gate_takes(&gate, gate.role(Some(&partner)), &body, dashing) {
                continue;
            }
            let dist = gate.center.distance_squared(body.position);
            if dist < best_dist {
                best_dist = dist;
                capture = Some((gate, partner_e, partner));
            }
        }
        let Some((gate, partner_e, partner)) = capture else {
            continue;
        };

        body.rift_transit = Some(RiftTransit {
            elapsed: 0.0,
            entry_from: body.position,
            entry_center: gate.center,
            exit_gate: partner_e,
            exit: partner,
        });
        body.rift_ignore_gate = None;
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        body.state = MovementState::Airborne;
        body.on_one_way = false;
        body.on_ice = false;
        // Untouchable inside the rift (never shortens longer i-frames he already has).
        if !invuln.is_some_and(crate::combat::Invulnerable::is_active) {
            commands
                .entity(entity)
                .insert(crate::combat::Invulnerable::new(RIFT_TRANSIT_SECS + 0.05));
        }
        movement_events.write(MovementEvent {
            entity,
            kind: MovementFxKind::RiftEnter,
            pos: gate.center,
            dir: (gate.center - body.position).normalize_or(Vec2::Y),
        });
    }
}

#[allow(clippy::type_complexity)]
#[derive(SystemParam)]
pub struct PhysicsWorldGeometry<'w, 's> {
    solids_q: Query<
        'w,
        's,
        (
            &'static SolidRect,
            Has<IceSurface>,
            Option<&'static PhaseEra>,
            Has<LockdownBarrier>,
        ),
    >,
    slopes_q: Query<'w, 's, (&'static SlopeSegment, Has<IceSurface>, Option<&'static PhaseEra>)>,
    one_ways_q: Query<
        'w,
        's,
        (
            &'static OneWayPlatform,
            Option<&'static PhaseEra>,
            Option<&'static CollapsingPlatform>,
            Option<&'static DynamicBossPlatform>,
            Option<&'static ArenaTransitHazard>,
        ),
    >,
    boost_pads_q: Query<'w, 's, &'static BoostPad>,
    jump_pads_q: Query<'w, 's, &'static JumpPad>,
    wind_zones_q: Query<'w, 's, &'static WindZone>,
    mag_rails_q: Query<'w, 's, &'static MagRail>,
    singularities_q: Query<'w, 's, &'static SingularityWell>,
    loops_q: Query<'w, 's, &'static LoopSpline>,
}

/// Executes one deterministic `FixedUpdate` kinematic simulation step for all bodies.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn step_kinematic_physics(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    config: Res<PhysicsConfig>,
    mut world_era: ResMut<WorldEra>,
    comms: Option<Res<crate::story::StoryCommsState>>,
    world_geom: PhysicsWorldGeometry,
    mut bodies: Query<
        (
            Entity,
            &mut KinematicBody,
            &mut Transform,
            Option<&PlayerIntent>,
            Option<&mut SnowmobileRider>,
            (
                Option<&AttackState>,
                Option<&PlayerRespawnState>,
                Option<&Hitstop>,
                Option<&Hitstun>,
                Option<&ShieldState>,
                Option<&AirDodgeState>,
                Option<&GroundDodgeState>,
                Option<&SmashChargeState>,
                Option<&CounterStance>,
                Option<&MeteorDiveState>,
            ),
        ),
        Without<BreakableWall>,
    >,
    mut movement_events: MessageWriter<MovementEvent>,
    mut wall_slam_events: MessageWriter<WallSlamKillEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let active_era = world_era.active;
    let just_shifted_era = world_era.just_shifted;

    let mut solids: Vec<SolidRect> = Vec::new();
    let mut solid_ice: Vec<bool> = Vec::new();
    let mut solid_lockdown: Vec<bool> = Vec::new();
    for (&rect, is_ice, era, is_lockdown) in &world_geom.solids_q {
        if era.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era) {
            solids.push(rect);
            solid_ice.push(is_ice);
            solid_lockdown.push(is_lockdown);
        }
    }
    let mut slopes: Vec<SlopeSegment> = Vec::new();
    let mut slope_ice: Vec<bool> = Vec::new();
    for (&slope, is_ice, era) in &world_geom.slopes_q {
        if era.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era) {
            slopes.push(slope);
            slope_ice.push(is_ice);
        }
    }
    let one_ways: Vec<OneWayPlatform> = world_geom
        .one_ways_q
        .iter()
        .filter_map(|(&plat, era, collapsing, dynamic, transit)| {
            let era_ok = era.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era);
            let collapsing_ok = collapsing.is_none_or(CollapsingPlatform::is_solid);
            let dynamic_ok = dynamic.is_none_or(DynamicBossPlatform::is_solid);
            let transit_ok = transit.is_none_or(ArenaTransitHazard::is_sweeping);
            (era_ok && collapsing_ok && dynamic_ok && transit_ok).then_some(plat)
        })
        .collect();
    let boost_pads: Vec<BoostPad> = world_geom.boost_pads_q.iter().copied().collect();
    let jump_pads: Vec<JumpPad> = world_geom.jump_pads_q.iter().copied().collect();
    let wind_zones: Vec<WindZone> = world_geom.wind_zones_q.iter().copied().collect();
    let mag_rails: Vec<MagRail> = world_geom.mag_rails_q.iter().copied().collect();
    let singularities: Vec<SingularityWell> = world_geom.singularities_q.iter().copied().collect();
    let loops: Vec<&LoopSpline> = world_geom.loops_q.iter().collect();

    for (
        entity,
        mut body,
        mut transform,
        maybe_intent,
        mut maybe_rider,
        (
            attack,
            respawn,
            hitstop,
            hitstun,
            shield,
            air_dodge,
            ground_dodge,
            smash_charge,
            counter,
            meteor_dive,
        ),
    ) in &mut bodies
    {
        if let Some(ref mut rider) = maybe_rider {
            rider.dismount_flip_timer = (rider.dismount_flip_timer - dt).max(0.0);
        }

        // Active Hitstop or Smash Angel Respawn Platform pauses kinematic integration.
        if hitstop.is_some_and(Hitstop::is_active) || respawn.is_some_and(|r| r.active) {
            continue;
        }
        // Inside a Rift Gate: `step_rift_gates` holds the body until it is fired out.
        if body.rift_transit.is_some() {
            continue;
        }

        // Anti-Crush Safety: if a Stage 4 TemporalPhase flip newly solidified geometry over this body,
        // eject cleanly to the nearest open edge rather than trapping or insta-killing!
        if just_shifted_era {
            let (ejected_pos, was_ejected) =
                geometry::eject_body_from_solids(body.position, body.half_extents, &solids);
            if was_ejected {
                body.position = ejected_pos;
                body.state = MovementState::Airborne;
                body.on_one_way = false;
            }
        }

        if hitstun.is_some_and(Hitstun::is_active) {
            let is_player = maybe_intent.is_some();
            step_hitstun_body(
                entity,
                is_player,
                &mut commands,
                &mut body,
                dt,
                &config,
                &solids,
                &solid_lockdown,
                &slopes,
                &one_ways,
                &singularities,
                &mut movement_events,
                &mut wall_slam_events,
            );
        } else {
            let boss_intro_locked = comms.as_deref().is_some_and(|c| c.is_boss_intro_active());
            let intent = if boss_intro_locked {
                PlayerIntent::default()
            } else {
                maybe_intent.copied().unwrap_or_default()
            };
            if boss_intro_locked && maybe_intent.is_some() {
                body.ground_speed *= 0.80;
                body.velocity.x *= 0.80;
            }
            if let Some(ref mut rider) = maybe_rider
                && rider.mounted
            {
                step_snowmobile_body(
                    entity,
                    &mut body,
                    rider,
                    &intent,
                    dt,
                    &config,
                    &solids,
                    &solid_ice,
                    &slopes,
                    &slope_ice,
                    &one_ways,
                    &boost_pads,
                    &jump_pads,
                    &mut movement_events,
                );
            } else {
                let is_rolling =
                    !boss_intro_locked && ground_dodge.is_some_and(|g| g.active_timer > 0.0);
                let is_charging_smash =
                    !boss_intro_locked && smash_charge.is_some_and(SmashChargeState::is_charging);
                let shielding = !boss_intro_locked
                    && (shield.is_some_and(|s| s.active)
                        || counter.is_some_and(|c| c.active_timer > 0.0)
                        || is_charging_smash);
                let air_dodging = !boss_intro_locked
                    && (air_dodge.is_some_and(|a| a.active_timer > 0.0)
                        || meteor_dive.is_some_and(|m| m.active)
                        || is_rolling);
                let attack_active = !boss_intro_locked
                    && (attack.is_some_and(|a| a.active_move.is_some()) || is_rolling);
                step_single_body(
                    entity,
                    maybe_intent.is_some(),
                    &mut body,
                    &intent,
                    shielding,
                    air_dodging,
                    attack_active,
                    dt,
                    &config,
                    &solids,
                    &solid_ice,
                    &slopes,
                    &slope_ice,
                    &one_ways,
                    &boost_pads,
                    &jump_pads,
                    &wind_zones,
                    &mag_rails,
                    &singularities,
                    &loops,
                    &mut movement_events,
                );
            }
        }

        // Sync Transform (rendering layers snap visual sprites to integer virtual pixels).
        transform.translation.x = body.position.x;
        transform.translation.y = body.position.y;
    }

    if just_shifted_era {
        world_era.just_shifted = false;
    }
}

/// Deterministic Smash knockback/tumble integration while an entity is in active [`Hitstun`].
/// Uses strict separated-axis (X then Y) collision resolution so falling onto wide decks
/// never horizontally teleports a fighter off the stage.
/// High-velocity horizontal impacts trigger crisp Smash wall-bounces (reversing velocity + upward
/// pop + sparks for combo follow-ups), while slamming enemies into a [`LockdownBarrier`] laser gate
/// emits [`WallSlamKillEvent`] for an explosive instant KO!
#[allow(clippy::too_many_arguments)]
fn step_hitstun_body(
    entity: Entity,
    is_player: bool,
    commands: &mut Commands,
    body: &mut KinematicBody,
    dt: f32,
    cfg: &PhysicsConfig,
    solids: &[SolidRect],
    solid_lockdown: &[bool],
    slopes: &[SlopeSegment],
    one_ways: &[OneWayPlatform],
    singularities: &[SingularityWell],
    events: &mut MessageWriter<MovementEvent>,
    wall_slam_events: &mut MessageWriter<WallSlamKillEvent>,
) {
    let g_sign = if body.gravity_sign < 0.0 { -1.0 } else { 1.0 };
    let eff_grav = cfg.gravity * body.gravity_scale.clamp(0.25, 2.0);
    let prev_x = body.position.x;
    let prev_contact_y = body.contact_y();
    let prev_vy = body.velocity.y;

    let fall_cap = cfg.max_fall_speed * 1.4;
    if g_sign > 0.0 {
        body.velocity.y = (body.velocity.y - eff_grav * 0.92 * dt).max(-fall_cap);
    } else {
        body.velocity.y = (body.velocity.y + eff_grav * 0.92 * dt).min(fall_cap);
    }
    body.velocity.x = move_toward(body.velocity.x, 0.0, cfg.air_drag * 0.35 * dt);

    // Stage 4 SingularityWell pulls even launched Smash knockback arcs into wild curved trajectories!
    for well in singularities {
        let mult = if is_player { 1.0 } else { well.enemy_pull_mult() };
        let pull = well.pull_accel_scaled(body.position, mult);
        if pull != Vec2::ZERO {
            body.velocity += pull * dt;
        }
    }

    // Axis 1: Move & resolve X ONLY at previous Y!
    let pre_vx = body.velocity.x;
    body.position.x += body.velocity.x * dt;
    let (resolved_x, wall_hit) = geometry::resolve_horizontal_solids_indexed(
        prev_x,
        body.position,
        body.half_extents,
        solids,
        2.0,
    );
    body.position.x = resolved_x;
    if let Some((wall_dir, solid_idx)) = wall_hit {
        let hit_lockdown = solid_lockdown.get(solid_idx).copied().unwrap_or(false);
        let impact_pos = body.position + Vec2::new(wall_dir as f32 * body.half_extents.x, 0.0);
        if hit_lockdown && !is_player && pre_vx.abs() >= LOCKDOWN_SLAM_KO_SPEED {
            // Slamming an enemy at high knockback into a Lockdown Laser Gate -> instant KO blast!
            // (Bosses skip instant KO in EnemiesPlugin and cleanly inherit the rebound below.)
            wall_slam_events.write(WallSlamKillEvent {
                entity,
                pos: impact_pos,
                wall_dir,
            });
            body.velocity.x = -pre_vx * 0.72;
            body.velocity.y = if g_sign > 0.0 {
                body.velocity.y.max(185.0)
            } else {
                body.velocity.y.min(-185.0)
            };
            body.ground_speed = body.velocity.x;
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::WallBounce,
                pos: impact_pos,
                dir: Vec2::new(-(wall_dir as f32), 0.35 * g_sign).normalize(),
            });
        } else if pre_vx.abs() >= 195.0 {
            // Crisp Smash Wall-Bounce: reverse horizontal velocity + slight upward pop + 3f hitstop!
            body.velocity.x = -pre_vx * 0.78;
            body.velocity.y = if g_sign > 0.0 {
                body.velocity.y.max(185.0)
            } else {
                body.velocity.y.min(-185.0)
            };
            body.ground_speed = body.velocity.x;
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::WallBounce,
                pos: impact_pos,
                dir: Vec2::new(-(wall_dir as f32), 0.35 * g_sign).normalize(),
            });
            commands.entity(entity).insert(Hitstop::from_frames(3));
        } else {
            body.velocity.x = -pre_vx * 0.55;
        }
    }

    // Axis 2: Move & resolve Y ONLY (ceiling + floor/bounce)!
    body.position.y += body.velocity.y * dt;
    if g_sign > 0.0 {
        let (resolved_y, hit_ceiling) =
            geometry::resolve_ceiling_solids(body.position, body.half_extents, body.velocity.y, solids);
        body.position.y = resolved_y;
        if hit_ceiling {
            body.velocity.y = -body.velocity.y * 0.50;
        }

        if body.velocity.y <= 0.0
            && let Some(hit) = geometry::cast_dual_foot_sensors(
                body.position,
                body.half_extents,
                prev_contact_y,
                body.velocity.y,
                false,
                false,
                solids,
                slopes,
                one_ways,
            )
        {
            body.position.y = hit.surface_y + body.half_extents.y;
            body.ground_normal = hit.normal;
            body.on_one_way = hit.is_one_way;
            if prev_vy < -220.0 {
                body.velocity.y = -prev_vy * 0.42;
                body.velocity.x *= 0.85;
                body.state = MovementState::Airborne;
            } else {
                body.velocity.y = 0.0;
                body.velocity.x = move_toward(body.velocity.x, 0.0, cfg.ground_friction * 0.45 * dt);
                body.ground_speed = body.velocity.x;
                body.state = MovementState::Grounded;
            }
        } else {
            body.state = MovementState::Airborne;
            body.on_one_way = false;
        }
    } else {
        let (resolved_y, hit_floor) =
            geometry::resolve_floor_head_bump(body.position, body.half_extents, body.velocity.y, solids);
        body.position.y = resolved_y;
        if hit_floor {
            body.velocity.y = -body.velocity.y * 0.50;
        }

        if body.velocity.y >= 0.0
            && let Some(hit) = geometry::cast_dual_ceiling_sensors(
                body.position,
                body.half_extents,
                prev_contact_y,
                body.velocity.y,
                false,
                false,
                solids,
                one_ways,
            )
        {
            body.position.y = hit.surface_y - body.half_extents.y;
            body.ground_normal = -Vec2::Y;
            body.on_one_way = hit.is_one_way;
            if prev_vy > 220.0 {
                body.velocity.y = -prev_vy * 0.42;
                body.velocity.x *= 0.85;
                body.state = MovementState::Airborne;
            } else {
                body.velocity.y = 0.0;
                body.velocity.x = move_toward(body.velocity.x, 0.0, cfg.ground_friction * 0.45 * dt);
                body.ground_speed = body.velocity.x;
                body.state = MovementState::Grounded;
            }
        } else {
            body.state = MovementState::Airborne;
            body.on_one_way = false;
        }
    }
}

/// Gentle soft pushbox separation between grounded fighters so sprites never stack 100% on top
/// of each other in melee pileups (clamped so neither fighter is shoved off a ledge).
#[allow(clippy::type_complexity)]
fn apply_fighter_pushbox_separation(
    fixed_time: Res<Time<Fixed>>,
    world_era: Res<WorldEra>,
    solids_q: Query<(&SolidRect, Option<&PhaseEra>)>,
    slopes_q: Query<(&SlopeSegment, Option<&PhaseEra>)>,
    one_ways_q: Query<(
        &OneWayPlatform,
        Option<&PhaseEra>,
        Option<&CollapsingPlatform>,
        Option<&DynamicBossPlatform>,
        Option<&ArenaTransitHazard>,
    )>,
    mut fighters: Query<
        (Entity, &mut KinematicBody, &mut Transform),
        (
            With<Hurtbox>,
            Without<WallTurret>,
            Without<BreakableWall>,
            Without<Hitstop>,
            Without<Hitstun>,
        ),
    >,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let active_era = world_era.active;
    let solids: Vec<SolidRect> = solids_q
        .iter()
        .filter_map(|(&r, e)| e.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era).then_some(r))
        .collect();
    let slopes: Vec<SlopeSegment> = slopes_q
        .iter()
        .filter_map(|(&s, e)| e.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era).then_some(s))
        .collect();
    let one_ways: Vec<OneWayPlatform> = one_ways_q
        .iter()
        .filter_map(|(&p, e, c, d, t)| {
            let ok = e.copied().unwrap_or(PhaseEra::Both).is_solid_in(active_era)
                && c.is_none_or(CollapsingPlatform::is_solid)
                && d.is_none_or(DynamicBossPlatform::is_solid)
                && t.is_none_or(ArenaTransitHazard::is_sweeping);
            ok.then_some(p)
        })
        .collect();

    let snapshot: Vec<(Entity, Vec2, Vec2, bool)> = fighters
        .iter()
        .map(|(e, b, _)| (e, b.position, b.half_extents, b.state == MovementState::Grounded))
        .collect();

    let min_sep_x = 22.0_f32;
    let max_step = 135.0 * dt;

    for (entity, mut body, mut tf) in &mut fighters {
        if body.state != MovementState::Grounded {
            continue;
        }
        let mut push_x = 0.0_f32;
        for &(other_e, other_pos, _, other_grounded) in &snapshot {
            if other_e == entity || !other_grounded {
                continue;
            }
            let dy = (body.position.y - other_pos.y).abs();
            if dy > 24.0 {
                continue;
            }
            let dx = body.position.x - other_pos.x;
            if dx.abs() < min_sep_x {
                let dir = if dx.abs() > 0.01 {
                    dx.signum()
                } else if entity.index_u32() > other_e.index_u32() {
                    1.0
                } else {
                    -1.0
                };
                let overlap = min_sep_x - dx.abs();
                push_x += dir * (overlap * 0.5).min(max_step);
            }
        }
        if push_x.abs() > 0.01 {
            let candidate = Vec2::new(body.position.x + push_x, body.position.y);
            let (resolved_x, wall_hit) = geometry::resolve_horizontal_solids(
                body.position.x,
                candidate,
                body.half_extents,
                &solids,
                6.0,
            );
            if wall_hit.is_none()
                && geometry::cast_dual_foot_sensors(
                    Vec2::new(resolved_x, body.position.y),
                    body.half_extents,
                    body.feet_y(),
                    0.0,
                    true,
                    false,
                    &solids,
                    &slopes,
                    &one_ways,
                )
                .is_some()
            {
                body.position.x = resolved_x;
                tf.translation.x = resolved_x;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_single_body(
    entity: Entity,
    is_player: bool,
    body: &mut KinematicBody,
    intent: &PlayerIntent,
    shielding: bool,
    air_dodging: bool,
    attack_active: bool,
    dt: f32,
    cfg: &PhysicsConfig,
    solids: &[SolidRect],
    solid_ice: &[bool],
    slopes: &[SlopeSegment],
    slope_ice: &[bool],
    one_ways: &[OneWayPlatform],
    boost_pads: &[BoostPad],
    jump_pads: &[JumpPad],
    wind_zones: &[WindZone],
    mag_rails: &[MagRail],
    singularities: &[SingularityWell],
    loops: &[&LoopSpline],
    events: &mut MessageWriter<MovementEvent>,
) {
    let g_sign = if body.gravity_sign < 0.0 { -1.0 } else { 1.0 };
    let g_scale = body.gravity_scale.clamp(0.25, 2.0);
    let eff_gravity = cfg.gravity * g_scale;
    let eff_max_fall = cfg.max_fall_speed * (0.72 + 0.28 * g_scale);
    let up_vec = Vec2::new(0.0, g_sign);

    // 1. Advance state timers deterministically
    body.coyote_timer = (body.coyote_timer - dt).max(0.0);
    body.jump_buffer_timer = (body.jump_buffer_timer - dt).max(0.0);
    body.drop_through_timer = (body.drop_through_timer - dt).max(0.0);
    body.landing_drop_lock_timer = (body.landing_drop_lock_timer - dt).max(0.0);
    body.wall_coyote_timer = (body.wall_coyote_timer - dt).max(0.0);
    body.wall_jump_lock_timer = (body.wall_jump_lock_timer - dt).max(0.0);
    body.loop_exit_cooldown = (body.loop_exit_cooldown - dt).max(0.0);
    body.spin_rev_fx_timer = (body.spin_rev_fx_timer - dt).max(0.0);

    // Levitating flight path (e.g., Stage 4 Final Boss THE ARCHITECT):
    // skips gravity & ground-sticking while honoring solid arena walls, floor, and ceiling bounds!
    if body.levitating {
        let prev_x = body.position.x;
        body.position.x += body.velocity.x * dt;
        let (rx, _) = geometry::resolve_horizontal_solids(
            prev_x,
            body.position,
            body.half_extents,
            solids,
            2.0,
        );
        body.position.x = rx;

        body.position.y += body.velocity.y * dt;
        let (ry_ceil, hit_ceil) = geometry::resolve_ceiling_solids(
            body.position,
            body.half_extents,
            body.velocity.y.max(1.0),
            solids,
        );
        body.position.y = ry_ceil;
        if hit_ceil && body.velocity.y > 0.0 {
            body.velocity.y = 0.0;
        }
        let (ry_floor, hit_floor) = geometry::resolve_floor_head_bump(
            body.position,
            body.half_extents,
            body.velocity.y.min(-1.0),
            solids,
        );
        body.position.y = ry_floor;
        if hit_floor && body.velocity.y < 0.0 {
            body.velocity.y = 0.0;
        }
        body.state = MovementState::Airborne;
        body.on_one_way = false;
        body.on_ice = false;
        body.ground_normal = Vec2::Y;
        body.visual_angle = 0.0;
        return;
    }

    if intent.jump_just_pressed && !shielding {
        body.jump_buffer_timer = cfg.jump_buffer_time;
    }

    // 2. Smash drop-through platform trigger & Airborne Fast-Fall (gravity-sign aware!)
    // Deliberate downward threshold (`|y| >= 0.75`) prevents slight downward thumbstick drift
    // during fast tilts/combat from triggering accidental drop-throughs!
    let down_held = if g_sign > 0.0 {
        intent.move_axis.y < -0.5
    } else {
        intent.move_axis.y > 0.5
    };
    let strong_down_held = if g_sign > 0.0 {
        intent.move_axis.y <= -0.75
    } else {
        intent.move_axis.y >= 0.75
    };
    let fast_fall_pressed = if g_sign > 0.0 {
        intent.down_just_pressed
    } else {
        intent.up_just_pressed
    };
    if !strong_down_held {
        body.down_was_held_on_land = false;
    }
    if body.state == MovementState::Grounded
        && body.on_one_way
        && strong_down_held
        && !shielding
        && body.landing_drop_lock_timer <= 0.0
        && !body.down_was_held_on_land
    {
        body.down_hold_timer += dt;
    } else {
        body.down_hold_timer = 0.0;
    }

    if !shielding && !air_dodging {
        let vy_up = body.velocity.y * g_sign;
        if body.state == MovementState::Airborne
            && vy_up <= 20.0
            && vy_up > -450.0
            && fast_fall_pressed
        {
            let target_vy = -465.0 * g_sign;
            body.velocity.y = if g_sign > 0.0 {
                body.velocity.y.min(target_vy)
            } else {
                body.velocity.y.max(target_vy)
            };
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::FastFall,
                pos: body.position,
                dir: -up_vec,
            });
        }

        // Deliberate grounded one-way drop-through: requires post-landing grace lock (`0.18s`)
        // to have expired AND a fresh downward press *after* becoming grounded so holding Down
        // during fast-falls or Down-Airs never drops Levy straight through a platform on touchdown!
        let deliberate_grounded_drop = body.state == MovementState::Grounded
            && body.on_one_way
            && body.landing_drop_lock_timer <= 0.0
            && !body.down_was_held_on_land
            && strong_down_held
            && (fast_fall_pressed || body.down_hold_timer >= 0.08 || intent.jump_just_pressed);

        if deliberate_grounded_drop {
            if body.drop_through_timer <= 0.0 {
                body.drop_through_timer = cfg.drop_through_duration;
            }
            if intent.jump_just_pressed {
                body.jump_buffer_timer = 0.0;
            }
            body.down_hold_timer = 0.0;
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            body.coyote_timer = 0.0;
            body.position.y -= 2.0 * g_sign;
            body.velocity.y = if g_sign > 0.0 {
                body.velocity.y.min(-80.0)
            } else {
                body.velocity.y.max(80.0)
            };
        }
    }

    // 2b. Chargeable Spin Dash: requires explicit fresh SpinDash press while crouched on solid ground
    // (never triggers accidentally just because Dash/Boost was held while tapping Down!)
    if !shielding
        && body.state == MovementState::Grounded
        && !body.on_one_way
        && down_held
        && intent.boost_just_pressed
    {
        body.state = MovementState::SpinCharging { charge: 0.28 };
        body.spin_rev_fx_timer = 0.11;
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::SpinDashRev,
            pos: Vec2::new(body.position.x, body.feet_y()),
            dir: Vec2::new(-body.facing, 0.4),
        });
    }

    if let MovementState::SpinCharging { mut charge } = body.state {
        if intent.move_axis.x.abs() > 0.15 {
            body.facing = intent.move_axis.x.signum();
        }
        // Brake cleanly in place while revving the Spin Dash
        body.ground_speed = move_toward(body.ground_speed, 0.0, cfg.ground_turn_decel * 1.4 * dt);
        let theta = (-body.ground_normal.x).atan2(body.ground_normal.y);
        let tangent = Vec2::new(theta.cos(), theta.sin());
        body.velocity = tangent * body.ground_speed;

        if shielding {
            body.state = MovementState::Grounded;
        } else if body.jump_buffer_timer > 0.0 {
            // Allow crisp jump-cancel out of Spin Dash charge
            body.velocity.y = cfg.jump_velocity;
            body.state = MovementState::Airborne;
            body.coyote_timer = 0.0;
            body.jump_buffer_timer = 0.0;
            body.jump_cut_applied = false;
            body.ground_normal = Vec2::Y;
            body.visual_angle = 0.0;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::Jump,
                pos: Vec2::new(body.position.x, body.feet_y()),
                dir: Vec2::Y,
            });
            return;
        } else if down_held && intent.boost_held {
            let tap_bonus = if intent.boost_just_pressed { 0.24 } else { 0.0 };
            charge = (charge + dt * 1.45 + tap_bonus).min(1.0);
            body.state = MovementState::SpinCharging { charge };
            if body.spin_rev_fx_timer <= 0.0 || intent.boost_just_pressed {
                body.spin_rev_fx_timer = 0.12;
                events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::SpinDashRev,
                    pos: Vec2::new(body.position.x, body.feet_y()),
                    dir: Vec2::new(-body.facing, 0.45),
                });
            }
            return;
        } else if charge >= 0.35 {
            // Release deliberate Spin Dash -> explosive burst along facing direction
            let launch_speed = 440.0 + charge * 180.0;
            body.ground_speed = body.facing * launch_speed;
            body.velocity = tangent * body.ground_speed;
            body.state = MovementState::Grounded;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::SpinDashRelease,
                pos: Vec2::new(body.position.x, body.feet_y() + 6.0),
                dir: Vec2::new(body.facing, 0.0),
            });
        } else {
            // Micro-tap cancel: stay cleanly stopped instead of shooting forward unexpectedly
            body.ground_speed = 0.0;
            body.velocity = Vec2::ZERO;
            body.state = MovementState::Grounded;
        }
    }

    // 3. Handle active 360° LoopSpline traversal
    if let MovementState::LoopLocked {
        spline_id,
        mut progress,
        mut speed,
    } = body.state
    {
        if let Some(spline) = loops.iter().find(|s| s.id == spline_id) {
            let sample = spline.sample(progress);

            // Apply gentle tangential gravity (plus minor drive when holding boost/forward)
            let tangent_grav = -cfg.gravity * sample.tangent.y * cfg.loop_gravity_factor;
            let boost_drive = if intent.boost_held { 180.0 } else { 0.0 };
            speed = (speed + (tangent_grav + boost_drive) * dt).max(0.0);

            // Check apex stall condition: upside-down / upper arc AND speed below stall threshold
            if sample.normal.y < -0.25 && speed < spline.stall_speed {
                body.state = MovementState::Airborne;
                body.velocity = sample.tangent * speed;
                body.ground_normal = Vec2::Y;
                body.visual_angle = 0.0;
                body.loop_exit_cooldown = 0.35;
                return;
            }

            // Advance uniformly along arc-length-parameterized spline
            progress += (speed * dt) / spline.total_length();
            if progress >= 1.0 {
                let exit = spline.sample(1.0);
                body.position = exit.position + exit.normal * body.half_extents.y;
                body.velocity = exit.tangent * speed;
                body.ground_speed = if exit.tangent.x >= 0.0 { speed } else { -speed };
                body.ground_normal = if exit.normal.y > 0.0 {
                    exit.normal
                } else {
                    Vec2::Y
                };
                body.visual_angle = exit.angle_rad;
                body.facing = if exit.tangent.x < -0.05 { -1.0 } else { 1.0 };
                body.loop_exit_cooldown = 0.40;
                body.state = if exit.tangent.y > 0.35 {
                    MovementState::Airborne
                } else {
                    MovementState::Grounded
                };
                return;
            }

            let next_sample = spline.sample(progress);
            body.position = next_sample.position + next_sample.normal * body.half_extents.y;
            body.velocity = next_sample.tangent * speed;
            body.ground_speed = speed;
            body.ground_normal = next_sample.normal;
            body.visual_angle = next_sample.angle_rad;
            body.state = MovementState::LoopLocked {
                spline_id,
                progress,
                speed,
            };
            return;
        } else {
            body.state = MovementState::Airborne;
            body.visual_angle = 0.0;
        }
    }

    // Boost pads, spring pads and mag-rails are Levy's movement tech. Enemies walk over them
    // untouched: an enemy pacing against a pad used to be flung back each time it turned,
    // re-firing the pad (and its sound) every second from wherever it was, on or off screen.
    let (boost_pads, jump_pads, mag_rails) = if is_player {
        (boost_pads, jump_pads, mag_rails)
    } else {
        (&[][..], &[][..], &[][..])
    };

    // 4. Boost pads (Sonic speed boosters)
    for pad in boost_pads {
        if pad.overlaps(body.position, body.half_extents) {
            let current_along = body.velocity.dot(pad.direction);
            if current_along < pad.target_speed {
                let fresh_trigger = current_along < pad.target_speed - 24.0;
                body.velocity = pad.direction * pad.target_speed;
                body.ground_speed = if pad.direction.x >= 0.0 {
                    pad.target_speed
                } else {
                    -pad.target_speed
                };
                if pad.direction.x.abs() > 0.1 {
                    body.facing = pad.direction.x.signum();
                }
                if fresh_trigger {
                    events.write(MovementEvent {
                        entity,
                        kind: MovementFxKind::BoostPad,
                        pos: Vec2::new(body.position.x, body.feet_y() + 6.0),
                        dir: pad.direction,
                    });
                }
            }
        }
    }

    // 4b. Pneumatic Foundry Spring Launchers (JumpPads)
    for jpad in jump_pads {
        if jpad.overlaps(body.position, body.half_extents) && body.velocity.y < jpad.launch_vy * 0.72 {
            body.velocity.y = jpad.launch_vy;
            body.position.y = (jpad.center.y + jpad.half_extents.y + body.half_extents.y + 2.0)
                .max(body.position.y);
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            body.coyote_timer = 0.0;
            body.jump_cut_applied = true;
            body.ground_normal = Vec2::Y;
            body.visual_angle = 0.0;
            body.air_jumps_remaining = 1; // Refreshes mid-air double jump!
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::JumpPad,
                pos: jpad.center + Vec2::new(0.0, jpad.half_extents.y),
                dir: Vec2::Y,
            });
            break;
        }
    }

    // 4c. Stage 3 Mag-Rail high-speed electrified boost strips (1.45x max sprint speed!)
    let mut on_mag_rail = false;
    let mut mag_rail_cap = 0.0_f32;
    for rail in mag_rails {
        if rail.overlaps(body.position, body.half_extents)
            && (body.state == MovementState::Grounded
                || body.feet_y() <= rail.center.y + rail.half_extents.y + 8.0)
        {
            on_mag_rail = true;
            let desired_speed = rail.target_speed.max(cfg.sprint_max_speed * 1.45);
            mag_rail_cap = mag_rail_cap.max(desired_speed);
            let along = body.ground_speed * rail.direction_x;
            let fresh_entry = along < cfg.sprint_max_speed * 0.95;
            let target_signed = rail.direction_x * desired_speed;
            let min_kick = cfg.sprint_max_speed * 1.15;
            if along < min_kick {
                body.ground_speed = rail.direction_x * min_kick;
            }
            body.ground_speed = move_toward(body.ground_speed, target_signed, 2600.0 * dt);
            body.velocity.x = body.ground_speed;
            body.facing = rail.direction_x.signum();
            if fresh_entry {
                events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::MagRail,
                    pos: Vec2::new(body.position.x, body.feet_y() + 6.0),
                    dir: Vec2::new(rail.direction_x, 0.0),
                });
            }
            break;
        }
    }

    // 5. Check 360° LoopSpline entry triggers (requires entry speed >= spline.min_speed)
    if body.loop_exit_cooldown <= 0.0 {
        let feet_pos = Vec2::new(body.position.x, body.feet_y());
        for spline in loops {
            let entry_pt = spline.entry_point();
            if feet_pos.distance(entry_pt) <= spline.entry_radius {
                let entry_tan = spline.entry_tangent();
                let entry_speed = body.velocity.dot(entry_tan).max(
                    if body.state == MovementState::Grounded {
                        body.ground_speed * entry_tan.x.signum()
                    } else {
                        0.0
                    },
                );
                if entry_speed >= spline.min_speed {
                    let initial_progress = ((entry_speed * dt) / spline.total_length()).min(0.1);
                    let s = spline.sample(initial_progress);
                    body.position = s.position + s.normal * body.half_extents.y;
                    body.velocity = s.tangent * entry_speed;
                    body.ground_speed = entry_speed;
                    body.ground_normal = s.normal;
                    body.visual_angle = s.angle_rad;
                    body.state = MovementState::LoopLocked {
                        spline_id: spline.id,
                        progress: initial_progress,
                        speed: entry_speed,
                    };
                    return;
                }
            }
        }
    }

    // 6. Jump execution: Ground / Coyote Jump, Wall Jump, or Controlled Smash Double Jump
    let can_ground_jump = body.state == MovementState::Grounded || body.coyote_timer > 0.0;
    let can_wall_jump =
        !can_ground_jump && body.wall_coyote_timer > 0.0 && body.last_wall_dir != 0;
    let can_double_jump = !can_ground_jump
        && !can_wall_jump
        && !air_dodging
        && body.state == MovementState::Airborne
        && body.air_jumps_remaining > 0;

    if body.jump_buffer_timer > 0.0 && can_ground_jump {
        // Launch along gravity-inverted or normal vertical vector (clean crisp Mega Man jump!)
        body.velocity.y = g_sign * cfg.jump_velocity;
        if body.state == MovementState::Grounded {
            body.velocity.x = body.ground_speed * body.ground_normal.y.abs().max(0.75);
        }
        body.state = MovementState::Airborne;
        body.on_one_way = false;
        body.coyote_timer = 0.0;
        body.jump_buffer_timer = 0.0;
        body.jump_cut_applied = false;
        body.ground_normal = up_vec;
        body.visual_angle = 0.0;
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::Jump,
            pos: Vec2::new(body.position.x, body.contact_y()),
            dir: up_vec,
        });
    } else if body.jump_buffer_timer > 0.0 && can_wall_jump {
        let away = -(body.last_wall_dir as f32);
        body.velocity.x = away * cfg.wall_jump_vx;
        body.velocity.y = g_sign * cfg.wall_jump_vy;
        body.facing = away;
        body.state = MovementState::Airborne;
        body.wall_coyote_timer = 0.0;
        body.wall_jump_lock_timer = cfg.wall_jump_lock_time;
        body.jump_buffer_timer = 0.0;
        body.jump_cut_applied = false;
        body.ground_normal = up_vec;
        body.visual_angle = 0.0;
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::WallJump,
            pos: body.position + Vec2::new(body.last_wall_dir as f32 * body.half_extents.x, 0.0),
            dir: Vec2::new(away, 0.7 * g_sign).normalize(),
        });
    } else if body.jump_buffer_timer > 0.0 && can_double_jump {
        body.air_jumps_remaining = body.air_jumps_remaining.saturating_sub(1);
        body.velocity.y = g_sign * cfg.double_jump_velocity;
        if intent.move_axis.x.abs() > 0.25 {
            body.facing = intent.move_axis.x.signum();
            body.velocity.x = intent.move_axis.x * cfg.run_max_speed * 0.85;
        }
        body.jump_buffer_timer = 0.0;
        body.jump_cut_applied = false;
        body.ground_normal = up_vec;
        body.visual_angle = 0.0;
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::Jump,
            pos: Vec2::new(body.position.x, body.contact_y()),
            dir: up_vec,
        });
    }

    // Variable jump height: releasing Jump early cuts upward velocity by 50% (in gravity-up direction!)
    if intent.jump_just_released
        && matches!(
            body.state,
            MovementState::Airborne | MovementState::WallSliding { .. }
        )
        && body.velocity.y * g_sign > 0.0
        && !body.jump_cut_applied
    {
        body.velocity.y *= cfg.variable_jump_cut;
        body.jump_cut_applied = true;
    }

    // 7. Horizontal / Slope acceleration
    let move_x = if body.wall_jump_lock_timer > 0.0 || shielding || air_dodging {
        0.0
    } else if intent.move_axis.x.abs() > 0.22 {
        intent.move_axis.x
    } else {
        0.0
    };

    if move_x.abs() > 0.0 {
        body.facing = move_x.signum();
    }

    let was_grounded = body.state == MovementState::Grounded;
    let prev_contact_y = body.contact_y();
    let pre_step_vy = body.velocity.y;

    if was_grounded {
        // Slope inclination theta (flat 0.0 on inverted ceilings, angled on normal slopes)
        let theta = if g_sign > 0.0 {
            (-body.ground_normal.x).atan2(body.ground_normal.y)
        } else {
            0.0
        };
        // Low-friction Mirror-Ice tuning (Stage 2: Cryo Conduit): silky momentum slides,
        // wider turn drifts, higher top speed, and supercharged downhill ice chutes!
        let (ice_friction, ice_turn, ice_accel, ice_speed_mult, ice_slope_mult) = if body.on_ice {
            (0.20_f32, 0.30_f32, 0.78_f32, 1.18_f32, 1.55_f32)
        } else {
            (1.0, 1.0, 1.0, 1.0, 1.0)
        };

        if shielding {
            body.ground_speed = move_toward(
                body.ground_speed,
                0.0,
                cfg.ground_turn_decel * 1.4 * ice_turn * dt,
            );
            let tangent = Vec2::new(theta.cos(), theta.sin());
            body.velocity = tangent * body.ground_speed;
        } else {
            // Apply Sonic slope gravity: a = -g * sin(theta) (boosted on downhill ice chutes!)
            let slope_accel = -cfg.gravity * theta.sin() * cfg.slope_gravity_mult * ice_slope_mult;
            body.ground_speed += slope_accel * dt;

            let target_max = (if intent.boost_held {
                cfg.sprint_max_speed
            } else {
                cfg.run_max_speed
            }) * ice_speed_mult;
            let accel = (if intent.boost_held {
                cfg.boost_accel
            } else {
                cfg.ground_accel
            }) * ice_accel;

            if move_x != 0.0 {
                let input_dir = move_x.signum();
                if body.ground_speed != 0.0 && body.ground_speed.signum() != input_dir {
                    // Crisp turn/skid deceleration (long gliding power-slides on Mirror-Ice!)
                    body.ground_speed = move_toward(
                        body.ground_speed,
                        0.0,
                        cfg.ground_turn_decel * ice_turn * dt,
                    );
                } else {
                    // Accelerate up to target_max without artificially clamping downhill/boost overspeed
                    let desired = move_x * target_max;
                    if (desired > 0.0 && body.ground_speed < desired)
                        || (desired < 0.0 && body.ground_speed > desired)
                    {
                        body.ground_speed = move_toward(body.ground_speed, desired, accel * dt);
                    }
                }
            } else if theta.abs() < 0.05 {
                // Flat ground friction: NEVER auto-run forward when move_x == 0 (even if boost/RT is held!)
                body.ground_speed = move_toward(
                    body.ground_speed,
                    0.0,
                    cfg.ground_friction * ice_friction * dt,
                );
            } else {
                // Minimal rolling drag on slopes so Sonic downhill gravity builds momentum briskly
                body.ground_speed = move_toward(
                    body.ground_speed,
                    0.0,
                    cfg.ground_friction * 0.08 * ice_friction * dt,
                );
            }

            let abs_cap = (cfg.sprint_max_speed * if body.on_ice { 1.38 } else { 1.25 })
                .max(mag_rail_cap);
            body.ground_speed = body.ground_speed.clamp(-abs_cap, abs_cap);

            let tangent = Vec2::new(theta.cos(), theta.sin());
            body.velocity = tangent * body.ground_speed;
        }
    } else if air_dodging {
        // Directional Air-Dodge maintains crisp burst with light deceleration & minimal gravity
        body.velocity.x = move_toward(body.velocity.x, 0.0, cfg.air_drag * 1.2 * dt);
        if g_sign > 0.0 {
            body.velocity.y = (body.velocity.y - eff_gravity * 0.18 * dt).max(-eff_max_fall);
        } else {
            body.velocity.y = (body.velocity.y + eff_gravity * 0.18 * dt).min(eff_max_fall);
        }
    } else {
        // Airborne / Wall-Sliding horizontal air control (snappy Mega Man X air reversal)
        let air_max = cfg.run_max_speed.max(body.velocity.x.abs());
        if move_x != 0.0 {
            let desired = move_x * cfg.run_max_speed;
            if body.velocity.x != 0.0 && body.velocity.x.signum() != move_x.signum() {
                body.velocity.x = move_toward(body.velocity.x, desired, cfg.air_accel * 1.55 * dt);
            } else if (desired > 0.0 && body.velocity.x < desired)
                || (desired < 0.0 && body.velocity.x > desired)
            {
                body.velocity.x = move_toward(body.velocity.x, desired, cfg.air_accel * dt);
            }
        } else {
            body.velocity.x = move_toward(body.velocity.x, 0.0, cfg.air_drag * dt);
        }
        body.velocity.x = body.velocity.x.clamp(-air_max, air_max);

        // Gravity (respects Stage 4 Gravity Inversion sign AND Low-G Singularity scaling!)
        if g_sign > 0.0 {
            body.velocity.y = (body.velocity.y - eff_gravity * dt).max(-eff_max_fall);
        } else {
            body.velocity.y = (body.velocity.y + eff_gravity * dt).min(eff_max_fall);
        }
    }

    // 7b. Stage 3 Directional WindZones (Updrafts & Crosswinds, deterministic 60 Hz forces!)
    for wz in wind_zones {
        if wz.phase() == WindZonePhase::Active && wz.overlaps(body.position, body.half_extents) {
            let accel = wz.direction * wz.force;
            if accel.y > 10.0 {
                if body.state == MovementState::Grounded && accel.y >= cfg.gravity * 0.90 {
                    body.state = MovementState::Airborne;
                    body.on_one_way = false;
                    body.on_ice = false;
                    body.position.y += 2.0;
                }
                body.velocity.y = (body.velocity.y + accel.y * dt).clamp(-cfg.max_fall_speed, 380.0);
            }
            if accel.x.abs() > 10.0 {
                let wind_cap = cfg.sprint_max_speed * 1.50;
                if body.state == MovementState::Grounded {
                    body.ground_speed =
                        (body.ground_speed + accel.x * 0.55 * dt).clamp(-wind_cap, wind_cap);
                    body.velocity.x = body.ground_speed;
                } else {
                    body.velocity.x = (body.velocity.x + accel.x * dt).clamp(-wind_cap, wind_cap);
                }
            }
        }
    }

    // 7c. Stage 4 SingularityWell localized radial inverse-distance gravity pull!
    // Activated orbs surge enemy pull by 1.6x for 1.5s to yank foes straight into Smash range!
    for well in singularities {
        let mult = if is_player { 1.0 } else { well.enemy_pull_mult() };
        let pull = well.pull_accel_scaled(body.position, mult);
        if pull != Vec2::ZERO {
            let max_v = cfg.sprint_max_speed * 1.45;
            if body.state == MovementState::Grounded {
                body.ground_speed = (body.ground_speed + pull.x * 0.65 * dt).clamp(-max_v, max_v);
                body.velocity.x = body.ground_speed;
                // Strong upward pull lifts fighters smoothly off the deck into slingshot arcs!
                if pull.y * g_sign > eff_gravity * 0.72 {
                    body.state = MovementState::Airborne;
                    body.on_one_way = false;
                    body.position.y += 2.0 * g_sign;
                    body.velocity.y += pull.y * dt;
                }
            } else {
                body.velocity.x = (body.velocity.x + pull.x * dt).clamp(-max_v, max_v);
                body.velocity.y = (body.velocity.y + pull.y * dt).clamp(-max_v, max_v);
            }
        }
    }

    // 8. Separated-axis position integration (X first, then Y) so falling onto wide floors
    //    can NEVER falsely trigger horizontal wall ejection/teleporting!
    let prev_x = body.position.x;
    let ledge_stop_active = was_grounded
        && !on_mag_rail
        && g_sign > 0.0
        && (attack_active
            || (intent.boost_held
                && body.ground_speed.abs() > cfg.run_max_speed * 1.05
                && !intent.jump_held));

    // Axis 1: Move & resolve X ONLY at previous Y
    body.position.x += body.velocity.x * dt;

    if ledge_stop_active && body.velocity.x.abs() > 1.0 {
        let lead_dir = body.velocity.x.signum();
        let probe_x = body.position.x + lead_dir * (body.half_extents.x * 0.75);
        let probe_half = Vec2::new(2.0, body.half_extents.y);
        let has_floor_ahead = geometry::cast_dual_foot_sensors(
            Vec2::new(probe_x, body.position.y),
            probe_half,
            prev_contact_y,
            0.0,
            true,
            false,
            solids,
            slopes,
            one_ways,
        )
        .is_some();
        if !has_floor_ahead {
            body.position.x = prev_x;
            body.velocity.x = 0.0;
            body.ground_speed = 0.0;
        }
    }

    let step_clearance = if was_grounded { 8.0 } else { 2.0 };
    let (resolved_x, wall_hit) = geometry::resolve_horizontal_solids(
        prev_x,
        body.position,
        body.half_extents,
        solids,
        step_clearance,
    );
    body.position.x = resolved_x;
    if wall_hit.is_some() {
        body.velocity.x = 0.0;
        if was_grounded {
            body.ground_speed = 0.0;
        }
    }

    // Axis 2: Move & resolve Y ONLY (head bumps + dual foot/ceiling sensors)
    body.position.y += body.velocity.y * dt;

    let drop_active = body.drop_through_timer > 0.0;
    let ground_hit = if g_sign > 0.0 {
        let (resolved_y, hit_ceiling) =
            geometry::resolve_ceiling_solids(body.position, body.half_extents, body.velocity.y, solids);
        body.position.y = resolved_y;
        if hit_ceiling {
            body.velocity.y = 0.0;
        }
        geometry::cast_dual_foot_sensors_with_ice(
            body.position,
            body.half_extents,
            prev_contact_y,
            body.velocity.y,
            was_grounded,
            drop_active,
            solids,
            solid_ice,
            slopes,
            slope_ice,
            one_ways,
        )
    } else {
        let (resolved_y, hit_floor) =
            geometry::resolve_floor_head_bump(body.position, body.half_extents, body.velocity.y, solids);
        body.position.y = resolved_y;
        if hit_floor {
            body.velocity.y = 0.0;
        }
        geometry::cast_dual_ceiling_sensors(
            body.position,
            body.half_extents,
            prev_contact_y,
            body.velocity.y,
            was_grounded,
            drop_active,
            solids,
            one_ways,
        )
    };

    if let Some(hit) = ground_hit {
        body.position.y = hit.surface_y + g_sign * body.half_extents.y;
        body.ground_normal = hit.normal;
        body.on_one_way = hit.is_one_way;
        body.on_ice = hit.is_ice;

        let theta = if g_sign > 0.0 {
            (-hit.normal.x).atan2(hit.normal.y)
        } else {
            0.0
        };
        body.visual_angle = theta;

        if !was_grounded {
            let tangent = Vec2::new(theta.cos(), theta.sin());
            body.ground_speed = body.velocity.dot(tangent);
            body.jump_cut_applied = false;
            body.drop_through_timer = 0.0;
            body.down_hold_timer = 0.0;
            body.down_was_held_on_land = strong_down_held;
            if pre_step_vy * g_sign < -30.0 || strong_down_held {
                body.landing_drop_lock_timer = 0.18;
            }
            if pre_step_vy * g_sign < -150.0 {
                events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::Land,
                    pos: Vec2::new(body.position.x, hit.surface_y),
                    dir: hit.normal,
                });
            }
        }

        let tangent = Vec2::new(theta.cos(), theta.sin());
        body.velocity = tangent * body.ground_speed;
        body.state = MovementState::Grounded;
        body.coyote_timer = cfg.coyote_time;
        body.wall_coyote_timer = 0.0;
        body.air_jumps_remaining = 1;

        // Immediately execute buffered jump if player pressed Jump within 0.10s before landing
        if body.jump_buffer_timer > 0.0 {
            body.velocity.y = g_sign * cfg.jump_velocity;
            body.velocity.x = body.ground_speed * hit.normal.y.abs().max(0.75);
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            body.on_ice = false;
            body.coyote_timer = 0.0;
            body.jump_buffer_timer = 0.0;
            body.jump_cut_applied = false;
            body.ground_normal = up_vec;
            body.visual_angle = 0.0;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::Jump,
                pos: Vec2::new(body.position.x, hit.surface_y),
                dir: up_vec,
            });
        }
    } else {
        // Left ground -> transition to Airborne (keep coyote_timer active when walking off a ledge!)
        if was_grounded {
            body.coyote_timer = cfg.coyote_time;
            body.on_one_way = false;
            body.on_ice = false;
        }
        body.ground_normal = up_vec;
        body.visual_angle = move_toward(body.visual_angle, 0.0, 10.0 * dt);

        // Probe walls for Mega Man wall-slide / wall-jump (works upright AND upside-down!)
        if let Some(wall_dir) =
            geometry::probe_wall_contact(body.position, body.half_extents, move_x, solids)
        {
            body.wall_coyote_timer = cfg.wall_coyote_time;
            body.last_wall_dir = wall_dir;
            let pushing_wall = move_x * (wall_dir as f32) > 0.1;
            let falling_in_grav = body.velocity.y * g_sign <= 0.0;
            if falling_in_grav && (pushing_wall || wall_hit == Some(wall_dir)) {
                body.velocity.y = if g_sign > 0.0 {
                    body.velocity.y.max(-cfg.wall_slide_max_fall)
                } else {
                    body.velocity.y.min(cfg.wall_slide_max_fall)
                };
                body.state = MovementState::WallSliding { wall_dir };
                body.air_jumps_remaining = 1;
            } else {
                body.state = MovementState::Airborne;
            }
        } else {
            body.state = MovementState::Airborne;
        }
    }
}

/// Deterministic 60 Hz vehicle physics for Stage 2's playable **2085 Alpine Snowmobile**:
/// strong forward cruising speed, Left/Right speed modulation, `RT`/Dash Turbo Boost burst,
/// crisp ramp jumps with slope-launch hang-time, and dynamic slope/air trajectory pitch tilt!
#[allow(clippy::too_many_arguments)]
fn step_snowmobile_body(
    entity: Entity,
    body: &mut KinematicBody,
    rider: &mut SnowmobileRider,
    intent: &PlayerIntent,
    dt: f32,
    cfg: &PhysicsConfig,
    solids: &[SolidRect],
    solid_ice: &[bool],
    slopes: &[SlopeSegment],
    slope_ice: &[bool],
    one_ways: &[OneWayPlatform],
    boost_pads: &[BoostPad],
    jump_pads: &[JumpPad],
    events: &mut MessageWriter<MovementEvent>,
) {
    const CRUISE_SPEED: f32 = 380.0;
    const ACCEL_MAX_SPEED: f32 = 485.0;
    const BRAKE_MIN_SPEED: f32 = 165.0;
    const TURBO_SPEED: f32 = 665.0;
    const TURBO_SECS: f32 = 0.55;
    const TURBO_COOLDOWN_SECS: f32 = 0.95;
    const SNOWMOBILE_JUMP_VY: f32 = 478.0;
    const SNOWMOBILE_GRAVITY: f32 = 1090.0;

    body.facing = 1.0;
    body.half_extents = SNOWMOBILE_HALF_EXTENTS;
    body.gravity_sign = 1.0;
    body.gravity_scale = 1.0;
    body.coyote_timer = (body.coyote_timer - dt).max(0.0);
    body.jump_buffer_timer = (body.jump_buffer_timer - dt).max(0.0);
    body.drop_through_timer = 0.0;
    body.wall_coyote_timer = 0.0;
    body.wall_jump_lock_timer = 0.0;
    body.air_jumps_remaining = 0;

    rider.turbo_timer = (rider.turbo_timer - dt).max(0.0);
    rider.turbo_cooldown = (rider.turbo_cooldown - dt).max(0.0);

    // 1. Turbo Boost burst (`RT` / Dash)
    if (intent.boost_just_pressed || intent.boost_held) && rider.turbo_cooldown <= 0.0 {
        rider.turbo_timer = TURBO_SECS;
        rider.turbo_cooldown = TURBO_COOLDOWN_SECS;
        body.ground_speed = body.ground_speed.max(TURBO_SPEED * 0.92);
        body.velocity.x = body.velocity.x.max(TURBO_SPEED * 0.92);
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::SnowmobileBoost,
            pos: Vec2::new(body.position.x - 20.0, body.feet_y() + 8.0),
            dir: Vec2::X,
        });
    }

    if intent.jump_just_pressed {
        body.jump_buffer_timer = 0.12;
    }

    // 2. Boost pads & Jump pads along alpine kicker ramps
    for pad in boost_pads {
        if pad.overlaps(body.position, body.half_extents) {
            let boost_v = pad.target_speed.max(600.0);
            if body.ground_speed < boost_v {
                let fresh = body.ground_speed < boost_v - 30.0;
                body.ground_speed = boost_v;
                body.velocity.x = body.velocity.x.max(boost_v);
                if fresh {
                    events.write(MovementEvent {
                        entity,
                        kind: MovementFxKind::BoostPad,
                        pos: Vec2::new(body.position.x, body.feet_y() + 6.0),
                        dir: Vec2::X,
                    });
                }
            }
        }
    }
    for jpad in jump_pads {
        if jpad.overlaps(body.position, body.half_extents) && body.velocity.y < jpad.launch_vy * 0.72 {
            body.velocity.y = jpad.launch_vy;
            body.position.y =
                (jpad.center.y + jpad.half_extents.y + body.half_extents.y + 2.0).max(body.position.y);
            body.state = MovementState::Airborne;
            body.on_one_way = false;
            body.coyote_timer = 0.0;
            body.jump_cut_applied = true;
            events.write(MovementEvent {
                entity,
                kind: MovementFxKind::JumpPad,
                pos: jpad.center + Vec2::new(0.0, jpad.half_extents.y),
                dir: Vec2::Y,
            });
            break;
        }
    }

    // 3. Jump & Natural Slope-Kicker Launch (`A` / `Space`)
    let was_grounded = body.state == MovementState::Grounded;
    let prev_contact_y = body.contact_y();
    let prev_theta = if was_grounded {
        (-body.ground_normal.x).atan2(body.ground_normal.y)
    } else {
        0.0
    };
    let can_jump = was_grounded || body.coyote_timer > 0.0;

    if body.jump_buffer_timer > 0.0 && can_jump {
        let ramp_bonus = if prev_theta > 0.06 {
            (body.ground_speed.max(body.velocity.x) * prev_theta.sin() * 0.85).clamp(0.0, 130.0)
        } else {
            0.0
        };
        let turbo_hop_bonus = if rider.turbo_timer > 0.0 { 32.0 } else { 0.0 };
        body.velocity.y = (SNOWMOBILE_JUMP_VY + ramp_bonus + turbo_hop_bonus).min(610.0);
        if was_grounded {
            body.velocity.x = body.ground_speed.max(CRUISE_SPEED * 0.85);
        }
        body.state = MovementState::Airborne;
        body.on_one_way = false;
        body.coyote_timer = 0.0;
        body.jump_buffer_timer = 0.0;
        body.jump_cut_applied = false;
        events.write(MovementEvent {
            entity,
            kind: MovementFxKind::Jump,
            pos: Vec2::new(body.position.x, body.feet_y()),
            dir: Vec2::Y,
        });
    }

    if intent.jump_just_released
        && body.state == MovementState::Airborne
        && body.velocity.y > 120.0
        && !body.jump_cut_applied
    {
        body.velocity.y *= 0.68;
        body.jump_cut_applied = true;
    }

    // 4. Forward Cruising Speed & Left/Right Modulation
    let desired_speed = if rider.turbo_timer > 0.0 {
        TURBO_SPEED
    } else if intent.move_axis.x > 0.22 {
        ACCEL_MAX_SPEED
    } else if intent.move_axis.x < -0.22 {
        BRAKE_MIN_SPEED
    } else {
        CRUISE_SPEED
    };
    let pre_step_vy = body.velocity.y;
    let grounded_now = body.state == MovementState::Grounded;

    if grounded_now {
        let theta = (-body.ground_normal.x).atan2(body.ground_normal.y);
        // Downhill snow/ice acceleration boosts exhilarating alpine ridge drops!
        let slope_accel = -SNOWMOBILE_GRAVITY * theta.sin() * if body.on_ice { 1.15 } else { 0.72 };
        body.ground_speed += slope_accel * dt;
        let rate = if rider.turbo_timer > 0.0 {
            2400.0
        } else if desired_speed > body.ground_speed {
            1150.0
        } else {
            980.0
        };
        body.ground_speed = move_toward(body.ground_speed, desired_speed, rate * dt)
            .clamp(BRAKE_MIN_SPEED * 0.85, 730.0);
        let tangent = Vec2::new(theta.cos(), theta.sin());
        body.velocity = tangent * body.ground_speed;
    } else {
        let air_rate = if rider.turbo_timer > 0.0 { 1600.0 } else { 520.0 };
        body.velocity.x = move_toward(body.velocity.x, desired_speed, air_rate * dt)
            .clamp(BRAKE_MIN_SPEED * 0.85, 730.0);
        body.velocity.y = (body.velocity.y - SNOWMOBILE_GRAVITY * dt).max(-cfg.max_fall_speed * 1.12);
    }

    // 5. Separated-axis position integration (zero ledge-stop so snowmobile sails off cliff ramps!)
    let prev_x = body.position.x;
    body.position.x += body.velocity.x * dt;
    let step_clearance = if grounded_now { 10.0 } else { 2.0 };
    let (resolved_x, wall_hit) = geometry::resolve_horizontal_solids(
        prev_x,
        body.position,
        body.half_extents,
        solids,
        step_clearance,
    );
    body.position.x = resolved_x;
    if wall_hit.is_some() {
        body.velocity.x = 0.0;
        if grounded_now {
            body.ground_speed = 0.0;
        }
    }

    body.position.y += body.velocity.y * dt;
    let (resolved_y, hit_ceiling) =
        geometry::resolve_ceiling_solids(body.position, body.half_extents, body.velocity.y, solids);
    body.position.y = resolved_y;
    if hit_ceiling && body.velocity.y > 0.0 {
        body.velocity.y = 0.0;
    }

    let ground_hit = geometry::cast_dual_foot_sensors_with_ice(
        body.position,
        body.half_extents,
        prev_contact_y,
        body.velocity.y,
        grounded_now,
        false,
        solids,
        solid_ice,
        slopes,
        slope_ice,
        one_ways,
    );

    if let Some(hit) = ground_hit {
        body.position.y = hit.surface_y + body.half_extents.y;
        body.ground_normal = hit.normal;
        body.on_one_way = hit.is_one_way;
        body.on_ice = hit.is_ice;
        let theta = (-hit.normal.x).atan2(hit.normal.y);
        body.visual_angle = move_toward(body.visual_angle, theta, 14.0 * dt);
        if !grounded_now {
            let tangent = Vec2::new(theta.cos(), theta.sin());
            body.ground_speed = body.velocity.dot(tangent).max(body.velocity.x * 0.92);
            body.jump_cut_applied = false;
            if pre_step_vy < -150.0 {
                events.write(MovementEvent {
                    entity,
                    kind: MovementFxKind::Land,
                    pos: Vec2::new(body.position.x, hit.surface_y),
                    dir: hit.normal,
                });
            }
        }
        let tangent = Vec2::new(theta.cos(), theta.sin());
        body.velocity = tangent * body.ground_speed;
        body.state = MovementState::Grounded;
        body.coyote_timer = 0.11;
    } else {
        // Left a ramp lip cleanly -> natural mountain kicker hang-time lift!
        if grounded_now {
            body.coyote_timer = 0.11;
            body.on_one_way = false;
            body.on_ice = false;
            if prev_theta > 0.08 && body.ground_speed > 320.0 {
                body.velocity.y = body.velocity.y.max(185.0) + 55.0;
            }
        }
        body.ground_normal = Vec2::Y;
        let target_pitch = (body.velocity.y / 540.0).clamp(-0.30, 0.34);
        body.visual_angle = move_toward(body.visual_angle, target_pitch, 6.5 * dt);
        body.state = MovementState::Airborne;
    }
}

fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        target
    } else {
        current + (target - current).signum() * max_delta
    }
}
