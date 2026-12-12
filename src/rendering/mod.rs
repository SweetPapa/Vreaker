//! Pixel-perfect 2D rendering pipeline (`640x360` internal render target with
//! integer upscaling, `ImageSampler::nearest()`, HDR, Bloom, custom 2D normal-mapped
//! sprite lighting via `assets/shaders/sprite_lit.wgsl`, Sonic cyan/amber speed
//! afterimage ghost trails, baked normal-mapped AI fighters, Smash KO flash beams,
//! and velocity look-ahead + Zone C arena framing camera).

pub mod animated_backdrop;
pub mod armor_strain;
pub mod launch_indicators;
pub mod moveset_fx;
pub mod palette;
pub mod rift_gates;
pub mod sprite_lit;
pub mod vfx_energy;

use std::path::Path;

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Hdr, RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::Msaa;
use bevy::sprite_render::{Material2dPlugin, MeshMaterial2d};
use bevy::transform::TransformSystems;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResized};

use crate::combat::{
    AirDodgeState, AttackKind, AttackState, BreakerWaveProjectile, BusterProjectile,
    BusterShotEvent, BusterState, CombatHitEvent, CombatVisualEvent, CounterStance, DamagePercent,
    GroundDodgeState, Hitstop, Hitstun, Invulnerable, LaunchTumble, MeteorDiveState,
    OverdriveResonance, RiftOvercharge, ShieldState, SingularityNovaOrb, SmashChargeState,
};
use crate::enemies::{
    BlastEdge, BlastZone, BlastZoneKoEvent, BossHologramEcho, BossState, BreakableIceWall,
    EncounterStatus, EnemyAiState, EnemyArchetype, EnemyFighter, EnemyHealth, FallingIcicle,
    FreezingFloorZone, LockdownGate, TurretProjectile, Vex9DecoyClone, WallTurret,
};
use crate::physics::{
    ArenaTransitHazard, BoostPad, BreakableWall, CeilingSlab, CheckpointBeacon, ChronoBell,
    CollectibleItem, CollectibleKind, CollapsingPlatform, CollapsingPlatformState,
    DynamicBossPlatform, DynamicPlatformPhase, ElevatorDeckChild, ElevatorShaft, GravityFlipGate,
    HazardBeamPhase, IceSurface, JumpPad, KinematicBody, LightningStrikeHazard,
    LightningStrikePhase, LoopSpline, LowGZone, MagRail, MovementEvent, MovementFxKind,
    MovementState, MovingPlatform, OneWayPlatform, PhaseEra, PhysicsConfig, RunawaySnowmobile,
    SingularityWell, SlopeSegment, SnowmobileDismountZone, SnowmobileRider, SnowmobileSpawn,
    SolidRect, SpikeHazard, TimedHazardBeam, TransitHazardPhase, WindZone, WindZonePhase, WorldEra,
    WorldEraKind,
};
use crate::player::{
    Player, PlayerFeetPivot, PlayerP1Marker, PlayerRespawnState, PlayerSpawnPoint,
    PlayerSpriteVisual, RespawnAngelPlatformVisual,
};
use crate::sprite_manifest::SpriteSheetManifest;
use crate::state::{
    AppState, AspectDiamond, CampaignState, CheckpointRetryEvent, StageId, StageRestartEvent,
    StageSwitchEvent, StageWorldEntity,
};

pub use palette::OutlineTeam;
pub use sprite_lit::{
    MAX_POINT_LIGHTS_2D, PointLight2d, SpriteLitMaterial, SpriteLitUniform, SpriteSheetAnimator,
};
pub use vfx_energy::{
    AnimatedVfxEnergy, SharedVfxQuadMesh, TransientShaderVfx, VfxEnergyMaterial, VfxEnergyUniform,
    tick_vfx_energy_materials, vfx_mode,
};

/// Internal low-resolution pixel canvas width (16:9, exact integer scales to 720p/1080p/1440p).
pub const VIRTUAL_WIDTH: u32 = 640;
/// Internal low-resolution pixel canvas height.
pub const VIRTUAL_HEIGHT: u32 = 360;

/// Render layer for all pixel-art gameplay entities rendered onto the low-res target.
pub const WORLD_RENDER_LAYER: usize = 0;
/// Render layer for the outer display camera and upscaled pixel canvas quad.
pub const CANVAS_RENDER_LAYER: usize = 1;

/// Interval (`0.04s` per SPEC.MD Section 7) between translucent Sonic speed afterimages.
const AFTERIMAGE_INTERVAL_SECS: f32 = 0.04;

/// Pure integer scaling result for the pixel-perfect render target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntegerViewport {
    /// Strict integer upscale factor (`>= 1`).
    pub scale: u32,
    /// Upscaled logical display width in pixels (`virtual_width * scale`).
    pub display_width: u32,
    /// Upscaled logical display height in pixels (`virtual_height * scale`).
    pub display_height: u32,
}

/// Computes the largest exact integer scale that fits `(virtual_width, virtual_height)`
/// inside `(window_width, window_height)` with zero fractional pixel distortion.
pub fn compute_integer_viewport(
    window_width: f32,
    window_height: f32,
    virtual_width: u32,
    virtual_height: u32,
) -> IntegerViewport {
    let vw = virtual_width.max(1);
    let vh = virtual_height.max(1);
    let scale_x = (window_width.max(1.0) / vw as f32).floor() as u32;
    let scale_y = (window_height.max(1.0) / vh as f32).floor() as u32;
    let scale = scale_x.min(scale_y).max(1);

    IntegerViewport {
        scale,
        display_width: vw * scale,
        display_height: vh * scale,
    }
}

/// Resource storing the offscreen pixel-art render target handle.
#[derive(Resource, Debug, Clone)]
pub struct PixelCanvasImage(pub Handle<Image>);

/// Cached Foundry pixel-art environment textures loaded gracefully from `assets/textures/foundry/`.
#[derive(Resource, Debug, Default, Clone)]
struct FoundryArtAssets {
    bg_far: Option<Handle<Image>>,
    bg_mid: Option<Handle<Image>>,
    bg_near: Option<Handle<Image>>,
    tile_metal: Option<Handle<Image>>,
    tile_trim_top: Option<Handle<Image>>,
    tile_wall: Option<Handle<Image>>,
    platform_oneway: Option<Handle<Image>>,
    platform_moving: Option<Handle<Image>>,
    breakable_wall: Option<Handle<Image>>,
    boost_pad: Option<Handle<Image>>,
    jump_pad: Option<Handle<Image>>,
    spikes: Option<Handle<Image>>,
    turret: Option<Handle<Image>>,
    checkpoint: Option<Handle<Image>>,
    core: Option<Handle<Image>>,
    relic: Option<Handle<Image>>,
    heal: Option<Handle<Image>>,
    lava_strip: Option<Handle<Image>>,
    molten_cascade: Option<Handle<Image>>,
    lamp_fixture: Option<Handle<Image>>,
}

/// Cached Stage 2 Cryo Conduit pixel-art environment textures loaded from `assets/textures/cryo/`.
#[derive(Resource, Debug, Default, Clone)]
struct CryoArtAssets {
    bg_far: Option<Handle<Image>>,
    bg_mid: Option<Handle<Image>>,
    bg_near: Option<Handle<Image>>,
    tile_metal: Option<Handle<Image>>,
    tile_trim_top: Option<Handle<Image>>,
    tile_ice_top: Option<Handle<Image>>,
    tile_wall: Option<Handle<Image>>,
    platform_oneway: Option<Handle<Image>>,
    platform_moving: Option<Handle<Image>>,
    breakable_wall: Option<Handle<Image>>,
    boost_pad: Option<Handle<Image>>,
    jump_pad: Option<Handle<Image>>,
    spikes: Option<Handle<Image>>,
    turret: Option<Handle<Image>>,
    checkpoint: Option<Handle<Image>>,
    lava_strip: Option<Handle<Image>>,
    molten_cascade: Option<Handle<Image>>,
    lamp_fixture: Option<Handle<Image>>,
    snowmobile: Option<Handle<Image>>,
}

/// Cached Stage 3 Orbital Spire pixel-art environment textures loaded from `assets/textures/spire/`.
#[derive(Resource, Debug, Default, Clone)]
struct SpireArtAssets {
    bg_far: Option<Handle<Image>>,
    bg_mid: Option<Handle<Image>>,
    bg_near: Option<Handle<Image>>,
    tile_metal: Option<Handle<Image>>,
    tile_trim_top: Option<Handle<Image>>,
    tile_wall: Option<Handle<Image>>,
    platform_oneway: Option<Handle<Image>>,
    platform_moving: Option<Handle<Image>>,
    mag_rail: Option<Handle<Image>>,
    breakable_wall: Option<Handle<Image>>,
    boost_pad: Option<Handle<Image>>,
    jump_pad: Option<Handle<Image>>,
    spikes: Option<Handle<Image>>,
    turret: Option<Handle<Image>>,
    checkpoint: Option<Handle<Image>>,
    storm_horizon: Option<Handle<Image>>,
    storm_column: Option<Handle<Image>>,
    lamp_fixture: Option<Handle<Image>>,
}

/// Cached Stage 4 Aegis Prime (*The Temporal Fracture*) pixel-art textures loaded from `assets/textures/aegis/`.
#[derive(Resource, Debug, Default, Clone)]
struct AegisArtAssets {
    bg_far: Option<Handle<Image>>,
    bg_mid: Option<Handle<Image>>,
    bg_near: Option<Handle<Image>>,
    tile_2085: Option<Handle<Image>>,
    tile_1700: Option<Handle<Image>>,
    tile_1700_oak: Option<Handle<Image>>,
    trim_2085: Option<Handle<Image>>,
    trim_1700: Option<Handle<Image>>,
    tile_wall: Option<Handle<Image>>,
    platform_2085: Option<Handle<Image>>,
    platform_1700: Option<Handle<Image>>,
    platform_moving: Option<Handle<Image>>,
    breakable_wall: Option<Handle<Image>>,
    chrono_bell: Option<Handle<Image>>,
    spikes: Option<Handle<Image>>,
    turret: Option<Handle<Image>>,
    checkpoint: Option<Handle<Image>>,
    void_horizon: Option<Handle<Image>>,
    rift_column: Option<Handle<Image>>,
    lamp_fixture: Option<Handle<Image>>,
}

/// Visual tag for Stage 4 era-gated platforms/hazards (`100%` opacity active vs `22%` ghost inactive).
#[derive(Component, Debug, Clone, Copy)]
struct PhaseEraVisual {
    era: PhaseEra,
    active_color: Color,
}

/// Dashed outline segment shown around inactive Stage 4 era-gated platforms so players can read
/// the alternate era's layout before shifting!
#[derive(Component, Debug, Clone, Copy)]
struct PhaseEraWireframe {
    era: PhaseEra,
    dash_color: Color,
}

/// Child visual marker for a Stage 4 [`ChronoBell`].
#[derive(Component, Debug, Clone, Copy)]
struct ChronoBellVisual {
    owner: Entity,
}

/// Animated directional chevron inside a Stage 4 [`GravityFlipGate`].
#[derive(Component, Debug, Clone, Copy)]
struct GravityFlipGateChevron {
    owner: Entity,
    index: u32,
}

/// Orbiting violet-to-crimson shard ring child of a hazard [`SingularityWell`]
/// (Stage 4 orbs and THE ARCHITECT's boss wells).
#[derive(Component, Debug, Clone, Copy)]
struct SingularityWellVisual {
    owner: Entity,
    ring_idx: u32,
}

/// Crisp pixel-snapped magenta "danger zone" rim ring child of a hazard [`SingularityWell`].
#[derive(Component, Debug, Clone, Copy)]
struct SingularityWellRim {
    owner: Entity,
}

/// Swirling crimson-orange / gold orb child of Levy's Core Diamond [`SingularityNovaOrb`].
#[derive(Component, Debug, Clone, Copy)]
struct SingularityNovaVisual {
    owner: Entity,
}

/// Translucent crimson-gold sprite visual for an Architect Phase 2 [`BossHologramEcho`].
#[derive(Component, Debug, Clone, Copy)]
struct BossHologramVisual {
    owner: Entity,
    foot_offset_y: f32,
}

/// Floating crimson-gold Core Diamond halo behind THE ARCHITECT.
#[derive(Component, Debug, Clone, Copy)]
struct ArchitectHaloVisual;

/// Full-canvas 3-frame chromatic screen flash triggered whenever `WorldEra` snaps!
#[derive(Component, Debug, Default)]
struct EraShiftFlashOverlay;

/// Organic visual layer inside a Stage 3 [`WindZone`] (replaces flat boxy rectangle overlays!).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindParticleKind {
    StreamRibbon,
    MistWisp,
    RainSpark,
    EdgeShimmer,
    TelegraphChevron,
}

/// Animated organic wind visual element inside a Stage 3 [`WindZone`].
#[derive(Component, Debug, Clone, Copy)]
struct WindStreakVisual {
    owner: Entity,
    index: u32,
    count: u32,
    kind: WindParticleKind,
    phase_seed: f32,
}

/// Distant layered forked lightning silhouette flickering far behind Stage 3's storm parallax.
#[derive(Component, Debug, Clone, Copy)]
struct Stage3SkyLightningBolt {
    screen_offset_x: f32,
    y_offset: f32,
    phase: f32,
    period: f32,
    is_branch: bool,
}

/// Flickering 1700s colonial iron streetlamp flame marking Stage 4's fractured opening streetscape.
#[derive(Component, Debug, Default)]
struct Stage4OpeningLampFlame;

/// Visual role for children attached to a Stage 3 [`LightningStrikeHazard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LightningVisualRole {
    Sightline,
    GroundRing,
    BoltSegment(u32),
}

/// Child visual element of a live Stage 3 [`LightningStrikeHazard`].
#[derive(Component, Debug, Clone, Copy)]
struct LightningStrikeVisual {
    owner: Entity,
    role: LightningVisualRole,
}

/// Visual layer for Stage 3 Lockdown Arena #2 (*High-Voltage Sky-Barge*) hurtling forward through
/// storm clouds, steel spire pylons, and electric speed-lines!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkyBargeLayerKind {
    StormCloud,
    SpirePylon,
    SpeedStreak,
}

/// Rapidly scrolling backdrop element behind Stage 3's jet-propelled Sky-Barge arena (`7340..8100`).
#[derive(Component, Debug, Clone, Copy)]
struct Stage3SkyBargeBackdrop {
    kind: SkyBargeLayerKind,
    lane_y: f32,
    speed: f32,
    phase: f32,
    width: f32,
}

/// Glowing rear afterburner jet thruster or underside hover-jet flame mounted on Stage 3's Sky-Barge!
#[derive(Component, Debug, Clone, Copy)]
struct Stage3SkyBargeThruster {
    base_len: f32,
    phase: f32,
    horizontal: bool,
}

/// Throttle timer for Stage 3 Sky-Barge thruster exhaust & storm wind-trail particles.
#[derive(Resource, Debug, Default)]
struct SkyBargeExhaustTimer(f32);

/// Marker attached to all stage-biome parallax, horizon, cascade, and overhead lamp entities
/// so switching between Stage 1 (Iron Foundry) and Stage 2 (Cryo Conduit) hot-swaps them cleanly.
#[derive(Component, Debug, Default)]
struct StageBackdropEntity;

/// Sculpted 32-bit pixel-art VFX textures loaded gracefully from `assets/textures/vfx/`.
#[derive(Resource, Debug, Default, Clone)]
struct VfxArtAssets {
    buster_pellet: Option<Handle<Image>>,
    buster_charged: Option<Handle<Image>>,
    turret_bolt: Option<Handle<Image>>,
    arcane_orb: Option<Handle<Image>>,
    magma_wave: Option<Handle<Image>>,
    emitter_nozzle: Option<Handle<Image>>,
    respawn_platform: Option<Handle<Image>>,
    beacon_crystal: Option<Handle<Image>>,
    shadow_oval: Option<Handle<Image>>,
    smoke_puff: Option<Handle<Image>>,
    star_spark: Option<Handle<Image>>,
    p1_marker: Option<Handle<Image>>,
}

/// Animated pulsing molten lava / liquid-nitrogen horizon & pouring backdrop cascades.
#[derive(Component, Debug, Clone, Copy)]
struct MoltenFlowVisual {
    base_pos: Vec2,
    phase: f32,
    is_lava_horizon: bool,
    stage: StageId,
}

/// Subtle ground contact shadow oval anchoring grounded fighters visually to platforms.
#[derive(Component, Debug, Clone, Copy)]
struct GroundContactShadow {
    owner: Entity,
    base_width: f32,
}

/// Seamless horizontal scrolling parallax layer tile anchored to `PixelWorldCamera`.
#[derive(Component, Debug, Clone, Copy)]
struct ParallaxLayer {
    factor_x: f32,
    factor_y: f32,
    tile_index: i32,
    tile_width: f32,
    z: f32,
}

/// Cadence timer for directional Smash knockback smoke trails behind launched fighters.
#[derive(Resource, Debug, Default)]
struct SmokeTrailTimer(f32);

/// Visual Smash energy shield bubble child attached to the player.
#[derive(Component, Debug)]
struct ShieldBubbleVisual;

/// Orbiting electric stun halo displayed above Levy's head during active `Hitstun` / Shield Break.
#[derive(Component, Debug)]
struct PlayerStunHalo;

/// Subtle constant cyan Rift-Diamond tracking aura behind Levy so he is always effortless to spot.
#[derive(Component, Debug)]
struct HeroTrackingGlow;

/// Individual orbiting electric stun star/bolt child inside [`PlayerStunHalo`].
#[derive(Component, Debug, Clone, Copy)]
struct PlayerStunStar(f32);

/// Cadence timer for crackling electric stun sparks around Levy's head while stunned.
#[derive(Resource, Debug, Default)]
struct StunSparkTimer(f32);

/// Cached hero sprite handles reused by translucent Sonic speed afterimage ghosts.
#[derive(Resource, Debug, Clone)]
struct HeroSpriteCache {
    mesh: Handle<Mesh>,
    diffuse: Handle<Image>,
    normal: Handle<Image>,
    emission: Handle<Image>,
}

/// Timer & alternating color state for translucent cyan/amber Sonic afterimage spawning.
#[derive(Resource, Debug, Default)]
struct AfterimageSpawner {
    timer: f32,
    alternate: bool,
}

/// Fading Sonic speed afterimage ghost entity.
#[derive(Component, Debug)]
struct AfterimageGhost {
    remaining: f32,
    max_lifetime: f32,
    base_alpha: f32,
}

/// Directional camera trauma / shake state driven by heavy melee impacts, Charged Buster, and KOs.
#[derive(Resource, Debug, Default)]
pub struct CameraShake {
    pub trauma: f32,
    pub direction: Vec2,
    pub phase: f32,
}

impl CameraShake {
    pub fn add_impulse(&mut self, amount: f32, dir: Vec2) {
        self.trauma = (self.trauma + amount).min(1.0);
        if dir.length_squared() > 1e-4 {
            self.direction = dir.normalize();
        }
    }
}

/// Marker for the low-res `640x360` world camera (HDR + Bloom, `Msaa::Off`).
#[derive(Component, Debug, Default)]
pub struct PixelWorldCamera {
    smooth_pos: Vec2,
    look_ahead: Vec2,
}

/// Marker for the outer native-resolution display camera (also hosts native Bevy UI).
#[derive(Component, Debug)]
pub struct OuterDisplayCamera;

/// Marker for the quad sprite presenting the upscaled pixel canvas.
#[derive(Component, Debug)]
pub struct PixelCanvasSprite;

/// Orbiting warm-amber 2D point light tracking near the hero for live normal-map visibility.
#[derive(Component, Debug)]
struct HeroCompanionLight {
    angle: f32,
    orbit_radius_x: f32,
    orbit_radius_y: f32,
}

/// Dynamic burst point light triggered on impacts, Charged Buster release, and KOs.
#[derive(Component, Debug)]
struct ActionBurstLight {
    decay: f32,
}

/// Glowing charge aura visual + dynamic light attached to the player during Buster charge.
#[derive(Component, Debug)]
struct BusterChargeAura {
    pulse: f32,
}

/// Child visual of an [`EnemyFighter`] driving baked sprites, state-change restarts,
/// anticipation lean, landing squash/stretch, and hitstop jitter.
#[derive(Component, Debug)]
struct EnemySpriteVisual {
    owner: Entity,
    jitter_phase: f32,
    base_y: f32,
    /// Exact pixel distance from sprite center down to boot sole (anchors squash/stretch to floor!).
    foot_dist: f32,
    /// Tracks last state category (`0`=idle/run, `1`=telegraph, `2`=attack, `3`=hitstun, `4`=air)
    /// so every attack & telegraph calls `play_restart(...)` cleanly from frame 0!
    last_state_tag: u8,
    last_variant: u8,
    was_grounded: bool,
    squash: Vec2,
    lean_rad: f32,
}

/// Miniature pixel-art overhead HP fill bar attached to regular stage & ambush enemies.
#[derive(Component, Debug)]
struct EnemyHealthBarFill {
    owner: Entity,
    max_width: f32,
}

/// Child visual marker for a [`WallTurret`] cannon & telegraph LED.
#[derive(Component, Debug)]
struct TurretTelegraphLed {
    owner: Entity,
}

/// Short-lived HDR hit-spark particle bursting outward on combat impact.
#[derive(Component, Debug)]
struct HitSpark {
    velocity: Vec2,
    lifetime: f32,
    max_lifetime: f32,
}

/// Dramatic Smash-style directional KO flash beam exploding inward from a [`BlastEdge`].
#[derive(Component, Debug)]
struct SmashKoFlashBeam {
    lifetime: f32,
    max_lifetime: f32,
}

/// Curved neon pixel-art blade trail segment emitted by melee & special swings.
#[derive(Component, Debug)]
struct SlashArcSeg {
    velocity: Vec2,
    lifetime: f32,
    max_lifetime: f32,
    base_len: f32,
}

/// Expanding octagonal neon shockwave ring segment for counters, slams, stomps, and warps.
#[derive(Component, Debug)]
struct ShockwaveRingSeg {
    center: Vec2,
    angle: f32,
    max_radius: f32,
    lifetime: f32,
    max_lifetime: f32,
}

/// Pulsing amber-gold aiming warning sightline shown during Vulcanus's 0.48s Phase 2 laser telegraph!
#[derive(Component, Debug)]
struct BossSightlineFx {
    lifetime: f32,
    max_lifetime: f32,
    length: f32,
}

/// Faint light column rising from a [`CheckpointBeacon`]: it shows the height of the pylon's
/// trigger gate (jumping over a pylon still counts), amber until activated, then cyan.
#[derive(Component, Debug)]
struct CheckpointGateBeam {
    owner: Entity,
}

/// Colour (rgb + alpha) of a checkpoint's gate beam.
pub fn checkpoint_beam_color(activated: bool) -> Vec4 {
    if activated {
        Vec4::new(0.30, 1.6, 2.0, 0.20)
    } else {
        Vec4::new(1.5, 0.80, 0.22, 0.13)
    }
}

/// Child visual orb on a [`CheckpointBeacon`] pylon (amber idle -> blazing cyan active!).
#[derive(Component, Debug)]
struct CheckpointBeaconVisual {
    owner: Entity,
}

/// Child visual beam column on a [`TimedHazardBeam`] magma/laser emitter.
#[derive(Component, Debug)]
struct TimedBeamColumnVisual {
    owner: Entity,
    size: Vec2,
}

/// Child visual glowing crack overlay on a [`BreakableWall`].
#[derive(Component, Debug)]
struct BreakableWallCrackVisual {
    owner: Entity,
}

/// Child 2085 Alpine Snowmobile sprite attached beneath Levy on [`PlayerFeetPivot`].
#[derive(Component, Debug, Default)]
struct SnowmobileRiderVisual;

/// Active forward 2D headlight beam cone projecting ahead of the mounted Snowmobile.
#[derive(Component, Debug, Default)]
struct SnowmobileHeadlightCone;

/// Active 2D headlight [`PointLight2d`] illuminating snowy mountain ledges ahead of the Snowmobile.
#[derive(Component, Debug, Default)]
struct SnowmobileHeadlightLight;

/// Glowing cyan/amber rear Turbo Boost exhaust flame on the mounted Snowmobile.
#[derive(Component, Debug, Default)]
struct SnowmobileTurboFlame;

/// Visual marker for a parked Stage 2 [`SnowmobileSpawn`] staging pad vehicle.
#[derive(Component, Debug)]
struct SnowmobileSpawnVisual {
    owner: Entity,
}

/// Timer resource throttling Stage 2 crisp white snow-kick puffs & Snowmobile roostertail spray.
#[derive(Resource, Debug, Default)]
struct SnowSprayTimer {
    timer: f32,
    seed: u32,
}

/// Ambient rising Foundry ember spawner timer for living atmosphere across all 8 sectors.
#[derive(Resource, Debug, Default)]
struct AmbientEmberTimer {
    timer: f32,
    seed: u32,
}

/// Tracks the last started melee move on the visual animator so combo hits restart cleanly.
#[derive(Resource, Debug, Default)]
struct LastVisualAttack {
    last_move: Option<AttackKind>,
    last_active_timer: f32,
}

/// Plugin setting up the pixel-perfect camera rig, integer upscaler, custom 2D normal-mapped
/// sprite material, smooth look-ahead & Zone C arena framing camera, Sonic afterimages,
/// Smash KO flashes, and automatic visual decoration of LDtk gameplay entities.
pub struct RenderingPlugin;

impl Plugin for RenderingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<SpriteLitMaterial>::default(),
            Material2dPlugin::<VfxEnergyMaterial>::default(),
        ));
        register_rendering_systems(app);
    }
}

/// Registers all rendering resources and systems (separated from `Material2dPlugin` so headless
/// schedule validation tests can verify zero Bevy `B0001` query conflicts across every system).
pub(crate) fn register_rendering_systems(app: &mut App) {
    launch_indicators::register(app);
    armor_strain::register(app);
    rift_gates::register(app);
    app.init_resource::<FoundryArtAssets>()
            .init_resource::<CryoArtAssets>()
            .init_resource::<SpireArtAssets>()
            .init_resource::<AegisArtAssets>()
            .init_resource::<VfxArtAssets>()
            .init_resource::<CameraShake>()
            .init_resource::<moveset_fx::ImpactSlowMo>()
            .init_resource::<LastVisualAttack>()
            .init_resource::<AfterimageSpawner>()
            .init_resource::<SmokeTrailTimer>()
            .init_resource::<StunSparkTimer>()
            .init_resource::<AmbientEmberTimer>()
            .init_resource::<SnowSprayTimer>()
            .init_resource::<SkyBargeExhaustTimer>()
            .add_systems(
                Startup,
                (
                    load_foundry_art_assets,
                    setup_pixel_cameras,
                    spawn_foundry_backdrop,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    swap_stage_backdrop_on_switch,
                    decorate_added_player,
                    decorate_added_solids,
                    decorate_added_lockdown_gates,
                    decorate_added_slopes,
                    decorate_added_one_ways,
                    decorate_added_solid_elevators,
                    decorate_added_boost_pads,
                    decorate_added_jump_pads,
                    decorate_added_wind_zones,
                    decorate_added_lightning_strikes,
                    decorate_added_mag_rails,
                    decorate_added_checkpoint_beacons,
                ),
            )
            .add_systems(
                Update,
                (
                    decorate_added_collectibles,
                    decorate_added_breakable_walls,
                    decorate_added_timed_hazard_beams,
                    decorate_added_loop_splines,
                    decorate_added_spike_hazards,
                    decorate_added_wall_turrets,
                    decorate_added_enemy_fighters,
                    decorate_added_buster_projectiles,
                    decorate_added_breaker_waves,
                    decorate_added_turret_projectiles,
                    decorate_added_blast_zones,
                ),
            )
            .add_systems(
                Update,
                (
                    decorate_added_chrono_bells,
                    decorate_added_gravity_flip_gates,
                    decorate_added_low_g_zones,
                    decorate_added_singularity_wells,
                    decorate_added_singularity_nova_orbs,
                    decorate_added_boss_hologram_echoes,
                    decorate_added_transit_hazards,
                    decorate_added_boss_arena_hazards,
                    decorate_added_snowmobile_entities,
                    update_temporal_phase_visuals,
                    update_stage4_mechanic_visuals,
                    update_boss_hologram_visuals,
                    update_pass_b_arena_and_boss_visuals,
                    update_snowmobile_and_alpine_visuals,
                    update_architect_warp_backdrop,
                ),
            )
            .add_systems(
                Update,
                (
                    (
                        sync_canvas_integer_scale,
                        drive_player_visuals_and_animations,
                        moveset_fx::update_breaker_art_presentation,
                        spawn_and_fade_speed_afterimages,
                        update_buster_charge_aura,
                        update_shield_bubble_visual,
                        update_player_stun_fx,
                        update_respawn_angel_platform_and_p1_marker,
                        drive_enemy_fighter_visuals,
                        update_enemy_health_bars,
                        update_wall_turret_visuals,
                        update_stage_feature_visuals,
                        update_wind_zone_visuals,
                        update_lightning_strike_visuals,
                        update_stage3_sky_lightning_and_stage4_lamp,
                        update_stage3_sky_barge_fx,
                        update_ground_contact_shadows_and_molten_fx,
                        spawn_ambient_foundry_embers,
                    )
                        .chain(),
                    (
                        handle_combat_hit_and_shot_fx,
                        handle_combat_visual_events,
                        moveset_fx::handle_moveset_visual_events,
                        moveset_fx::trigger_lethal_hit_ko_moment,
                        moveset_fx::drive_impact_slow_mo,
                        spawn_movement_particles,
                        spawn_knockback_smoke_trails,
                        handle_blast_zone_ko_flash,
                        update_hit_sparks_and_ko_beams,
                        update_slash_and_shockwave_fx,
                        tick_vfx_energy_materials,
                        update_follow_camera,
                        update_parallax_backdrop,
                        animated_backdrop::tick_animated_backdrops,
                        animate_hero_companion_light,
                    )
                        .chain(),
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                sprite_lit::sync_sprite_lit_materials.after(TransformSystems::Propagate),
            );
}

fn load_nearest_texture_if_exists(
    asset_server: &AssetServer,
    rel_path: &str,
) -> Option<Handle<Image>> {
    if Path::new("assets").join(rel_path).exists() {
        Some(
            asset_server
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.is_srgb = true;
                    s.sampler = ImageSampler::nearest();
                })
                .load(rel_path.to_string()),
        )
    } else {
        warn!(
            "Optional Foundry texture missing at assets/{}; using fallback visuals.",
            rel_path
        );
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn load_foundry_art_assets(
    asset_server: Res<AssetServer>,
    mut foundry: ResMut<FoundryArtAssets>,
    mut cryo: ResMut<CryoArtAssets>,
    mut spire: ResMut<SpireArtAssets>,
    mut aegis: ResMut<AegisArtAssets>,
    mut vfx: ResMut<VfxArtAssets>,
) {
    foundry.bg_far =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_bg_far.png");
    foundry.bg_mid =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_bg_mid.png");
    foundry.bg_near =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_bg_near.png");
    foundry.tile_metal =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_tile_metal.png");
    foundry.tile_trim_top =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_tile_trim_top.png");
    foundry.tile_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_tile_wall.png");
    foundry.platform_oneway = load_nearest_texture_if_exists(
        &asset_server,
        "textures/foundry/foundry_platform_oneway.png",
    );
    foundry.platform_moving = load_nearest_texture_if_exists(
        &asset_server,
        "textures/foundry/foundry_platform_moving.png",
    );
    foundry.breakable_wall = load_nearest_texture_if_exists(
        &asset_server,
        "textures/foundry/foundry_breakable_wall.png",
    );
    foundry.boost_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_boost_pad.png");
    foundry.jump_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_jump_pad.png");
    foundry.spikes =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_spikes.png");
    foundry.turret =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_turret.png");
    foundry.checkpoint =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_checkpoint.png");
    foundry.core =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_core.png");
    foundry.relic =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_relic.png");
    foundry.heal =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_heal.png");
    foundry.lava_strip =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_lava_strip.png");
    foundry.molten_cascade = load_nearest_texture_if_exists(
        &asset_server,
        "textures/foundry/foundry_molten_cascade.png",
    );
    foundry.lamp_fixture =
        load_nearest_texture_if_exists(&asset_server, "textures/foundry/foundry_lamp_fixture.png");

    // Stage 2: Cryo Conduit pixel-art environment textures
    cryo.bg_far = load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_bg_far.png");
    cryo.bg_mid = load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_bg_mid.png");
    cryo.bg_near = load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_bg_near.png");
    cryo.tile_metal =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_tile_metal.png");
    cryo.tile_trim_top =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_tile_trim_top.png");
    cryo.tile_ice_top =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_tile_ice_top.png");
    cryo.tile_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_tile_wall.png");
    cryo.platform_oneway =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_platform_oneway.png");
    cryo.platform_moving =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_platform_moving.png");
    cryo.breakable_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_breakable_wall.png");
    cryo.boost_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_boost_pad.png");
    cryo.jump_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_jump_pad.png");
    cryo.spikes = load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_spikes.png");
    cryo.turret = load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_turret.png");
    cryo.checkpoint =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_checkpoint.png");
    cryo.lava_strip =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_lava_strip.png");
    cryo.molten_cascade =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_molten_cascade.png");
    cryo.lamp_fixture =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_lamp_fixture.png");
    cryo.snowmobile =
        load_nearest_texture_if_exists(&asset_server, "textures/cryo/cryo_snowmobile.png");

    // Stage 3: Orbital Spire pixel-art environment textures (strict storm-indigo vs titanium/gold vs electric-violet!)
    spire.bg_far = load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_bg_far.png");
    spire.bg_mid = load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_bg_mid.png");
    spire.bg_near =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_bg_near.png");
    spire.tile_metal =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_tile_metal.png");
    spire.tile_trim_top =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_tile_trim_top.png");
    spire.tile_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_tile_wall.png");
    spire.platform_oneway =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_platform_oneway.png");
    spire.platform_moving =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_platform_moving.png");
    spire.mag_rail =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_mag_rail.png");
    spire.breakable_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_breakable_wall.png");
    spire.boost_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_boost_pad.png");
    spire.jump_pad =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_jump_pad.png");
    spire.spikes = load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_spikes.png");
    spire.turret = load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_turret.png");
    spire.checkpoint =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_checkpoint.png");
    spire.storm_horizon =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_storm_horizon.png");
    spire.storm_column =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_storm_column.png");
    spire.lamp_fixture =
        load_nearest_texture_if_exists(&asset_server, "textures/spire/spire_lamp_fixture.png");

    // Stage 4: Aegis Prime (*The Temporal Fracture*) Two-Eras pixel-art textures!
    aegis.bg_far = load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_bg_far.png");
    aegis.bg_mid = load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_bg_mid.png");
    aegis.bg_near =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_bg_near.png");
    aegis.tile_2085 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_tile_2085.png");
    aegis.tile_1700 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_tile_1700.png");
    aegis.tile_1700_oak =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_tile_1700_oak.png");
    aegis.trim_2085 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_trim_2085.png");
    aegis.trim_1700 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_trim_1700.png");
    aegis.tile_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_tile_wall.png");
    aegis.platform_2085 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_platform_2085.png");
    aegis.platform_1700 =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_platform_1700.png");
    aegis.platform_moving =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_platform_moving.png");
    aegis.breakable_wall =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_breakable_wall.png");
    aegis.chrono_bell =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_chrono_bell.png");
    aegis.spikes = load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_spikes.png");
    aegis.turret = load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_turret.png");
    aegis.checkpoint =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_checkpoint.png");
    aegis.void_horizon =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_void_horizon.png");
    aegis.rift_column =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_rift_column.png");
    aegis.lamp_fixture =
        load_nearest_texture_if_exists(&asset_server, "textures/aegis/aegis_lamp_fixture.png");

    // Sculpted 32-bit pixel-art VFX textures
    vfx.buster_pellet =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_buster_pellet.png");
    vfx.buster_charged =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_buster_charged.png");
    vfx.turret_bolt =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_turret_bolt.png");
    vfx.arcane_orb =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_arcane_orb.png");
    vfx.magma_wave =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_magma_wave.png");
    vfx.emitter_nozzle =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_emitter_nozzle.png");
    vfx.respawn_platform =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_respawn_platform.png");
    vfx.beacon_crystal =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_beacon_crystal.png");
    vfx.shadow_oval =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_shadow_oval.png");
    vfx.smoke_puff =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_smoke_puff.png");
    vfx.star_spark =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_star_spark.png");
    vfx.p1_marker =
        load_nearest_texture_if_exists(&asset_server, "textures/vfx/vfx_p1_marker.png");
}

fn setup_pixel_cameras(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    primary_window: Query<&Window, With<PrimaryWindow>>,
) {
    commands.insert_resource(SharedVfxQuadMesh(meshes.add(Rectangle::new(1.0, 1.0))));
    let mut canvas_image = Image::new_target_texture(
        VIRTUAL_WIDTH,
        VIRTUAL_HEIGHT,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    canvas_image.sampler = ImageSampler::nearest();
    let canvas_handle = images.add(canvas_image);
    commands.insert_resource(PixelCanvasImage(canvas_handle.clone()));

    let initial_viewport = primary_window
        .single()
        .map(|w| compute_integer_viewport(w.width(), w.height(), VIRTUAL_WIDTH, VIRTUAL_HEIGHT))
        .unwrap_or_else(|_| {
            compute_integer_viewport(
                (VIRTUAL_WIDTH * 2) as f32,
                (VIRTUAL_HEIGHT * 2) as f32,
                VIRTUAL_WIDTH,
                VIRTUAL_HEIGHT,
            )
        });

    let start_cam = Vec2::new(-180.0, 20.0);

    commands.spawn((
        Name::new("PixelWorldCamera"),
        PixelWorldCamera {
            smooth_pos: start_cam,
            look_ahead: Vec2::ZERO,
        },
        Camera2d,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.03, 0.04, 0.08)),
            ..default()
        },
        Transform::from_xyz(start_cam.x, start_cam.y, 0.0),
        RenderTarget::Image(canvas_handle.clone().into()),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width: VIRTUAL_WIDTH as f32,
                height: VIRTUAL_HEIGHT as f32,
            },
            ..OrthographicProjection::default_2d()
        }),
        Hdr,
        Tonemapping::TonyMcMapface,
        DebandDither::Enabled,
        Bloom {
            intensity: 0.24,
            low_frequency_boost: 0.52,
            low_frequency_boost_curvature: 0.85,
            high_pass_frequency: 0.92,
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::NATURAL
        },
        Msaa::Off,
        RenderLayers::layer(WORLD_RENDER_LAYER),
    ))
    .with_children(|cam| {
        // Crisp 3-frame chromatic era-shift screen flash overlay attached to PixelWorldCamera!
        cam.spawn((
            Name::new("EraShiftFlashOverlay"),
            EraShiftFlashOverlay,
            Sprite {
                color: Color::srgba(1.0, 0.72, 0.35, 0.0),
                custom_size: Some(Vec2::new(
                    (VIRTUAL_WIDTH + 64) as f32,
                    (VIRTUAL_HEIGHT + 64) as f32,
                )),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 12.0),
            RenderLayers::layer(WORLD_RENDER_LAYER),
        ));
        moveset_fx::spawn_breaker_art_dim_overlay(cam);
    });

    commands.spawn((
        Name::new("OuterDisplayCamera"),
        OuterDisplayCamera,
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        IsDefaultUiCamera,
        Msaa::Off,
        RenderLayers::layer(CANVAS_RENDER_LAYER),
    ));

    commands.spawn((
        Name::new("PixelCanvasSprite"),
        PixelCanvasSprite,
        Sprite::from_image(canvas_handle),
        Transform::from_scale(Vec3::new(
            initial_viewport.scale as f32,
            initial_viewport.scale as f32,
            1.0,
        )),
        RenderLayers::layer(CANVAS_RENDER_LAYER),
    ));
}

fn sync_canvas_integer_scale(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut resize_events: MessageReader<WindowResized>,
    mut primary_window: Query<&mut Window, With<PrimaryWindow>>,
    mut canvas_query: Query<&mut Transform, With<PixelCanvasSprite>>,
) {
    let mut force_resync = false;

    if let Ok(mut win) = primary_window.single_mut() {
        // Intercept macOS native exclusive/Spaces fullscreen (which can stall the Metal swapchain
        // or OBS Window Capture) and cleanly promote it to BorderlessFullscreen!
        if matches!(win.mode, WindowMode::Fullscreen(..)) {
            win.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
            force_resync = true;
        }

        // Clean BorderlessFullscreen toggle (`F11` or `Alt+Enter`)
        if let Some(k) = keys.as_deref() {
            let alt_held = k.pressed(KeyCode::AltLeft) || k.pressed(KeyCode::AltRight);
            let toggle = k.just_pressed(KeyCode::F11)
                || (alt_held && k.just_pressed(KeyCode::Enter));
            if toggle {
                win.mode = match win.mode {
                    WindowMode::Windowed => {
                        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                    }
                    _ => WindowMode::Windowed,
                };
                force_resync = true;
            }
        }
    }

    let resized = resize_events.read().last().map(|ev| (ev.width, ev.height));
    let target_dims = resized.or_else(|| {
        if force_resync {
            primary_window.single().ok().map(|w| (w.width(), w.height()))
        } else {
            primary_window.single().ok().map(|w| (w.width(), w.height()))
        }
    });

    if let Some((w, h)) = target_dims
        && let Ok(mut transform) = canvas_query.single_mut()
    {
        let viewport = compute_integer_viewport(w, h, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
        let scale = viewport.scale as f32;
        if (transform.scale.x - scale).abs() > 0.01 {
            transform.scale = Vec3::new(scale, scale, 1.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_stage_biome_backdrop(
    commands: &mut Commands,
    asset_server: &AssetServer,
    stage: StageId,
    backdrop_id: &str,
    foundry: &FoundryArtAssets,
    cryo: &CryoArtAssets,
    spire: &SpireArtAssets,
    aegis: &AegisArtAssets,
    shared_quad: &SharedVfxQuadMesh,
    vfx_materials: &mut Assets<VfxEnergyMaterial>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    let anim_far = animated_backdrop::load_animated_backdrop_layer(asset_server, backdrop_id, "far");
    let anim_mid = animated_backdrop::load_animated_backdrop_layer(asset_server, backdrop_id, "mid");
    let anim_near =
        animated_backdrop::load_animated_backdrop_layer(asset_server, backdrop_id, "near");

    let bg_far = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.bg_far.as_ref(),
        StageId::Stage2Cryo => cryo.bg_far.as_ref().or(foundry.bg_far.as_ref()),
        StageId::Stage3OrbitalSpire => spire.bg_far.as_ref().or(foundry.bg_far.as_ref()),
        StageId::Stage4AegisPrime => aegis.bg_far.as_ref().or(foundry.bg_far.as_ref()),
    };
    let bg_mid = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.bg_mid.as_ref(),
        StageId::Stage2Cryo => cryo.bg_mid.as_ref().or(foundry.bg_mid.as_ref()),
        StageId::Stage3OrbitalSpire => spire.bg_mid.as_ref().or(foundry.bg_mid.as_ref()),
        StageId::Stage4AegisPrime => aegis.bg_mid.as_ref().or(foundry.bg_mid.as_ref()),
    };
    let bg_near = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.bg_near.as_ref(),
        StageId::Stage2Cryo => cryo.bg_near.as_ref().or(foundry.bg_near.as_ref()),
        StageId::Stage3OrbitalSpire => spire.bg_near.as_ref().or(foundry.bg_near.as_ref()),
        StageId::Stage4AegisPrime => aegis.bg_near.as_ref().or(foundry.bg_near.as_ref()),
    };
    let horizon_strip = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.lava_strip.as_ref(),
        StageId::Stage2Cryo => cryo.lava_strip.as_ref().or(foundry.lava_strip.as_ref()),
        StageId::Stage3OrbitalSpire => spire.storm_horizon.as_ref().or(foundry.lava_strip.as_ref()),
        StageId::Stage4AegisPrime => aegis.void_horizon.as_ref().or(foundry.lava_strip.as_ref()),
    };
    let cascade_img = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.molten_cascade.as_ref(),
        StageId::Stage2Cryo => cryo
            .molten_cascade
            .as_ref()
            .or(foundry.molten_cascade.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .storm_column
            .as_ref()
            .or(foundry.molten_cascade.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .rift_column
            .as_ref()
            .or(foundry.molten_cascade.as_ref()),
    };
    let lamp_hood = match stage {
        StageId::Prologue | StageId::Stage1Foundry => foundry.lamp_fixture.as_ref(),
        StageId::Stage2Cryo => cryo.lamp_fixture.as_ref().or(foundry.lamp_fixture.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .lamp_fixture
            .as_ref()
            .or(foundry.lamp_fixture.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .lamp_fixture
            .as_ref()
            .or(foundry.lamp_fixture.as_ref()),
    };

    let far_default_color = match stage {
        StageId::Stage2Cryo => Color::srgba(0.94, 0.96, 1.0, 1.0),
        StageId::Stage3OrbitalSpire => Color::srgba(0.62, 0.58, 0.76, 1.0),
        StageId::Stage4AegisPrime => Color::srgba(0.66, 0.58, 0.72, 1.0),
        StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.72, 0.76, 0.88, 1.0),
    };
    if let Some(anim) = anim_far {
        let color = anim
            .manifest
            .tint
            .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
            .unwrap_or(far_default_color);
        let factor_x = anim.manifest.parallax_x.unwrap_or(0.18);
        let factor_y = anim.manifest.parallax_y.unwrap_or(0.08);
        let first_rect = anim.manifest.frame_rect(0);
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxFar_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x,
                    factor_y,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -26.0,
                },
                animated_backdrop::AnimatedBackdropSprite::new(anim.manifest.clone()),
                Sprite {
                    image: anim.image.clone(),
                    rect: Some(first_rect),
                    color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -26.0),
                world_layer.clone(),
            ));
        }
    } else if let Some(bg_far) = bg_far {
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxFar_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x: 0.18,
                    factor_y: 0.08,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -26.0,
                },
                Sprite {
                    image: bg_far.clone(),
                    color: far_default_color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -26.0),
                world_layer.clone(),
            ));
        }
    } else {
        let grid_color = Color::srgb(0.06, 0.09, 0.14);
        for x in (-448..=1920).step_by(64) {
            commands.spawn((
                StageBackdropEntity,
                Sprite {
                    color: grid_color,
                    custom_size: Some(Vec2::new(1.0, 1080.0)),
                    ..default()
                },
                Transform::from_xyz(x as f32, 160.0, -20.0),
                world_layer.clone(),
            ));
        }
        for y in (-256..=640).step_by(64) {
            commands.spawn((
                StageBackdropEntity,
                Sprite {
                    color: grid_color,
                    custom_size: Some(Vec2::new(2400.0, 1.0)),
                    ..default()
                },
                Transform::from_xyz(720.0, y as f32, -20.0),
                world_layer.clone(),
            ));
        }
    }

    let mid_default_color = match stage {
        StageId::Stage2Cryo => Color::srgba(0.90, 0.94, 1.0, 0.96),
        StageId::Stage3OrbitalSpire => Color::srgba(0.56, 0.54, 0.70, 0.92),
        StageId::Stage4AegisPrime => Color::srgba(0.58, 0.52, 0.64, 0.90),
        StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.74, 0.78, 0.88, 0.92),
    };
    if let Some(anim) = anim_mid {
        let color = anim
            .manifest
            .tint
            .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
            .unwrap_or(mid_default_color);
        let factor_x = anim.manifest.parallax_x.unwrap_or(0.42);
        let factor_y = anim.manifest.parallax_y.unwrap_or(0.18);
        let first_rect = anim.manifest.frame_rect(0);
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxMid_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x,
                    factor_y,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -16.0,
                },
                animated_backdrop::AnimatedBackdropSprite::new(anim.manifest.clone()),
                Sprite {
                    image: anim.image.clone(),
                    rect: Some(first_rect),
                    color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -16.0),
                world_layer.clone(),
            ));
        }
    } else if let Some(bg_mid) = bg_mid {
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxMid_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x: 0.42,
                    factor_y: 0.18,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -16.0,
                },
                Sprite {
                    image: bg_mid.clone(),
                    color: mid_default_color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -16.0),
                world_layer.clone(),
            ));
        }
    }

    let near_default_color = match stage {
        StageId::Stage2Cryo => Color::srgba(0.84, 0.88, 0.96, 0.88),
        StageId::Stage3OrbitalSpire => Color::srgba(0.46, 0.44, 0.60, 0.74),
        StageId::Stage4AegisPrime => Color::srgba(0.50, 0.44, 0.56, 0.72),
        StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.60, 0.65, 0.78, 0.74),
    };
    if let Some(anim) = anim_near {
        let color = anim
            .manifest
            .tint
            .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
            .unwrap_or(near_default_color);
        let factor_x = anim.manifest.parallax_x.unwrap_or(0.68);
        let factor_y = anim.manifest.parallax_y.unwrap_or(0.26);
        let first_rect = anim.manifest.frame_rect(0);
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxNear_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x,
                    factor_y,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -10.5,
                },
                animated_backdrop::AnimatedBackdropSprite::new(anim.manifest.clone()),
                Sprite {
                    image: anim.image.clone(),
                    rect: Some(first_rect),
                    color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -10.5),
                world_layer.clone(),
            ));
        }
    } else if let Some(bg_near) = bg_near {
        for tile_index in -1..=1 {
            commands.spawn((
                Name::new(format!("StageParallaxNear_{tile_index}")),
                StageBackdropEntity,
                ParallaxLayer {
                    factor_x: 0.68,
                    factor_y: 0.26,
                    tile_index,
                    tile_width: VIRTUAL_WIDTH as f32,
                    z: -10.5,
                },
                Sprite {
                    image: bg_near.clone(),
                    color: near_default_color,
                    custom_size: Some(Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32)),
                    ..default()
                },
                Transform::from_xyz(tile_index as f32 * VIRTUAL_WIDTH as f32, 20.0, -10.5),
                world_layer.clone(),
            ));
        }
    }

    // Dimmed atmospheric abyss horizon: molten slag (Stage 1), nitrogen mist (Stage 2), storm deck (Stage 3), or temporal void (Stage 4)
    if let Some(lava_img) = horizon_strip {
        let horizon_col = match stage {
            StageId::Stage2Cryo => Color::srgba(0.56, 0.76, 0.92, 0.86),
            StageId::Stage3OrbitalSpire => Color::srgba(0.46, 0.42, 0.66, 0.88),
            StageId::Stage4AegisPrime => Color::srgba(0.64, 0.36, 0.44, 0.88),
            StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.66, 0.48, 0.35, 0.90),
        };
        let pool_col = match stage {
            StageId::Stage2Cryo => Color::srgb(0.08, 0.22, 0.38),
            StageId::Stage3OrbitalSpire => Color::srgb(0.08, 0.07, 0.16),
            StageId::Stage4AegisPrime => Color::srgb(0.10, 0.04, 0.12),
            StageId::Prologue | StageId::Stage1Foundry => Color::srgb(0.44, 0.18, 0.08),
        };
        let (horizon_center_x, horizon_width) = match stage {
            StageId::Stage2Cryo => (9800.0_f32, 21800.0_f32),
            StageId::Stage3OrbitalSpire => (5000.0_f32, 11800.0_f32),
            StageId::Stage4AegisPrime => (6000.0_f32, 14200.0_f32),
            // Wide enough for the Citadel and for Foundry Act 1, which runs to x ~ 11,000.
            StageId::Prologue | StageId::Stage1Foundry => (5600.0_f32, 12800.0_f32),
        };
        commands.spawn((
            Name::new("StageAbyssHorizon"),
            StageBackdropEntity,
            MoltenFlowVisual {
                base_pos: Vec2::new(horizon_center_x, -108.0),
                phase: 0.0,
                is_lava_horizon: true,
                stage,
            },
            Sprite {
                image: lava_img.clone(),
                color: horizon_col,
                custom_size: Some(Vec2::new(horizon_width, 28.0)),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: false,
                    stretch_value: 1.0,
                },
                ..default()
            },
            Transform::from_xyz(horizon_center_x, -108.0, -7.8),
            world_layer.clone(),
        ));
        commands.spawn((
            Name::new("StageAbyssPool"),
            StageBackdropEntity,
            Sprite {
                color: pool_col,
                custom_size: Some(Vec2::new(horizon_width, 120.0)),
                ..default()
            },
            Transform::from_xyz(horizon_center_x, -178.0, -8.2),
            world_layer.clone(),
        ));
    }

    // Full-height background smelter pours (Stage 1), coolant waterfalls (Stage 2), storm columns (Stage 3), or temporal rifts (Stage 4)
    if let Some(cas_img) = cascade_img {
        let cas_col = match stage {
            StageId::Stage2Cryo => Color::srgba(0.36, 0.52, 0.70, 0.34),
            StageId::Stage3OrbitalSpire => Color::srgba(0.54, 0.42, 0.82, 0.26),
            StageId::Stage4AegisPrime => Color::srgba(0.76, 0.32, 0.34, 0.24),
            StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.62, 0.46, 0.34, 0.58),
        };
        let cas_light = match stage {
            StageId::Stage2Cryo => LinearRgba::new(0.26, 0.76, 1.0, 1.0),
            StageId::Stage3OrbitalSpire => LinearRgba::new(0.62, 0.36, 1.0, 1.0),
            StageId::Stage4AegisPrime => LinearRgba::new(0.95, 0.34, 0.22, 1.0),
            StageId::Prologue | StageId::Stage1Foundry => LinearRgba::new(0.95, 0.46, 0.16, 1.0),
        };
        let mist_col = match stage {
            StageId::Stage2Cryo => Color::srgba(0.56, 0.82, 0.98, 0.48),
            StageId::Stage3OrbitalSpire => Color::srgba(0.64, 0.46, 0.96, 0.36),
            StageId::Stage4AegisPrime => Color::srgba(0.92, 0.48, 0.28, 0.34),
            StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.84, 0.52, 0.28, 0.48),
        };
        let cascade_positions: &[(f32, bool)] = match stage {
            StageId::Stage2Cryo => &[
                // Sparse distant alpine glacier waterfalls at scenic ravines (ZERO indoor pipes or Borealis crater obstructions!)
                (520.0, true),
                (1875.0, true),
                (4400.0, true),
                (6100.0, true),
                (8850.0, true),
                (10300.0, true),
                (12700.0, true),
                (15835.0, true),
                (18140.0, true),
            ],
            StageId::Stage3OrbitalSpire => &[
                (520.0, true),
                (1500.0, false),
                (2620.0, false),
                (3700.0, true),
                (4550.0, false),
                (5240.0, false),
                (6560.0, true),
                (7720.0, false),
                (8700.0, true),
                (9470.0, false),
            ],
            StageId::Stage4AegisPrime => &[
                (280.0, true),
                (1280.0, false),
                (2240.0, true),
                (3220.0, false),
                (4240.0, false),
                (5320.0, true),
                (6380.0, false),
                (7420.0, true),
                (8540.0, false),
                (9680.0, true),
                (10820.0, true),
                (11920.0, false),
            ],
            StageId::Prologue | StageId::Stage1Foundry => &[
                (26.0, true),
                (340.0, true),
                (1260.0, false),
                (1580.0, false),
                (2435.0, true),
                (3310.0, true),
                (3785.0, false),
                (4135.0, false),
                (5620.0, false),
                (6940.0, false),
                (7280.0, false),
                (7975.0, true),
                (8660.0, false),
                (9080.0, false),
            ],
        };
        for (idx, &(cx, splash_lava)) in cascade_positions.iter().enumerate() {
            let cy = 440.0_f32;
            let h = 1160.0_f32;
            commands.spawn((
                Name::new(format!("StageBackdropCascade_{idx}")),
                StageBackdropEntity,
                MoltenFlowVisual {
                    base_pos: Vec2::new(cx, cy),
                    phase: idx as f32 * 0.9,
                    is_lava_horizon: false,
                    stage,
                },
                Sprite {
                    image: cas_img.clone(),
                    color: cas_col,
                    custom_size: Some(Vec2::new(26.0, h)),
                    image_mode: SpriteImageMode::Tiled {
                        tile_x: false,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..default()
                },
                PointLight2d {
                    color: cas_light,
                    intensity: 0.90,
                    radius: 210.0,
                    height: 44.0,
                    falloff: 1.4,
                },
                Transform::from_xyz(cx, cy, -9.2),
                world_layer.clone(),
            ));
            if splash_lava {
                commands.spawn((
                    StageBackdropEntity,
                    Sprite {
                        color: mist_col,
                        custom_size: Some(Vec2::new(40.0, 9.0)),
                        ..default()
                    },
                    Transform::from_xyz(cx, -96.0, -7.6),
                    world_layer.clone(),
                ));
            }
        }
    }

    // Full-stage industrial (Stage 1), cryogenic (Stage 2), or orbital floodlight (Stage 3) lamps!
    let lamps: &[(f32, f32, LinearRgba, f32)] = match stage {
        StageId::Stage2Cryo => &[
            // Open-air alpine moonlight & aurora illumination (no indoor ceiling fixtures!)
            // Sector 1: Downhill Snowy Mountain Ridge
            (-210.0, 520.0, LinearRgba::new(0.62, 0.86, 1.0, 1.0), 380.0),
            (180.0, 415.0, LinearRgba::new(0.58, 0.84, 1.0, 1.0), 390.0),
            (580.0, 390.0, LinearRgba::new(0.44, 0.92, 0.94, 1.0), 400.0),
            (1050.0, 240.0, LinearRgba::new(0.58, 0.82, 1.0, 1.0), 380.0),
            // Sector 2 & 3: Alpine Glideway & Frost Peak Outpost
            (1560.0, 260.0, LinearRgba::new(0.52, 0.88, 1.0, 1.0), 400.0),
            (2260.0, 240.0, LinearRgba::new(0.56, 0.84, 1.0, 1.0), 390.0),
            (2370.0, 8.0, LinearRgba::new(0.48, 0.84, 1.0, 1.0), 280.0),
            (2820.0, 280.0, LinearRgba::new(0.56, 0.88, 1.0, 1.0), 420.0),
            (3220.0, 280.0, LinearRgba::new(0.62, 0.80, 1.0, 1.0), 420.0),
            // Sector 4: Extended 3x Glacier Ridge Expressway (20-25s Playable Snowmobile Run!)
            (3720.0, 230.0, LinearRgba::new(0.74, 0.90, 1.0, 1.0), 440.0),
            (4350.0, 290.0, LinearRgba::new(0.56, 0.88, 1.0, 1.0), 440.0),
            (5000.0, 260.0, LinearRgba::new(0.46, 0.92, 0.96, 1.0), 440.0),
            (5650.0, 240.0, LinearRgba::new(0.62, 0.88, 1.0, 1.0), 450.0),
            (6350.0, 290.0, LinearRgba::new(0.52, 0.94, 0.92, 1.0), 450.0),
            (7000.0, 280.0, LinearRgba::new(0.60, 0.88, 1.0, 1.0), 450.0),
            (7520.0, 360.0, LinearRgba::new(0.50, 0.94, 0.96, 1.0), 460.0),
            (8250.0, 240.0, LinearRgba::new(0.58, 0.86, 1.0, 1.0), 450.0),
            (9000.0, 290.0, LinearRgba::new(0.46, 0.92, 0.96, 1.0), 450.0),
            (9700.0, 270.0, LinearRgba::new(0.62, 0.88, 1.0, 1.0), 450.0),
            (10450.0, 330.0, LinearRgba::new(0.54, 0.92, 0.96, 1.0), 460.0),
            (11180.0, 390.0, LinearRgba::new(0.72, 0.88, 1.0, 1.0), 450.0),
            // Sector 6: Lockdown Arena #2
            (11760.0, 470.0, LinearRgba::new(0.52, 0.90, 1.0, 1.0), 430.0),
            (12140.0, 470.0, LinearRgba::new(0.60, 0.80, 1.0, 1.0), 430.0),
            // Sector 7: Great Alpine Split
            (12940.0, 540.0, LinearRgba::new(0.54, 0.90, 1.0, 1.0), 410.0),
            (13600.0, 545.0, LinearRgba::new(0.62, 0.84, 1.0, 1.0), 410.0),
            (14180.0, 440.0, LinearRgba::new(0.52, 0.90, 1.0, 1.0), 410.0),
            (13300.0, 130.0, LinearRgba::new(0.44, 0.86, 1.0, 1.0), 360.0),
            (13860.0, 130.0, LinearRgba::new(0.54, 0.80, 1.0, 1.0), 360.0),
            (14660.0, 380.0, LinearRgba::new(0.52, 0.90, 0.96, 1.0), 400.0),
            // Sector 8 & 9: Avalanche Expressway & Summit Vault
            (15360.0, 340.0, LinearRgba::new(0.52, 0.90, 1.0, 1.0), 420.0),
            (16160.0, 330.0, LinearRgba::new(0.58, 0.84, 1.0, 1.0), 420.0),
            (16720.0, 375.0, LinearRgba::new(0.54, 0.90, 1.0, 1.0), 430.0),
            (17100.0, 375.0, LinearRgba::new(0.64, 0.80, 1.0, 1.0), 430.0),
            // Sector 10A/10B: Permafrost Ascent & Borealis Open-Air Glacier Summit Crater
            (17760.0, 410.0, LinearRgba::new(0.54, 0.88, 1.0, 1.0), 410.0),
            (18640.0, 450.0, LinearRgba::new(0.58, 0.84, 1.0, 1.0), 420.0),
            (19240.0, 510.0, LinearRgba::new(0.46, 0.94, 0.96, 1.0), 480.0),
            (19660.0, 510.0, LinearRgba::new(0.62, 0.84, 1.0, 1.0), 480.0),
        ],
        StageId::Stage3OrbitalSpire => &[
            // Warm gold-white orbital deck floodlights + subtle violet spire beacons for crisp figure contrast!
            (-180.0, 185.0, LinearRgba::new(1.0, 0.86, 0.54, 1.0), 340.0),
            (260.0, 190.0, LinearRgba::new(0.76, 0.56, 1.0, 1.0), 360.0),
            (780.0, 210.0, LinearRgba::new(1.0, 0.88, 0.58, 1.0), 360.0),
            (1260.0, 255.0, LinearRgba::new(0.78, 0.54, 1.0, 1.0), 370.0),
            (1820.0, 390.0, LinearRgba::new(1.0, 0.84, 0.48, 1.0), 380.0),
            (2480.0, 365.0, LinearRgba::new(0.76, 0.46, 1.0, 1.0), 400.0),
            (2840.0, 365.0, LinearRgba::new(1.0, 0.86, 0.54, 1.0), 400.0),
            (3420.0, 310.0, LinearRgba::new(0.78, 0.44, 1.0, 1.0), 380.0),
            (3950.0, 330.0, LinearRgba::new(1.0, 0.86, 0.56, 1.0), 380.0),
            (4520.0, 460.0, LinearRgba::new(0.76, 0.50, 1.0, 1.0), 390.0),
            (4480.0, 225.0, LinearRgba::new(1.0, 0.84, 0.52, 1.0), 340.0),
            (5240.0, 410.0, LinearRgba::new(0.72, 0.46, 1.0, 1.0), 390.0),
            (5550.0, 505.0, LinearRgba::new(1.0, 0.86, 0.56, 1.0), 380.0),
            (6180.0, 315.0, LinearRgba::new(0.80, 0.52, 1.0, 1.0), 380.0),
            (6560.0, 440.0, LinearRgba::new(1.0, 0.88, 0.60, 1.0), 440.0),
            (6940.0, 635.0, LinearRgba::new(0.76, 0.50, 1.0, 1.0), 390.0),
            (7540.0, 555.0, LinearRgba::new(0.78, 0.46, 1.0, 1.0), 420.0),
            (7920.0, 555.0, LinearRgba::new(1.0, 0.86, 0.56, 1.0), 420.0),
            (8460.0, 515.0, LinearRgba::new(0.78, 0.44, 1.0, 1.0), 390.0),
            (8960.0, 515.0, LinearRgba::new(1.0, 0.86, 0.56, 1.0), 390.0),
            (9320.0, 565.0, LinearRgba::new(0.82, 0.48, 1.0, 1.0), 450.0),
            (9640.0, 565.0, LinearRgba::new(1.0, 0.88, 0.62, 1.0), 450.0),
        ],
        StageId::Stage4AegisPrime => &[
            // Alternating warm 1700s colonial amber streetlamps & ivory-gold 2085 Aegis beacons!
            (-180.0, 195.0, LinearRgba::new(1.0, 0.78, 0.36, 1.0), 360.0),
            (360.0, 210.0, LinearRgba::new(1.0, 0.42, 0.28, 1.0), 370.0),
            (940.0, 235.0, LinearRgba::new(1.0, 0.80, 0.44, 1.0), 380.0),
            (1640.0, 295.0, LinearRgba::new(0.42, 0.88, 1.0, 1.0), 400.0),
            (2380.0, 305.0, LinearRgba::new(1.0, 0.76, 0.34, 1.0), 400.0),
            (3120.0, 315.0, LinearRgba::new(1.0, 0.44, 0.28, 1.0), 400.0),
            (3760.0, 385.0, LinearRgba::new(1.0, 0.42, 0.28, 1.0), 420.0),
            (4160.0, 385.0, LinearRgba::new(1.0, 0.84, 0.48, 1.0), 420.0),
            (4880.0, 425.0, LinearRgba::new(0.45, 0.90, 1.0, 1.0), 420.0),
            (5620.0, 425.0, LinearRgba::new(1.0, 0.46, 0.28, 1.0), 420.0),
            (6340.0, 425.0, LinearRgba::new(1.0, 0.78, 0.38, 1.0), 420.0),
            (7260.0, 445.0, LinearRgba::new(0.42, 0.90, 1.0, 1.0), 420.0),
            (8060.0, 465.0, LinearRgba::new(1.0, 0.42, 0.30, 1.0), 430.0),
            (8760.0, 475.0, LinearRgba::new(1.0, 0.82, 0.44, 1.0), 430.0),
            (9640.0, 500.0, LinearRgba::new(0.42, 0.90, 1.0, 1.0), 450.0),
            (10220.0, 500.0, LinearRgba::new(1.0, 0.78, 0.40, 1.0), 450.0),
            (10880.0, 520.0, LinearRgba::new(1.0, 0.78, 0.40, 1.0), 430.0),
            (11480.0, 550.0, LinearRgba::new(1.0, 0.40, 0.26, 1.0), 470.0),
            (11880.0, 550.0, LinearRgba::new(1.0, 0.84, 0.46, 1.0), 470.0),
        ],
        StageId::Prologue | StageId::Stage1Foundry => &[
            (-220.0, 130.0, LinearRgba::new(0.24, 0.88, 1.0, 1.0), 290.0),
            (140.0, 165.0, LinearRgba::new(0.32, 0.84, 1.0, 1.0), 300.0),
            (540.0, 240.0, LinearRgba::new(1.0, 0.56, 0.18, 1.0), 320.0),
            (820.0, 395.0, LinearRgba::new(0.28, 0.88, 1.0, 1.0), 340.0),
            (1240.0, 415.0, LinearRgba::new(1.0, 0.54, 0.18, 1.0), 380.0),
            (1600.0, 415.0, LinearRgba::new(1.0, 0.62, 0.22, 1.0), 380.0),
            (2060.0, 405.0, LinearRgba::new(0.26, 0.90, 1.0, 1.0), 360.0),
            (2520.0, 415.0, LinearRgba::new(1.0, 0.50, 0.18, 1.0), 360.0),
            (2980.0, 425.0, LinearRgba::new(1.0, 0.58, 0.20, 1.0), 360.0),
            (3480.0, 415.0, LinearRgba::new(0.26, 0.88, 1.0, 1.0), 370.0),
            (3980.0, 420.0, LinearRgba::new(1.0, 0.52, 0.18, 1.0), 370.0),
            (4480.0, 425.0, LinearRgba::new(0.30, 0.86, 1.0, 1.0), 370.0),
            (4980.0, 425.0, LinearRgba::new(1.0, 0.50, 0.18, 1.0), 380.0),
            (5480.0, 430.0, LinearRgba::new(0.32, 0.88, 1.0, 1.0), 380.0),
            (5980.0, 425.0, LinearRgba::new(1.0, 0.46, 0.22, 1.0), 380.0),
            (6480.0, 415.0, LinearRgba::new(0.28, 0.90, 1.0, 1.0), 370.0),
            (6920.0, 425.0, LinearRgba::new(0.28, 0.92, 1.0, 1.0), 390.0),
            (7300.0, 425.0, LinearRgba::new(0.68, 0.36, 1.0, 1.0), 390.0),
            (7780.0, 410.0, LinearRgba::new(1.0, 0.34, 0.22, 1.0), 370.0),
            (8240.0, 410.0, LinearRgba::new(1.0, 0.46, 0.18, 1.0), 380.0),
            (8680.0, 430.0, LinearRgba::new(1.0, 0.44, 0.14, 1.0), 420.0),
            (9060.0, 430.0, LinearRgba::new(1.0, 0.62, 0.18, 1.0), 430.0),
        ],
    };

    for &(lx, ly, color, radius) in lamps {
        let mut lamp = commands.spawn((
            StageBackdropEntity,
            PointLight2d {
                color,
                intensity: if stage == StageId::Stage2Cryo { 2.35 } else { 2.05 },
                radius,
                height: 52.0,
                falloff: 1.35,
            },
            Transform::from_xyz(lx, ly, -4.0),
            Visibility::default(),
        ));
        // Stage 2 is an open-air alpine mountain biome: keep soft moonlight/aurora point lighting
        // with ZERO floating indoor ceiling lamp hoods or ceiling light cones in the sky!
        if stage == StageId::Stage2Cryo {
            continue;
        }
        let cone_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::LAMP_LIGHT_CONE, 0.0, 0.0, 1.0),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: Vec4::new(color.red * 0.95, color.green * 0.95, color.blue * 0.95, 0.16),
                color_b: Vec4::new(
                    (color.red + 0.35).min(1.4),
                    (color.green + 0.35).min(1.4),
                    (color.blue + 0.35).min(1.4),
                    1.0,
                ),
            },
        });
        lamp.with_children(|parent| {
            parent.spawn((
                AnimatedVfxEnergy {
                    phase_offset: lx * 0.013,
                },
                Mesh2d(shared_quad.0.clone()),
                MeshMaterial2d(cone_mat),
                Transform::from_xyz(0.0, -60.0, -0.3).with_scale(Vec3::new(86.0, 118.0, 1.0)),
                world_layer.clone(),
            ));
            if let Some(hood) = lamp_hood {
                parent.spawn((
                    Sprite {
                        image: hood.clone(),
                        custom_size: Some(Vec2::new(28.0, 14.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 4.0, 0.1),
                    world_layer.clone(),
                ));
            }
            parent.spawn((
                Sprite {
                    color: Color::linear_rgb(color.red * 3.8, color.green * 3.8, color.blue * 3.8),
                    custom_size: Some(Vec2::new(14.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, -2.0, 0.2),
                world_layer.clone(),
            ));
        });
    }

    // Stage 3 Orbital Spire: layered distant forked lightning silhouettes in the storm-indigo sky parallax
    // (strictly dimmed at z = -18.5 behind mid/near parallax and foreground titanium/gold platforms!).
    if stage == StageId::Stage3OrbitalSpire {
        let bolt_specs: &[(f32, f32, f32, f32)] = &[
            (-235.0, 132.0, 0.25, 2.65),
            (-115.0, 152.0, 1.10, 3.15),
            (18.0, 146.0, 2.05, 2.40),
            (142.0, 158.0, 0.72, 2.90),
            (256.0, 138.0, 1.84, 3.35),
        ];
        for (b_idx, &(ox, y_top, phase, period)) in bolt_specs.iter().enumerate() {
            let mut cursor_x = ox;
            let mut cursor_y = y_top;
            let zigs: &[(f32, f32)] = &[
                (-12.0, -34.0),
                (16.0, -32.0),
                (-18.0, -36.0),
                (12.0, -34.0),
                (-10.0, -30.0),
            ];
            for (s_idx, &(dx, dy)) in zigs.iter().enumerate() {
                let sign = if b_idx % 2 == 0 { 1.0 } else { -1.0 };
                let ndx = dx * sign;
                let mid_x = cursor_x + ndx * 0.5;
                let mid_y = cursor_y + dy * 0.5;
                let seg_len = (ndx * ndx + dy * dy).sqrt();
                let seg_ang = dy.atan2(ndx);
                commands.spawn((
                    Name::new(format!("Stage3SkyBolt_{b_idx}_{s_idx}")),
                    StageBackdropEntity,
                    Stage3SkyLightningBolt {
                        screen_offset_x: mid_x,
                        y_offset: mid_y,
                        phase,
                        period,
                        is_branch: false,
                    },
                    Sprite {
                        color: Color::srgba(0.76, 0.68, 1.0, 0.0),
                        custom_size: Some(Vec2::new(seg_len, if s_idx < 2 { 2.6 } else { 1.8 })),
                        ..default()
                    },
                    Transform::from_xyz(mid_x, mid_y, -18.5)
                        .with_rotation(Quat::from_rotation_z(seg_ang)),
                    world_layer.clone(),
                ));
                if s_idx == 1 || s_idx == 2 {
                    let fdx = -ndx * 1.35;
                    let fdy = dy * 0.85;
                    let flen = (fdx * fdx + fdy * fdy).sqrt();
                    let fang = fdy.atan2(fdx);
                    commands.spawn((
                        Name::new(format!("Stage3SkyFork_{b_idx}_{s_idx}")),
                        StageBackdropEntity,
                        Stage3SkyLightningBolt {
                            screen_offset_x: cursor_x + fdx * 0.5,
                            y_offset: cursor_y + fdy * 0.5,
                            phase,
                            period,
                            is_branch: true,
                        },
                        Sprite {
                            color: Color::srgba(0.68, 0.58, 0.98, 0.0),
                            custom_size: Some(Vec2::new(flen, 1.4)),
                            ..default()
                        },
                        Transform::from_xyz(cursor_x + fdx * 0.5, cursor_y + fdy * 0.5, -18.55)
                            .with_rotation(Quat::from_rotation_z(fang)),
                        world_layer.clone(),
                    ));
                }
                cursor_x += ndx;
                cursor_y += dy;
            }
        }

        // Stage 3 Lockdown Arena #2 (*High-Voltage Sky-Barge*, x = 7340..8100, y = 340):
        // True "Whole Stage Flying" Mute City / Big Blue kinetic arena!
        // 1. Sleek armored underside barge keel + twin blazing rear jet afterburners & 3 hover-jets
        commands.spawn((
            Name::new("Stage3SkyBargeKeel"),
            StageBackdropEntity,
            Sprite {
                color: Color::srgb(0.18, 0.21, 0.30),
                custom_size: Some(Vec2::new(768.0, 14.0)),
                ..default()
            },
            Transform::from_xyz(7720.0, 309.0, -1.7),
            world_layer.clone(),
        ));
        commands.spawn((
            Name::new("Stage3SkyBargeTrim"),
            StageBackdropEntity,
            Sprite {
                color: Color::linear_rgb(3.6, 2.2, 0.45),
                custom_size: Some(Vec2::new(756.0, 3.0)),
                ..default()
            },
            Transform::from_xyz(7720.0, 315.0, -1.6),
            world_layer.clone(),
        ));
        // Twin rear horizontal afterburner nacelles & glowing jet plumes on the left tail!
        for (idx, ty) in [322.0_f32, 306.0_f32].iter().enumerate() {
            commands.spawn((
                Name::new(format!("Stage3SkyBargeNacelle_{idx}")),
                StageBackdropEntity,
                Sprite {
                    color: Color::srgb(0.24, 0.28, 0.38),
                    custom_size: Some(Vec2::new(28.0, 12.0)),
                    ..default()
                },
                Transform::from_xyz(7336.0, *ty, -1.5),
                world_layer.clone(),
            ));
            commands.spawn((
                Name::new(format!("Stage3SkyBargeAfterburner_{idx}")),
                StageBackdropEntity,
                Stage3SkyBargeThruster {
                    base_len: 72.0,
                    phase: idx as f32 * 1.9,
                    horizontal: true,
                },
                Sprite {
                    color: if idx == 0 {
                        Color::linear_rgba(0.65, 4.6, 6.2, 0.92)
                    } else {
                        Color::linear_rgba(5.6, 2.6, 0.55, 0.92)
                    },
                    custom_size: Some(Vec2::new(72.0, 11.0)),
                    ..default()
                },
                PointLight2d {
                    color: if idx == 0 {
                        LinearRgba::new(0.32, 0.88, 1.0, 1.0)
                    } else {
                        LinearRgba::new(1.0, 0.56, 0.20, 1.0)
                    },
                    intensity: 3.4,
                    radius: 210.0,
                    height: 26.0,
                    falloff: 1.35,
                },
                Transform::from_xyz(7290.0, *ty, -1.45),
                world_layer.clone(),
            ));
        }
        // 3 downward plasma hover-stabilizer jets beneath the barge deck
        for (idx, jx) in [7480.0_f32, 7720.0_f32, 7960.0_f32].iter().enumerate() {
            commands.spawn((
                Name::new(format!("Stage3SkyBargeHoverJet_{idx}")),
                StageBackdropEntity,
                Stage3SkyBargeThruster {
                    base_len: 32.0,
                    phase: idx as f32 * 2.3,
                    horizontal: false,
                },
                Sprite {
                    color: Color::linear_rgba(0.85, 3.8, 6.0, 0.86),
                    custom_size: Some(Vec2::new(22.0, 32.0)),
                    ..default()
                },
                PointLight2d {
                    color: LinearRgba::new(0.45, 0.78, 1.0, 1.0),
                    intensity: 2.2,
                    radius: 150.0,
                    height: 20.0,
                    falloff: 1.4,
                },
                Transform::from_xyz(*jx, 290.0, -1.55),
                world_layer.clone(),
            ));
        }

        // 2. Rapidly scrolling storm-cloud banks whipping right-to-left behind the Sky-Barge!
        for i in 0..14u32 {
            let fi = i as f32;
            let lane_y = ((fi * 53.7) % 320.0) - 155.0;
            let width = 120.0 + ((i % 4) as f32) * 44.0;
            let height = 22.0 + ((i % 3) as f32) * 12.0;
            let speed = 380.0 + ((i % 5) as f32) * 65.0;
            commands.spawn((
                Name::new(format!("Stage3SkyBargeCloud_{i}")),
                StageBackdropEntity,
                Stage3SkyBargeBackdrop {
                    kind: SkyBargeLayerKind::StormCloud,
                    lane_y,
                    speed,
                    phase: fi * 67.3,
                    width,
                },
                Sprite {
                    color: Color::srgba(0.24, 0.22, 0.40, 0.42),
                    custom_size: Some(Vec2::new(width, height)),
                    ..default()
                },
                Transform::from_xyz(0.0, lane_y, -9.35),
                Visibility::Hidden,
                world_layer.clone(),
            ));
        }

        // 3. Towering steel orbital spire pylons racing past behind the barge!
        for i in 0..8u32 {
            let fi = i as f32;
            let width = 18.0 + ((i % 3) as f32) * 10.0;
            let speed = 720.0 + ((i % 3) as f32) * 165.0;
            commands
                .spawn((
                    Name::new(format!("Stage3SkyBargePylon_{i}")),
                    StageBackdropEntity,
                    Stage3SkyBargeBackdrop {
                        kind: SkyBargeLayerKind::SpirePylon,
                        lane_y: -12.0,
                        speed,
                        phase: fi * 112.0,
                        width,
                    },
                    Sprite {
                        color: Color::srgba(0.11, 0.12, 0.22, 0.78),
                        custom_size: Some(Vec2::new(width, 410.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, -9.05),
                    Visibility::Hidden,
                    world_layer.clone(),
                ))
                .with_children(|p| {
                    // Glowing amber/violet spire navigation beacon on every passing pylon!
                    p.spawn((
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgba(4.4, 2.8, 0.55, 0.85)
                            } else {
                                Color::linear_rgba(3.2, 1.4, 5.4, 0.85)
                            },
                            custom_size: Some(Vec2::new(width + 6.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 48.0 - (i % 3) as f32 * 42.0, 0.1),
                        world_layer.clone(),
                    ));
                });
        }

        // 4. High-speed storm wind-streaks & electric lightning speed-lines whipping past!
        for i in 0..26u32 {
            let fi = i as f32;
            let lane_y = ((fi * 83.1) % 340.0) - 170.0;
            let width = 34.0 + ((i % 5) as f32) * 20.0;
            let speed = 920.0 + ((i % 6) as f32) * 115.0;
            let is_volt = i % 3 == 0;
            commands.spawn((
                Name::new(format!("Stage3SkyBargeStreak_{i}")),
                StageBackdropEntity,
                Stage3SkyBargeBackdrop {
                    kind: SkyBargeLayerKind::SpeedStreak,
                    lane_y,
                    speed,
                    phase: fi * 43.9,
                    width,
                },
                Sprite {
                    color: if is_volt {
                        Color::linear_rgba(3.4, 1.8, 5.6, 0.72)
                    } else {
                        Color::linear_rgba(1.4, 2.2, 2.8, 0.56)
                    },
                    custom_size: Some(Vec2::new(width, if is_volt { 2.2 } else { 1.4 })),
                    ..default()
                },
                Transform::from_xyz(0.0, lane_y, -8.75),
                Visibility::Hidden,
                world_layer.clone(),
            ));
        }
    }

    // Stage 4 Architect Phase 2 & 3 Warping Space-Time Backdrop (hidden until Architect enters Phase >= 2!):
    // High-speed streaming star streaks, shattered 1700s timber/stone debris, and crimson-gold tunnel veil!
    if stage == StageId::Stage4AegisPrime {
        // Distinct 1700s Colonial Iron Streetlamp on Stage 4's fractured opening streetscape (x = -135, y = 28)
        // visibly contrasting warm colonial cobbles against the shattered 2085 obsidian ruins ahead!
        commands
            .spawn((
                Name::new("Stage4OpeningColonialStreetlamp"),
                StageBackdropEntity,
                Transform::from_xyz(-135.0, 28.0, -3.2),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // Wrought-iron base plinth + fluted post + lantern bracket
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.14, 0.13, 0.17),
                        custom_size: Some(Vec2::new(10.0, 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 4.0, 0.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.17, 0.16, 0.21),
                        custom_size: Some(Vec2::new(4.0, 62.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 35.0, 0.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.20, 0.19, 0.24),
                        custom_size: Some(Vec2::new(14.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(5.0, 64.0, 0.05),
                    world_layer.clone(),
                ));
                // Iron lantern cage cap & bottom
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.12, 0.11, 0.16),
                        custom_size: Some(Vec2::new(10.0, 12.0)),
                        ..default()
                    },
                    Transform::from_xyz(10.0, 58.0, 0.1),
                    world_layer.clone(),
                ));
                // Warm flickering 1700s lantern flame + warm amber PointLight2d
                parent.spawn((
                    Stage4OpeningLampFlame,
                    Sprite {
                        color: Color::linear_rgb(5.2, 3.3, 0.85),
                        custom_size: Some(Vec2::new(6.0, 8.0)),
                        ..default()
                    },
                    PointLight2d {
                        color: LinearRgba::new(1.0, 0.72, 0.30, 1.0),
                        intensity: 3.1,
                        radius: 210.0,
                        height: 28.0,
                        falloff: 1.35,
                    },
                    Transform::from_xyz(10.0, 58.0, 0.2),
                    world_layer.clone(),
                ));
            });

        commands.spawn((
            Name::new("ArchitectWarpSpaceVeil"),
            StageBackdropEntity,
            ArchitectWarpVeil,
            Sprite {
                color: Color::srgba(0.08, 0.02, 0.10, 0.0),
                custom_size: Some(Vec2::new(780.0, 440.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, -9.15),
            Visibility::Hidden,
            world_layer.clone(),
        ));
        for i in 0..32u32 {
            let fi = i as f32;
            let lane_y = ((fi * 73.13) % 360.0) - 180.0;
            let speed = 340.0 + ((i % 7) as f32) * 85.0;
            let len = 26.0 + ((i % 5) as f32) * 18.0;
            commands.spawn((
                Name::new(format!("ArchitectWarpStar_{i}")),
                StageBackdropEntity,
                WarpStarStreak {
                    lane_y,
                    base_speed: speed,
                    phase: fi * 29.7,
                    length: len,
                },
                Sprite {
                    color: Color::linear_rgba(4.8, 3.2, 1.4, 0.85),
                    custom_size: Some(Vec2::new(len, if i % 4 == 0 { 2.5 } else { 1.5 })),
                    ..default()
                },
                Transform::from_xyz(0.0, lane_y, -9.0),
                Visibility::Hidden,
                world_layer.clone(),
            ));
        }
        for i in 0..10u32 {
            let fi = i as f32;
            let lane_y = ((fi * 119.3) % 310.0) - 155.0;
            let is_oak = i % 2 == 0;
            commands.spawn((
                Name::new(format!("ArchitectWarpDebris_{i}")),
                StageBackdropEntity,
                WarpDebrisPiece {
                    lane_y,
                    speed: 145.0 + ((i % 4) as f32) * 48.0,
                    rot_speed: if is_oak { 1.35 } else { -1.1 },
                    phase: fi * 67.3,
                },
                Sprite {
                    color: if is_oak {
                        Color::srgba(0.46, 0.28, 0.16, 0.72)
                    } else {
                        Color::srgba(0.32, 0.26, 0.36, 0.68)
                    },
                    custom_size: Some(if is_oak {
                        Vec2::new(30.0, 8.0)
                    } else {
                        Vec2::new(20.0, 14.0)
                    }),
                    ..default()
                },
                Transform::from_xyz(0.0, lane_y, -8.85),
                Visibility::Hidden,
                world_layer.clone(),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_foundry_backdrop(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    spawn_stage_biome_backdrop(
        &mut commands,
        &asset_server,
        campaign.active_stage.art_stage(),
        campaign.active_backdrop_id(),
        &foundry,
        &cryo,
        &spire,
        &aegis,
        &shared_quad,
        &mut vfx_materials,
    );

    commands.spawn((
        Name::new("HeroCompanionLight"),
        HeroCompanionLight {
            angle: 0.4,
            orbit_radius_x: 74.0,
            orbit_radius_y: 42.0,
        },
        PointLight2d {
            color: LinearRgba::new(1.0, 0.72, 0.30, 1.0),
            intensity: 1.35,
            radius: 185.0,
            height: 30.0,
            falloff: 1.5,
        },
        Sprite {
            color: Color::linear_rgb(4.2, 2.4, 0.45),
            custom_size: Some(Vec2::new(5.0, 5.0)),
            ..default()
        },
        Transform::from_xyz(-160.0, 40.0, 8.0),
        world_layer.clone(),
    ));

    commands.spawn((
        Name::new("ActionBurstLight"),
        ActionBurstLight { decay: 0.0 },
        PointLight2d {
            color: LinearRgba::new(0.2, 0.92, 1.0, 1.0),
            intensity: 0.0,
            radius: 190.0,
            height: 24.0,
            falloff: 1.4,
        },
        Transform::from_xyz(-200.0, 20.0, 6.0),
    ));

    // Smash-style sculpted winged holographic Angel Respawn Platform (hidden until PlayerRespawnState.active)
    let respawn_sprite = if let Some(ref img) = vfx.respawn_platform {
        Sprite {
            image: img.clone(),
            color: Color::linear_rgb(1.45, 1.85, 2.2),
            custom_size: Some(Vec2::new(48.0, 20.0)),
            ..default()
        }
    } else {
        Sprite {
            color: Color::linear_rgb(0.4, 3.6, 5.0),
            custom_size: Some(Vec2::new(44.0, 6.0)),
            ..default()
        }
    };
    commands.spawn((
        Name::new("RespawnAngelPlatform"),
        RespawnAngelPlatformVisual,
        respawn_sprite,
        PointLight2d {
            color: LinearRgba::new(0.25, 0.92, 1.0, 1.0),
            intensity: 1.4,
            radius: 95.0,
            height: 20.0,
            falloff: 1.5,
        },
        Transform::from_xyz(0.0, 0.0, 5.0),
        Visibility::Hidden,
        world_layer,
    ));
}

#[allow(clippy::too_many_arguments)]
fn swap_stage_backdrop_on_switch(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    mut switches: MessageReader<StageSwitchEvent>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    existing: Query<Entity, With<StageBackdropEntity>>,
) {
    let Some(target_stage) = switches.read().last().map(|ev| ev.0.art_stage()) else {
        return;
    };
    for e in &existing {
        commands.entity(e).despawn();
    }
    spawn_stage_biome_backdrop(
        &mut commands,
        &asset_server,
        target_stage,
        campaign.active_backdrop_id(),
        &foundry,
        &cryo,
        &spire,
        &aegis,
        &shared_quad,
        &mut vfx_materials,
    );
}

struct BakedSpriteHandles {
    mesh: Handle<Mesh>,
    material: Handle<SpriteLitMaterial>,
    animator: SpriteSheetAnimator,
    diffuse: Handle<Image>,
    normal: Handle<Image>,
    emission: Handle<Image>,
}

fn load_baked_sprite_handles(
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    sprite_materials: &mut Assets<SpriteLitMaterial>,
    folder_and_name: &str,
    initial_anim: &str,
    team: OutlineTeam,
) -> Option<BakedSpriteHandles> {
    let ron_path = format!("assets/sprites/{}/{}.ron", folder_and_name, folder_and_name);
    let manifest = SpriteSheetManifest::load_from_file(Path::new(&ron_path)).ok()?;
    let (fw, fh) = manifest.frame_size;

    let diffuse: Handle<Image> = asset_server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = true;
            s.sampler = ImageSampler::nearest();
        })
        .load(format!(
            "sprites/{}/{}_diffuse.png",
            folder_and_name, folder_and_name
        ));
    let normal: Handle<Image> = asset_server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = false;
            s.sampler = ImageSampler::nearest();
        })
        .load(format!(
            "sprites/{}/{}_normal.png",
            folder_and_name, folder_and_name
        ));
    let emission: Handle<Image> = asset_server
        .load_builder()
        .with_settings(|s: &mut ImageLoaderSettings| {
            s.is_srgb = true;
            s.sampler = ImageSampler::nearest();
        })
        .load(format!(
            "sprites/{}/{}_emission.png",
            folder_and_name, folder_and_name
        ));

    let animator = SpriteSheetAnimator::new(manifest, initial_anim);
    let mut uniform = SpriteLitUniform {
        atlas_rect: animator.current_uv_rect(),
        ..default()
    }
    .with_team(team);
    if team == OutlineTeam::Player {
        uniform = uniform.with_hero_fill();
    }
    let material = sprite_materials.add(SpriteLitMaterial {
        data: uniform,
        diffuse: diffuse.clone(),
        normal: normal.clone(),
        emission: emission.clone(),
    });
    let mesh = meshes.add(Rectangle::new(fw as f32, fh as f32));

    Some(BakedSpriteHandles {
        mesh,
        material,
        animator,
        diffuse,
        normal,
        emission,
    })
}

fn create_soft_radial_glow_image(images: &mut Assets<Image>) -> Handle<Image> {
    let size = 32u32;
    let mut data = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - center) / center;
            let dy = (y as f32 - center) / center;
            let dist = (dx * dx + dy * dy).sqrt();
            let falloff = (1.0 - dist).clamp(0.0, 1.0);
            let alpha = (falloff * falloff * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = ((y * size + x) * 4) as usize;
            data[idx] = 175;
            data[idx + 1] = 242;
            data[idx + 2] = 255;
            data[idx + 3] = alpha;
        }
    }
    let mut img = Image::new(
        bevy::render::render_resource::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    img.sampler = ImageSampler::nearest();
    images.add(img)
}

/// Length (along the beam) and width (at the far end) of the snowmobile headlight, in px.
pub const HEADLIGHT_BEAM_LENGTH: f32 = 150.0;
pub const HEADLIGHT_BEAM_WIDTH: f32 = 64.0;

/// The snowmobile headlight: a lamp cone (narrow at the lamp, soft-edged, fading with distance).
pub fn headlight_cone_material(boosting: bool) -> VfxEnergyMaterial {
    VfxEnergyMaterial {
        data: VfxEnergyUniform {
            params0: Vec4::new(
                vfx_mode::LAMP_LIGHT_CONE,
                0.0,
                0.0,
                if boosting { 1.0 } else { 0.82 },
            ),
            params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
            color_a: Vec4::new(1.25, 1.45, 1.7, if boosting { 0.34 } else { 0.26 }),
            color_b: Vec4::new(1.4, 1.4, 1.4, 1.0),
        },
    }
}

/// Places the unit lamp-cone quad so its narrow end (the quad's top edge) sits at the sled's
/// lamp and the beam opens forward along +x.
pub fn headlight_cone_transform() -> Transform {
    Transform::from_xyz(30.0 + HEADLIGHT_BEAM_LENGTH * 0.5, -2.0, -0.3)
        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 - 0.05))
        .with_scale(Vec3::new(HEADLIGHT_BEAM_WIDTH, HEADLIGHT_BEAM_LENGTH, 1.0))
}

#[allow(clippy::too_many_arguments)]
fn decorate_added_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    cryo: Res<CryoArtAssets>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added_players: Query<(Entity, &KinematicBody), Added<Player>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    for (player_entity, body) in &added_players {
        let foot_pivot_y = -body.half_extents.y;
        let glow_tex = create_soft_radial_glow_image(&mut images);
        let headlight_mat = vfx_materials.add(headlight_cone_material(false));
        let charge_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 0.0, 0.0),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: Vec4::new(0.22, 2.6, 4.2, 0.85),
                color_b: Vec4::new(4.4, 5.0, 5.6, 1.0),
            },
        });
        let shield_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::HEX_SHIELD, 0.0, 1.0, 0.0),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: Vec4::new(0.22, 2.5, 4.2, 0.90),
                color_b: Vec4::new(3.6, 5.0, 5.6, 1.0),
            },
        });

        commands.entity(player_entity).with_children(|parent| {
            // Very subtle warm-cyan silhouette halo behind Levy so he stays easy to track without blue glow wash
            parent.spawn((
                Name::new("HeroTrackingGlow"),
                HeroTrackingGlow,
                Sprite {
                    image: glow_tex,
                    color: Color::linear_rgba(0.28, 0.95, 1.35, 0.11),
                    custom_size: Some(Vec2::new(30.0, 38.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 4.0, 1.35),
                world_layer.clone(),
            ));
            // GPU-shader swirling Rift Buster Charge Vortex (no blocky box!)
            parent.spawn((
                Name::new("BusterChargeAura"),
                BusterChargeAura { pulse: 0.0 },
                AnimatedVfxEnergy { phase_offset: 0.0 },
                PointLight2d {
                    color: LinearRgba::new(0.15, 0.92, 1.0, 1.0),
                    intensity: 0.0,
                    radius: 150.0,
                    height: 22.0,
                    falloff: 1.4,
                },
                Mesh2d(shared_quad.0.clone()),
                MeshMaterial2d(charge_mat),
                Transform::from_xyz(0.0, 4.0, 1.6).with_scale(Vec3::new(46.0, 46.0, 1.0)),
                world_layer.clone(),
            ));
            // GPU-shader Hexagonal Holographic Smash Shield Dome (Fresnel honeycomb sphere!)
            parent.spawn((
                Name::new("ShieldBubbleVisual"),
                ShieldBubbleVisual,
                AnimatedVfxEnergy { phase_offset: 0.7 },
                Mesh2d(shared_quad.0.clone()),
                MeshMaterial2d(shield_mat),
                Transform::from_xyz(0.0, 4.0, 4.5).with_scale(Vec3::new(54.0, 54.0, 1.0)),
                world_layer.clone(),
            ));
            // Subtle balanced personal key light so Levy reads cleanly with minimal blue spill
            parent.spawn((
                Name::new("HeroCyanRimLight"),
                PointLight2d {
                    color: LinearRgba::new(0.48, 0.84, 0.96, 1.0),
                    intensity: 0.50,
                    radius: 68.0,
                    height: 28.0,
                    falloff: 1.7,
                },
                Transform::from_xyz(0.0, 10.0, 4.0),
            ));
            // Orbiting crisp 4-point electric-yellow stun stars above Levy's head (visible during Hitstun)
            parent
                .spawn((
                    Name::new("PlayerStunHalo"),
                    PlayerStunHalo,
                    Transform::from_xyz(0.0, 32.0, 8.6),
                    Visibility::Hidden,
                ))
                .with_children(|halo| {
                    for i in 0..3 {
                        let phase = (i as f32 / 3.0) * std::f32::consts::TAU;
                        let star_sp = if let Some(ref img) = vfx.star_spark {
                            Sprite {
                                image: img.clone(),
                                color: if i % 2 == 0 {
                                    Color::linear_rgb(5.4, 4.4, 0.55)
                                } else {
                                    Color::linear_rgb(5.2, 5.2, 2.8)
                                },
                                custom_size: Some(Vec2::new(9.0, 9.0)),
                                ..default()
                            }
                        } else {
                            Sprite {
                                color: Color::linear_rgb(5.4, 4.4, 0.55),
                                custom_size: Some(Vec2::new(5.0, 5.0)),
                                ..default()
                            }
                        };
                        halo.spawn((
                            PlayerStunStar(phase),
                            star_sp,
                            Transform::from_xyz(phase.cos() * 14.0, phase.sin() * 4.0, 0.1),
                            world_layer.clone(),
                        ));
                    }
                });
            // Smooth pixel-dithered elliptical contact shadow anchoring Levy's boots onto metal decks
            let shadow_sp = if let Some(ref img) = vfx.shadow_oval {
                Sprite {
                    image: img.clone(),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.72),
                    custom_size: Some(Vec2::new(26.0, 7.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgba(0.02, 0.03, 0.06, 0.58),
                    custom_size: Some(Vec2::new(22.0, 4.0)),
                    ..default()
                }
            };
            parent.spawn((
                Name::new("PlayerContactShadow"),
                GroundContactShadow {
                    owner: player_entity,
                    base_width: 26.0,
                },
                shadow_sp,
                Transform::from_xyz(0.0, foot_pivot_y + 1.0, 1.1),
                world_layer.clone(),
            ));
            // Crisp bordered pixel-art P1 downward chevron indicator cleanly above Levy's head
            let marker_sp = if let Some(ref img) = vfx.p1_marker {
                Sprite {
                    image: img.clone(),
                    color: Color::linear_rgb(1.4, 1.8, 2.1),
                    custom_size: Some(Vec2::new(14.0, 14.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(0.35, 3.8, 5.2),
                    custom_size: Some(Vec2::new(8.0, 6.0)),
                    ..default()
                }
            };
            parent.spawn((
                Name::new("PlayerP1Marker"),
                PlayerP1Marker,
                marker_sp,
                Transform::from_xyz(0.0, 48.0, 8.5),
                world_layer.clone(),
            ));
        });

        if let Some(baked) = load_baked_sprite_handles(
            &asset_server,
            &mut meshes,
            &mut sprite_materials,
            "hero",
            "idle",
            OutlineTeam::Player,
        ) {
            commands.insert_resource(HeroSpriteCache {
                mesh: baked.mesh.clone(),
                diffuse: baked.diffuse,
                normal: baked.normal,
                emission: baked.emission,
            });

            commands.entity(player_entity).with_children(|parent| {
                parent
                    .spawn((
                        Name::new("PlayerFeetPivot"),
                        PlayerFeetPivot,
                        Transform::from_xyz(0.0, foot_pivot_y, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|pivot| {
                        pivot.spawn((
                            Name::new("PlayerSpriteVisual"),
                            PlayerSpriteVisual,
                            baked.animator,
                            Mesh2d(baked.mesh),
                            MeshMaterial2d(baked.material),
                            // Measured exact boot sole row=76 in 96x96 frame -> center sits +28px above feet!
                            Transform::from_xyz(0.0, 28.0, 2.0),
                            world_layer.clone(),
                        ));
                        // Stage 2 2085 Alpine Snowmobile rig (hidden on foot; reveals with active headlight + turbo flame when mounted!)
                        let sled_sprite = if let Some(ref img) = cryo.snowmobile {
                            Sprite {
                                image: img.clone(),
                                custom_size: Some(Vec2::new(72.0, 34.0)),
                                ..default()
                            }
                        } else {
                            Sprite {
                                color: Color::srgb(0.84, 0.92, 1.0),
                                custom_size: Some(Vec2::new(62.0, 22.0)),
                                ..default()
                            }
                        };
                        pivot
                            .spawn((
                                Name::new("SnowmobileRiderVisual"),
                                SnowmobileRiderVisual,
                                sled_sprite,
                                Transform::from_xyz(4.0, 17.0, 2.4),
                                Visibility::Hidden,
                                world_layer.clone(),
                            ))
                            .with_children(|sled| {
                                // Ice-white headlight beam: the lamp-cone shader turned on its side, so it
                                // starts narrow at the lamp and fades out ahead. A flat sprite here read as
                                // a solid rectangle in front of the sled.
                                sled.spawn((
                                    Name::new("SnowmobileHeadlightCone"),
                                    SnowmobileHeadlightCone,
                                    AnimatedVfxEnergy { phase_offset: 0.0 },
                                    Mesh2d(shared_quad.0.clone()),
                                    MeshMaterial2d(headlight_mat.clone()),
                                    headlight_cone_transform(),
                                    Visibility::Hidden,
                                    world_layer.clone(),
                                ));
                                sled.spawn((
                                    Name::new("SnowmobileHeadlightLight"),
                                    SnowmobileHeadlightLight,
                                    PointLight2d {
                                        color: LinearRgba::new(0.92, 0.98, 1.0, 1.0),
                                        intensity: 0.0,
                                        radius: 235.0,
                                        height: 26.0,
                                        falloff: 1.3,
                                    },
                                    Transform::from_xyz(86.0, 2.0, 0.2),
                                ));
                                // Cyan/amber rear turbo exhaust flame
                                sled.spawn((
                                    Name::new("SnowmobileTurboFlame"),
                                    SnowmobileTurboFlame,
                                    Sprite {
                                        color: Color::linear_rgba(4.8, 2.4, 0.45, 0.92),
                                        custom_size: Some(Vec2::new(26.0, 9.0)),
                                        ..default()
                                    },
                                    Transform::from_xyz(-44.0, -1.0, -0.1),
                                    Visibility::Hidden,
                                    world_layer.clone(),
                                ));
                            });
                    });
            });
        } else {
            warn!("Baked hero sprite missing; attaching fallback player silhouette.");
            commands.entity(player_entity).with_children(|parent| {
                parent.spawn((
                    Name::new("PlayerFallbackBox"),
                    PlayerFeetPivot,
                    Sprite {
                        color: Color::linear_rgb(0.35, 3.0, 4.4),
                        custom_size: Some(body.half_extents * 2.0),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 2.0),
                    world_layer.clone(),
                ));
            });
        }
    }
}

/// Spawns dashed perimeter wireframe segments for Stage 4 era-gated platforms so players can
/// always read the alternate era's layout before shifting!
fn spawn_phase_era_wireframe_outline(
    commands: &mut Commands,
    center: Vec2,
    half_extents: Vec2,
    era: PhaseEra,
    z: f32,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let dash_color = match era {
        PhaseEra::Era1700 => Color::linear_rgba(3.6, 2.5, 0.72, 0.82),
        PhaseEra::Era2085 => Color::linear_rgba(4.4, 1.35, 0.55, 0.82),
        PhaseEra::Both => return,
    };
    let size = half_extents * 2.0;
    let step = 18.0_f32;
    let h_count = ((size.x / step).floor() as i32).clamp(2, 28);
    let h_dx = size.x / h_count as f32;
    for i in 0..h_count {
        let x = center.x - half_extents.x + h_dx * (i as f32 + 0.5);
        for sy in [-1.0_f32, 1.0_f32] {
            commands.spawn((
                StageWorldEntity,
                PhaseEraWireframe { era, dash_color },
                Sprite {
                    color: Color::srgba(1.0, 1.0, 1.0, 0.0),
                    custom_size: Some(Vec2::new((h_dx * 0.55).clamp(4.0, 10.0), 2.0)),
                    ..default()
                },
                Transform::from_xyz(x, center.y + sy * half_extents.y, z),
                world_layer.clone(),
            ));
        }
    }
    if size.y >= 16.0 {
        let v_count = ((size.y / step).floor() as i32).clamp(1, 18);
        let v_dy = size.y / v_count as f32;
        for i in 0..v_count {
            let y = center.y - half_extents.y + v_dy * (i as f32 + 0.5);
            for sx in [-1.0_f32, 1.0_f32] {
                commands.spawn((
                    StageWorldEntity,
                    PhaseEraWireframe { era, dash_color },
                    Sprite {
                        color: Color::srgba(1.0, 1.0, 1.0, 0.0),
                        custom_size: Some(Vec2::new(2.0, (v_dy * 0.55).clamp(4.0, 10.0))),
                        ..default()
                    },
                    Transform::from_xyz(center.x + sx * half_extents.x, y, z),
                    world_layer.clone(),
                ));
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn decorate_added_solids(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<
        (
            Entity,
            &SolidRect,
            Has<IceSurface>,
            Option<&PhaseEra>,
            Has<CeilingSlab>,
        ),
        (
            Added<SolidRect>,
            Without<LockdownGate>,
            Without<BreakableWall>,
            Without<BreakableIceWall>,
            Without<ElevatorShaft>,
        ),
    >,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    let wall_tex = match stage {
        StageId::Stage2Cryo => cryo.tile_wall.as_ref().or(foundry.tile_wall.as_ref()),
        StageId::Stage3OrbitalSpire => spire.tile_wall.as_ref().or(foundry.tile_wall.as_ref()),
        StageId::Stage4AegisPrime => aegis.tile_wall.as_ref().or(foundry.tile_wall.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.tile_wall.as_ref(),
    };
    let metal_tex = match stage {
        StageId::Stage2Cryo => cryo.tile_metal.as_ref().or(foundry.tile_metal.as_ref()),
        StageId::Stage3OrbitalSpire => spire.tile_metal.as_ref().or(foundry.tile_metal.as_ref()),
        StageId::Stage4AegisPrime => aegis.tile_2085.as_ref().or(foundry.tile_metal.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.tile_metal.as_ref(),
    };
    let default_trim = match stage {
        StageId::Stage2Cryo => cryo
            .tile_trim_top
            .as_ref()
            .or(foundry.tile_trim_top.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .tile_trim_top
            .as_ref()
            .or(foundry.tile_trim_top.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .trim_2085
            .as_ref()
            .or(foundry.tile_trim_top.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.tile_trim_top.as_ref(),
    };

    for (entity, rect, is_ice, maybe_era, is_ceiling) in &added {
        let era = maybe_era.copied().unwrap_or(PhaseEra::Both);
        let is_1700 = stage == StageId::Stage4AegisPrime && era == PhaseEra::Era1700;
        let size = rect.half_extents * 2.0;
        let is_wall = size.y > size.x * 1.35;
        let active_body_color = if is_1700 {
            Color::srgb(0.98, 0.94, 0.88)
        } else if is_wall {
            Color::srgb(0.95, 0.96, 1.0)
        } else {
            Color::srgb(0.92, 0.95, 1.0)
        };
        let tile_img_for_era = if is_1700 {
            aegis
                .tile_1700
                .as_ref()
                .or(aegis.tile_1700_oak.as_ref())
                .or(metal_tex)
        } else {
            metal_tex
        };
        let sprite = if is_wall {
            let w_img = if is_1700 {
                aegis.tile_1700.as_ref().or(wall_tex)
            } else {
                wall_tex
            };
            if let Some(wall_img) = w_img {
                Sprite {
                    image: wall_img.clone(),
                    color: active_body_color,
                    custom_size: Some(size),
                    image_mode: SpriteImageMode::Tiled {
                        tile_x: true,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgb(0.16, 0.21, 0.30),
                    custom_size: Some(size),
                    ..default()
                }
            }
        } else if let Some(tile_img) = tile_img_for_era {
            Sprite {
                image: tile_img.clone(),
                color: active_body_color,
                custom_size: Some(size),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: true,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgb(0.14, 0.18, 0.26),
                custom_size: Some(size),
                ..default()
            }
        };
        commands.entity(entity).insert((
            sprite,
            Transform::from_xyz(rect.center.x, rect.center.y, -6.0),
            world_layer.clone(),
        ));
        if era != PhaseEra::Both {
            commands.entity(entity).insert(PhaseEraVisual {
                era,
                active_color: active_body_color,
            });
            spawn_phase_era_wireframe_outline(
                &mut commands,
                rect.center,
                rect.half_extents,
                era,
                -4.3,
            );
        }
        if is_wall {
            let strip_col = match stage {
                StageId::Stage2Cryo => Color::linear_rgb(0.32, 2.4, 3.6),
                StageId::Stage3OrbitalSpire => Color::linear_rgb(3.6, 2.6, 0.35),
                StageId::Stage4AegisPrime if is_1700 => Color::linear_rgb(3.4, 2.2, 0.62),
                StageId::Stage4AegisPrime => Color::linear_rgb(4.2, 1.15, 0.45),
                StageId::Prologue | StageId::Stage1Foundry => Color::linear_rgb(2.2, 1.0, 0.22),
            };
            for side in [-1.0_f32, 1.0_f32] {
                let mut e = commands.spawn((
                    StageWorldEntity,
                    Sprite {
                        color: strip_col,
                        custom_size: Some(Vec2::new(2.0, size.y)),
                        ..default()
                    },
                    Transform::from_xyz(
                        rect.center.x + side * (rect.half_extents.x - 1.0),
                        rect.center.y,
                        -5.0,
                    ),
                    world_layer.clone(),
                ));
                if era != PhaseEra::Both {
                    e.insert(PhaseEraVisual {
                        era,
                        active_color: strip_col,
                    });
                }
            }
        } else {
            // Gleaming Mirror-Ice top cap for `IceSurface` decks, 1700s oak/cobble trim, or beveled walkway trim!
            let trim_tex = if is_ice {
                cryo.tile_ice_top.as_ref().or(default_trim)
            } else if is_1700 {
                aegis.trim_1700.as_ref().or(default_trim)
            } else {
                default_trim
            };
            let trim_h = size.y.min(if is_ice { 14.0 } else { 12.0 });
            if let Some(trim_img) = trim_tex {
                let mut e = commands.spawn((
                    StageWorldEntity,
                    Sprite {
                        image: trim_img.clone(),
                        custom_size: Some(Vec2::new(size.x, trim_h)),
                        image_mode: SpriteImageMode::Tiled {
                            tile_x: true,
                            tile_y: false,
                            stretch_value: 1.0,
                        },
                        ..default()
                    },
                    Transform::from_xyz(
                        rect.center.x,
                        rect.center.y + rect.half_extents.y - trim_h * 0.5,
                        -4.8,
                    ),
                    world_layer.clone(),
                ));
                if era != PhaseEra::Both {
                    e.insert(PhaseEraVisual {
                        era,
                        active_color: Color::WHITE,
                    });
                }
            }
            // Subtle HDR bloom rail accent along the deck lip!
            let rail_col = if is_ice {
                Color::linear_rgba(0.55, 3.4, 4.8, 0.85)
            } else if stage == StageId::Stage2Cryo {
                // Crisp sunlit alpine snow edge on dark mountain stone (distinct from glacial-cyan ice!)
                Color::srgba(0.96, 0.99, 1.0, 0.88)
            } else if stage == StageId::Stage3OrbitalSpire {
                Color::linear_rgba(3.4, 2.8, 1.2, 0.85)
            } else if stage == StageId::Stage4AegisPrime {
                if is_1700 {
                    Color::linear_rgba(3.6, 2.4, 0.65, 0.88)
                } else {
                    Color::linear_rgba(4.4, 1.25, 0.45, 0.88)
                }
            } else {
                Color::linear_rgba(0.25, 2.6, 3.8, 0.65)
            };
            let mut rail_e = commands.spawn((
                StageWorldEntity,
                Sprite {
                    color: rail_col,
                    custom_size: Some(Vec2::new(size.x, if is_ice { 2.0 } else { 1.5 })),
                    ..default()
                },
                Transform::from_xyz(
                    rect.center.x,
                    rect.center.y + rect.half_extents.y - if is_ice { 1.5 } else { 3.5 },
                    -4.6,
                ),
                world_layer.clone(),
            ));
            if era != PhaseEra::Both {
                rail_e.insert(PhaseEraVisual {
                    era,
                    active_color: rail_col,
                });
            }
            // Dark recessed shadow lip underneath floating decks
            let shadow_lip = Color::srgba(0.02, 0.03, 0.05, 0.85);
            let mut lip_e = commands.spawn((
                StageWorldEntity,
                Sprite {
                    color: shadow_lip,
                    custom_size: Some(Vec2::new(size.x, 3.0)),
                    ..default()
                },
                Transform::from_xyz(
                    rect.center.x,
                    rect.center.y - rect.half_extents.y + 1.5,
                    -4.8,
                ),
                world_layer.clone(),
            ));
            if era != PhaseEra::Both {
                lip_e.insert(PhaseEraVisual {
                    era,
                    active_color: shadow_lip,
                });
            }

            // Heavy recessed support columns anchoring wide permanent floor decks into the depths
            // (never spawned underneath CeilingSlab caps so boss rooms & inverted tunnels stay unobstructed!)
            if size.x >= 96.0 && era == PhaseEra::Both && !is_ceiling {
                let pillar_h = 260.0_f32;
                let pillar_y = rect.center.y - rect.half_extents.y - pillar_h * 0.5;
                let cols: Vec<f32> = if size.x >= 420.0 {
                    vec![
                        rect.center.x - rect.half_extents.x + 28.0,
                        rect.center.x,
                        rect.center.x + rect.half_extents.x - 28.0,
                    ]
                } else {
                    vec![
                        rect.center.x - rect.half_extents.x + 22.0,
                        rect.center.x + rect.half_extents.x - 22.0,
                    ]
                };
                for px in cols {
                    let pillar_sp = if let Some(wall_img) = wall_tex {
                        Sprite {
                            image: wall_img.clone(),
                            color: Color::srgba(0.46, 0.50, 0.62, 0.88),
                            custom_size: Some(Vec2::new(22.0, pillar_h)),
                            image_mode: SpriteImageMode::Tiled {
                                tile_x: false,
                                tile_y: true,
                                stretch_value: 1.0,
                            },
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::srgba(0.08, 0.11, 0.17, 0.85),
                            custom_size: Some(Vec2::new(22.0, pillar_h)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        StageWorldEntity,
                        pillar_sp,
                        Transform::from_xyz(px, pillar_y, -7.2),
                        world_layer.clone(),
                    ));
                }
            }
        }
    }
}

/// Where the lockdown grid shader (`vfx_energy.wgsl`, mode 6) draws its containment rails, as a
/// fraction of the beam's half-width.
const LOCKDOWN_GATE_RAIL_FRAC: f32 = 0.78;
/// Height above the deck of a lockdown gate's glow light.
const LOCKDOWN_GATE_GLOW_HEIGHT: f32 = 140.0;
/// Grid pattern repeats per beam width along the beam's height (the old gates' proportion).
const LOCKDOWN_GATE_PATTERN_SCALE: f32 = 1.55;

/// Decorates active [`LockdownGate`] containment barriers with a distinct segmented hexagonal
/// energy-grid shader (`vfx_mode::LOCKDOWN_GRID`) + heavy top/bottom emitter pylons so active
/// Smash boundaries NEVER blend into vertical background lava or nitrogen streams!
fn decorate_added_lockdown_gates(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &LockdownGate, &SolidRect), Added<LockdownGate>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    for (entity, gate, rect) in &added {
        let size = rect.half_extents * 2.0;
        let (col_a, col_b, light_col, pylon_led) = match stage {
            StageId::Stage2Cryo => {
                if gate.is_boss {
                    (
                        Vec4::new(1.85, 2.35, 5.8, 0.96),
                        Vec4::new(4.8, 5.5, 6.0, 1.0),
                        LinearRgba::new(0.45, 0.65, 1.0, 1.0),
                        Color::linear_rgb(1.4, 3.8, 5.8),
                    )
                } else {
                    (
                        Vec4::new(1.45, 1.85, 5.6, 0.96),
                        Vec4::new(4.4, 5.2, 6.0, 1.0),
                        LinearRgba::new(0.38, 0.52, 1.0, 1.0),
                        Color::linear_rgb(1.6, 3.2, 5.6),
                    )
                }
            }
            StageId::Stage3OrbitalSpire => (
                // High-voltage electric-violet containment grid contrasting cleanly against storm-indigo sky!
                Vec4::new(3.8, 1.15, 6.0, 0.97),
                Vec4::new(5.6, 4.8, 6.0, 1.0),
                LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                Color::linear_rgb(3.8, 1.4, 5.8),
            ),
            StageId::Stage4AegisPrime => (
                // Blazing Crimson-Gold Aegis Prime Sovereign containment grid!
                Vec4::new(5.6, 1.15, 0.35, 0.98),
                Vec4::new(6.0, 4.6, 1.8, 1.0),
                LinearRgba::new(1.0, 0.36, 0.22, 1.0),
                Color::linear_rgb(5.8, 2.2, 0.55),
            ),
            StageId::Prologue | StageId::Stage1Foundry => {
                if gate.is_boss {
                    // Vivid crimson-magenta containment grid (distinct from orange/amber foundry lava!)
                    (
                        Vec4::new(5.4, 0.18, 0.48, 0.97),
                        Vec4::new(5.8, 3.9, 4.8, 1.0),
                        LinearRgba::new(1.0, 0.18, 0.36, 1.0),
                        Color::linear_rgb(5.4, 0.45, 0.95),
                    )
                } else {
                    (
                        Vec4::new(5.2, 0.16, 0.52, 0.97),
                        Vec4::new(5.8, 3.6, 4.9, 1.0),
                        LinearRgba::new(1.0, 0.16, 0.42, 1.0),
                        Color::linear_rgb(5.2, 0.38, 1.15),
                    )
                }
            }
        };
        // The beam is the collider: as wide (its containment rails, drawn at
        // `LOCKDOWN_GATE_RAIL_FRAC` of the half-width, sit on the collider's faces) and running
        // from the deck to the collider's top. The collider's footing below the deck stays out
        // of sight in the floor.
        let beam_bottom = gate.floor_y.clamp(rect.min().y, rect.max().y);
        let beam_top = rect.max().y;
        let beam_size = Vec2::new(
            (size.x / LOCKDOWN_GATE_RAIL_FRAC).max(24.0),
            (beam_top - beam_bottom).max(1.0),
        );
        // The glow (and the gate entity) sits where the old 280 px gate's middle was, lighting
        // the arena's edge rather than the sky far above it.
        let anchor_y = (beam_bottom + LOCKDOWN_GATE_GLOW_HEIGHT).min(beam_top);
        let beam_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::LOCKDOWN_GRID, 0.0, 1.0, 1.18),
                // Pattern repeats along the beam's height: scaled with its width so the hex
                // cells keep the shape they had on the old gate.
                params1: Vec4::new(
                    (LOCKDOWN_GATE_PATTERN_SCALE * beam_size.y / beam_size.x).max(6.0),
                    1.0,
                    0.0,
                    1.0,
                ),
                color_a: col_a,
                color_b: col_b,
            },
        });

        commands
            .entity(entity)
            .insert((
                PointLight2d {
                    color: light_col,
                    intensity: 2.5,
                    radius: 175.0,
                    height: 28.0,
                    falloff: 1.4,
                },
                Transform::from_xyz(rect.center.x, anchor_y, 4.2),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // Segmented hexagonal & chevron GPU containment barrier!
                parent.spawn((
                    AnimatedVfxEnergy {
                        phase_offset: rect.center.x * 0.01,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(beam_mat),
                    Transform::from_xyz(0.0, (beam_bottom + beam_top) * 0.5 - anchor_y, 0.0)
                        .with_scale(beam_size.extend(1.0)),
                    world_layer.clone(),
                ));
                // Heavy armored emitter pylons with glowing warning bars: one on the deck, one
                // at the beam's top.
                for (py_sign, flip_y) in [(-1.0_f32, false), (1.0_f32, true)] {
                    let edge_y = if py_sign < 0.0 { beam_bottom } else { beam_top };
                    let cap_y = edge_y - py_sign * 7.0 - anchor_y;
                    let pylon_sp = if let Some(ref nozzle) = vfx.emitter_nozzle {
                        Sprite {
                            image: nozzle.clone(),
                            flip_y,
                            custom_size: Some(Vec2::new((size.x + 16.0).max(34.0), 14.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::srgb(0.18, 0.22, 0.30),
                            custom_size: Some(Vec2::new((size.x + 14.0).max(30.0), 14.0)),
                            ..default()
                        }
                    };
                    parent.spawn((
                        pylon_sp,
                        Transform::from_xyz(0.0, cap_y, 0.35),
                        world_layer.clone(),
                    ));
                    parent.spawn((
                        Sprite {
                            color: pylon_led,
                            custom_size: Some(Vec2::new((size.x + 8.0).max(24.0), 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, cap_y - py_sign * 5.0, 0.45),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn decorate_added_slopes(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &SlopeSegment, Has<IceSurface>, Option<&PhaseEra>), Added<SlopeSegment>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    for (entity, slope, is_ice, maybe_era) in &added {
        let era = maybe_era.copied().unwrap_or(PhaseEra::Both);
        let is_1700 = stage == StageId::Stage4AegisPrime && era == PhaseEra::Era1700;
        let delta = slope.end - slope.start;
        let len = delta.length().max(1.0);
        let mid = (slope.start + slope.end) * 0.5;
        let angle = slope.angle_rad();
        let normal = slope.normal();

        let trim_tex = if is_ice {
            cryo.tile_ice_top
                .as_ref()
                .or(cryo.tile_trim_top.as_ref())
                .or(foundry.tile_trim_top.as_ref())
        } else {
            match stage {
                StageId::Stage2Cryo => cryo
                    .tile_trim_top
                    .as_ref()
                    .or(foundry.tile_trim_top.as_ref()),
                StageId::Stage3OrbitalSpire => spire
                    .tile_trim_top
                    .as_ref()
                    .or(foundry.tile_trim_top.as_ref()),
                StageId::Stage4AegisPrime if is_1700 => aegis
                    .trim_1700
                    .as_ref()
                    .or(foundry.tile_trim_top.as_ref()),
                StageId::Stage4AegisPrime => aegis
                    .trim_2085
                    .as_ref()
                    .or(foundry.tile_trim_top.as_ref()),
                StageId::Prologue | StageId::Stage1Foundry => foundry.tile_trim_top.as_ref(),
            }
        };

        let body_sprite = if let Some(trim_img) = trim_tex {
            Sprite {
                image: trim_img.clone(),
                custom_size: Some(Vec2::new(len + 4.0, 14.0)),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: false,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgb(0.15, 0.20, 0.29),
                custom_size: Some(Vec2::new(len + 4.0, 14.0)),
                ..default()
            }
        };

        commands.entity(entity).insert((
            body_sprite,
            Transform::from_xyz(mid.x - normal.x * 7.0, mid.y - normal.y * 7.0, -5.6)
                .with_rotation(Quat::from_rotation_z(angle)),
            world_layer.clone(),
        ));
        if era != PhaseEra::Both {
            commands.entity(entity).insert(PhaseEraVisual {
                era,
                active_color: Color::WHITE,
            });
        }
        let rail_col = if is_ice {
            Color::linear_rgba(0.65, 3.8, 5.2, 0.88)
        } else if stage == StageId::Stage3OrbitalSpire {
            Color::linear_rgba(3.8, 3.0, 0.85, 0.88)
        } else if stage == StageId::Stage4AegisPrime {
            if is_1700 {
                Color::linear_rgba(3.6, 2.4, 0.70, 0.88)
            } else {
                Color::linear_rgba(4.6, 1.35, 0.45, 0.88)
            }
        } else {
            Color::linear_rgba(0.25, 2.6, 3.8, 0.72)
        };
        let mut rail_e = commands.spawn((
            StageWorldEntity,
            Sprite {
                color: rail_col,
                custom_size: Some(Vec2::new(len + 2.0, 2.0)),
                ..default()
            },
            Transform::from_xyz(mid.x - normal.x * 2.0, mid.y - normal.y * 2.0, -4.8)
                .with_rotation(Quat::from_rotation_z(angle)),
            world_layer.clone(),
        ));
        if era != PhaseEra::Both {
            rail_e.insert(PhaseEraVisual {
                era,
                active_color: rail_col,
            });
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn decorate_added_solid_elevators(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &SolidRect), (Added<ElevatorShaft>, With<SolidRect>)>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    let moving_tex = match stage {
        StageId::Stage2Cryo => cryo
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.platform_moving.as_ref(),
    };
    let top_glow = Color::linear_rgba(3.8, 3.0, 0.72, 0.94);
    let cap_col = Color::srgb(0.32, 0.38, 0.50);

    for (entity, rect) in &added {
        let width = rect.half_extents.x * 2.0;
        let height = (rect.half_extents.y * 2.0).max(16.0);
        let sprite = if let Some(img) = moving_tex {
            Sprite {
                image: img.clone(),
                custom_size: Some(Vec2::new(width, height)),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: false,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgb(0.20, 0.30, 0.38),
                custom_size: Some(Vec2::new(width, height)),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(rect.center.x, rect.center.y, -4.8),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    sprite,
                    Transform::from_xyz(0.0, 0.0, 0.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Sprite {
                        color: top_glow,
                        custom_size: Some(Vec2::new(width, 2.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, rect.half_extents.y - 0.5, 0.4),
                    world_layer.clone(),
                ));
                for side in [-1.0_f32, 1.0_f32] {
                    parent.spawn((
                        Sprite {
                            color: cap_col,
                            custom_size: Some(Vec2::new(4.0, height)),
                            ..default()
                        },
                        Transform::from_xyz(side * (rect.half_extents.x - 2.0), 0.0, 0.3),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn decorate_added_one_ways(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<
        (
            Entity,
            &OneWayPlatform,
            Option<&MovingPlatform>,
            Has<ElevatorShaft>,
            Has<ElevatorDeckChild>,
            Option<&PhaseEra>,
        ),
        (Added<OneWayPlatform>, Without<ArenaTransitHazard>),
    >,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    let moving_tex = match stage {
        StageId::Stage2Cryo => cryo
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .platform_moving
            .as_ref()
            .or(foundry.platform_moving.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.platform_moving.as_ref(),
    };
    let oneway_tex = match stage {
        StageId::Stage2Cryo => cryo
            .platform_oneway
            .as_ref()
            .or(foundry.platform_oneway.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .platform_oneway
            .as_ref()
            .or(foundry.platform_oneway.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .platform_2085
            .as_ref()
            .or(foundry.platform_oneway.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.platform_oneway.as_ref(),
    };

    for (entity, plat, maybe_moving, is_elevator, is_elev_child, maybe_era) in &added {
        let era = maybe_era.copied().unwrap_or(PhaseEra::Both);
        let is_1700 = stage == StageId::Stage4AegisPrime && era == PhaseEra::Era1700;
        let width = plat.half_width * 2.0;
        let is_moving = maybe_moving.is_some() || is_elevator;
        let plat_tex = if is_1700 {
            aegis.platform_1700.as_ref().or(oneway_tex)
        } else {
            oneway_tex
        };
        let (vis_h, y_shift, sprite) = if is_moving {
            let sp = if let Some(img) = moving_tex {
                Sprite {
                    image: img.clone(),
                    custom_size: Some(Vec2::new(width, 16.0)),
                    image_mode: SpriteImageMode::Tiled {
                        tile_x: true,
                        tile_y: false,
                        stretch_value: 1.0,
                    },
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgb(0.16, 0.28, 0.34),
                    custom_size: Some(Vec2::new(width, plat.thickness)),
                    ..default()
                }
            };
            (16.0, (plat.thickness - 16.0) * 0.5, sp)
        } else {
            let sp = if let Some(img) = plat_tex {
                Sprite {
                    image: img.clone(),
                    custom_size: Some(Vec2::new(width, 12.0)),
                    image_mode: SpriteImageMode::Tiled {
                        tile_x: true,
                        tile_y: false,
                        stretch_value: 1.0,
                    },
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgb(0.20, 0.24, 0.34),
                    custom_size: Some(Vec2::new(width, plat.thickness)),
                    ..default()
                }
            };
            (12.0, (plat.thickness - 12.0) * 0.5, sp)
        };
        let top_glow = if is_elevator || is_elev_child {
            Color::linear_rgba(3.6, 2.8, 0.65, 0.90)
        } else if stage == StageId::Stage4AegisPrime {
            if is_1700 {
                Color::linear_rgba(3.8, 2.6, 0.72, 0.90)
            } else {
                Color::linear_rgba(4.8, 1.4, 0.45, 0.90)
            }
        } else if stage == StageId::Stage3OrbitalSpire {
            Color::linear_rgba(3.8, 3.0, 0.72, 0.85)
        } else if is_moving || stage == StageId::Stage2Cryo {
            Color::linear_rgba(0.32, 3.3, 4.6, 0.72)
        } else {
            Color::linear_rgba(3.4, 1.55, 0.22, 0.65)
        };
        let cap_col = if is_1700 {
            Color::srgb(0.45, 0.32, 0.20)
        } else {
            Color::srgb(0.28, 0.33, 0.44)
        };

        if era != PhaseEra::Both {
            let outline_half_y = (vis_h * 0.5_f32).max(plat.thickness * 0.5);
            spawn_phase_era_wireframe_outline(
                &mut commands,
                plat.center,
                Vec2::new(plat.half_width, outline_half_y),
                era,
                -4.2,
            );
        }

        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(plat.center.x, plat.center.y, -4.8),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // Visual catwalk/shuttle deck anchored flush to top collision surface!
                let mut deck_e = parent.spawn((
                    sprite,
                    Transform::from_xyz(0.0, y_shift, 0.0),
                    world_layer.clone(),
                ));
                if era != PhaseEra::Both {
                    deck_e.insert(PhaseEraVisual {
                        era,
                        active_color: Color::WHITE,
                    });
                }
                let mut glow_e = parent.spawn((
                    Sprite {
                        color: top_glow,
                        custom_size: Some(Vec2::new(width, 1.5)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, plat.thickness * 0.5 - 0.5, 0.4),
                    world_layer.clone(),
                ));
                if era != PhaseEra::Both {
                    glow_e.insert(PhaseEraVisual {
                        era,
                        active_color: top_glow,
                    });
                }
                // Bolted iron / timber end-caps anchoring catwalk silhouettes cleanly!
                for side in [-1.0_f32, 1.0_f32] {
                    let mut cap_e = parent.spawn((
                        Sprite {
                            color: cap_col,
                            custom_size: Some(Vec2::new(4.0, vis_h * 0.72)),
                            ..default()
                        },
                        Transform::from_xyz(side * (plat.half_width - 2.0), y_shift + 1.0, 0.3),
                        world_layer.clone(),
                    ));
                    if era != PhaseEra::Both {
                        cap_e.insert(PhaseEraVisual {
                            era,
                            active_color: cap_col,
                        });
                    }
                }
                if is_moving {
                    let thruster_col = if is_elevator || stage == StageId::Stage3OrbitalSpire {
                        LinearRgba::new(0.76, 0.34, 1.0, 1.0)
                    } else if stage == StageId::Stage4AegisPrime {
                        LinearRgba::new(1.0, 0.42, 0.25, 1.0)
                    } else {
                        LinearRgba::new(0.20, 0.90, 1.0, 1.0)
                    };
                    parent.spawn((
                        PointLight2d {
                            color: thruster_col,
                            intensity: if is_elevator { 2.2 } else { 1.35 },
                            radius: if is_elevator { 185.0 } else { 105.0 },
                            height: 18.0,
                            falloff: 1.6,
                        },
                        Transform::from_xyz(0.0, -8.0, 0.5),
                    ));
                    if is_elevator {
                        // Twin blazing electric-violet orbital thruster plumes beneath the combat lift!
                        for tx in [-plat.half_width * 0.65, 0.0, plat.half_width * 0.65] {
                            parent.spawn((
                                Sprite {
                                    color: Color::linear_rgba(3.4, 1.3, 5.6, 0.85),
                                    custom_size: Some(Vec2::new(22.0, 12.0)),
                                    ..default()
                                },
                                Transform::from_xyz(tx, -12.0, -0.2),
                                world_layer.clone(),
                            ));
                        }
                    }
                }
            });
    }
}

fn decorate_added_boost_pads(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    added: Query<(Entity, &BoostPad), Added<BoostPad>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let tex = match campaign.active_stage.art_stage() {
        StageId::Stage2Cryo => cryo.boost_pad.as_ref().or(foundry.boost_pad.as_ref()),
        StageId::Stage3OrbitalSpire => spire.boost_pad.as_ref().or(foundry.boost_pad.as_ref()),
        StageId::Stage4AegisPrime => spire.boost_pad.as_ref().or(foundry.boost_pad.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.boost_pad.as_ref(),
    };
    for (entity, pad) in &added {
        let size = pad.half_extents * 2.0;
        let sp = if let Some(img) = tex {
            Sprite {
                image: img.clone(),
                flip_x: pad.direction.x < 0.0,
                color: Color::linear_rgb(1.4, 1.7, 1.9),
                custom_size: Some(Vec2::new(size.x, 12.0)),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: false,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: Color::linear_rgb(0.25, 3.4, 4.6),
                custom_size: Some(Vec2::new(size.x, 4.0)),
                ..default()
            }
        };
        commands.entity(entity).insert((
            sp,
            PointLight2d {
                color: LinearRgba::new(0.18, 0.95, 1.0, 1.0),
                intensity: 2.3,
                radius: 175.0,
                height: 24.0,
                falloff: 1.5,
            },
            Transform::from_xyz(pad.center.x, pad.center.y - pad.half_extents.y + 4.0, -2.5),
            world_layer.clone(),
        ));
    }
}

fn decorate_added_jump_pads(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    added: Query<(Entity, &JumpPad), Added<JumpPad>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let is_cryo = campaign.active_stage.art_stage() == StageId::Stage2Cryo;
    let tex = match campaign.active_stage.art_stage() {
        StageId::Stage2Cryo => cryo.jump_pad.as_ref().or(foundry.jump_pad.as_ref()),
        StageId::Stage3OrbitalSpire => spire.jump_pad.as_ref().or(foundry.jump_pad.as_ref()),
        StageId::Stage4AegisPrime => spire.jump_pad.as_ref().or(foundry.jump_pad.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.jump_pad.as_ref(),
    };
    for (entity, pad) in &added {
        let size = pad.half_extents * 2.0;
        let sp = if let Some(img) = tex {
            Sprite {
                image: img.clone(),
                color: Color::linear_rgb(1.35, 1.30, 1.15),
                custom_size: Some(Vec2::new(size.x.max(40.0), 14.0)),
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgb(0.22, 0.25, 0.34),
                custom_size: Some(Vec2::new(size.x, size.y.max(8.0))),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                sp,
                PointLight2d {
                    color: if is_cryo {
                        LinearRgba::new(0.25, 0.90, 1.0, 1.0)
                    } else {
                        LinearRgba::new(1.0, 0.72, 0.16, 1.0)
                    },
                    intensity: 2.2,
                    radius: 150.0,
                    height: 22.0,
                    falloff: 1.5,
                },
                Transform::from_xyz(pad.center.x, pad.center.y - pad.half_extents.y + 7.0, -2.5),
                world_layer.clone(),
            ))
            .with_children(|parent| {
                // Upward neon chevron beacon hover indicator
                parent.spawn((
                    Sprite {
                        color: Color::linear_rgb(0.35, 3.8, 5.2),
                        custom_size: Some(Vec2::new(12.0, 2.5)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 10.0, 0.3),
                    world_layer.clone(),
                ));
            });
    }
}

/// Decorates Stage 3 [`WindZone`] updrafts and crosswinds with blended, organic wind currents:
/// curving sinusoidal air-stream ribbons, scrolling translucent mist wisps, wind-whipped rain/spark
/// streaks, soft feathered entry/exit shimmer, and telegraph-only directional chevrons (NO flat boxes!).
fn decorate_added_wind_zones(
    mut commands: Commands,
    vfx: Res<VfxArtAssets>,
    added: Query<(Entity, &WindZone), Added<WindZone>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, wz) in &added {
        let is_updraft = wz.direction.y.abs() >= wz.direction.x.abs();
        let angle = wz.direction.y.atan2(wz.direction.x);
        let ribbon_count: u32 = if is_updraft { 12 } else { 10 };
        let mist_count: u32 = if is_updraft { 7 } else { 6 };
        let spark_count: u32 = 8;
        let chevron_count: u32 = if wz.off_secs > 0.0 { 4 } else { 0 };
        let ribbon_len = if is_updraft { 24.0 } else { 30.0 };

        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(wz.center.x, wz.center.y, -2.6),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // 1. Curving sinusoidal air-stream ribbons
                for i in 0..ribbon_count {
                    parent.spawn((
                        WindStreakVisual {
                            owner: entity,
                            index: i,
                            count: ribbon_count,
                            kind: WindParticleKind::StreamRibbon,
                            phase_seed: i as f32 * 0.43 + wz.center.x * 0.007,
                        },
                        Sprite {
                            color: Color::srgba(0.84, 0.95, 1.0, 0.36),
                            custom_size: Some(Vec2::new(
                                ribbon_len + (i % 3) as f32 * 6.0,
                                if i % 3 == 0 { 1.6 } else { 1.2 },
                            )),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.0, 0.25)
                            .with_rotation(Quat::from_rotation_z(angle)),
                        world_layer.clone(),
                    ));
                }

                // 2. Scrolling translucent mist wisps (soft smoke puffs drifting along airflow)
                for i in 0..mist_count {
                    let sz = 18.0 + (i % 3) as f32 * 7.0;
                    let sp = if let Some(ref img) = vfx.smoke_puff {
                        Sprite {
                            image: img.clone(),
                            color: Color::srgba(0.76, 0.88, 1.0, 0.14),
                            custom_size: Some(Vec2::new(sz * 1.4, sz)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::srgba(0.76, 0.88, 1.0, 0.10),
                            custom_size: Some(Vec2::new(sz, sz * 0.55)),
                            ..default()
                        }
                    };
                    parent.spawn((
                        WindStreakVisual {
                            owner: entity,
                            index: i,
                            count: mist_count,
                            kind: WindParticleKind::MistWisp,
                            phase_seed: i as f32 * 0.61 + 1.3,
                        },
                        sp,
                        Transform::from_xyz(0.0, 0.0, 0.12)
                            .with_rotation(Quat::from_rotation_z(angle)),
                        world_layer.clone(),
                    ));
                }

                // 3. Fast directional blowing rain / static-spark streaks
                for i in 0..spark_count {
                    parent.spawn((
                        WindStreakVisual {
                            owner: entity,
                            index: i,
                            count: spark_count,
                            kind: WindParticleKind::RainSpark,
                            phase_seed: i as f32 * 0.79 + 2.7,
                        },
                        Sprite {
                            color: Color::srgba(0.92, 0.96, 1.0, 0.45),
                            custom_size: Some(Vec2::new(10.0 + (i % 3) as f32 * 4.0, 1.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.0, 0.32)
                            .with_rotation(Quat::from_rotation_z(angle)),
                        world_layer.clone(),
                    ));
                }

                // 4. Soft feathered entry & exit shimmer wisps (4 subtle edge plumes, zero boxy borders!)
                for i in 0..4u32 {
                    let sp = if let Some(ref img) = vfx.smoke_puff {
                        Sprite {
                            image: img.clone(),
                            color: Color::srgba(0.78, 0.90, 1.0, 0.16),
                            custom_size: Some(Vec2::new(26.0, 11.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::srgba(0.78, 0.90, 1.0, 0.12),
                            custom_size: Some(Vec2::new(22.0, 6.0)),
                            ..default()
                        }
                    };
                    parent.spawn((
                        WindStreakVisual {
                            owner: entity,
                            index: i,
                            count: 4,
                            kind: WindParticleKind::EdgeShimmer,
                            phase_seed: i as f32 * 1.15,
                        },
                        sp,
                        Transform::from_xyz(0.0, 0.0, 0.18),
                        world_layer.clone(),
                    ));
                }

                // 5. Directional pulsing chevrons shown ONLY during cyclic WindZonePhase::Telegraph!
                for i in 0..chevron_count {
                    parent.spawn((
                        WindStreakVisual {
                            owner: entity,
                            index: i,
                            count: chevron_count,
                            kind: WindParticleKind::TelegraphChevron,
                            phase_seed: i as f32 * 0.5,
                        },
                        Sprite {
                            color: Color::linear_rgba(2.4, 1.4, 3.8, 0.0),
                            custom_size: Some(Vec2::new(11.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.0, 0.42)
                            .with_rotation(Quat::from_rotation_z(angle)),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

/// Decorates Stage 3 [`MagRail`] high-speed electrified rail-boost strips with electric-violet
/// chevrons and glowing rail energy!
fn decorate_added_mag_rails(
    mut commands: Commands,
    spire: Res<SpireArtAssets>,
    foundry: Res<FoundryArtAssets>,
    added: Query<(Entity, &MagRail), Added<MagRail>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let tex = spire.mag_rail.as_ref().or(foundry.boost_pad.as_ref());
    for (entity, rail) in &added {
        let size = rail.half_extents * 2.0;
        let sp = if let Some(img) = tex {
            Sprite {
                image: img.clone(),
                flip_x: rail.direction_x < 0.0,
                color: Color::linear_rgb(1.45, 1.20, 1.85),
                custom_size: Some(Vec2::new(size.x, 12.0)),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: false,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: Color::linear_rgb(3.4, 1.2, 5.6),
                custom_size: Some(Vec2::new(size.x, 6.0)),
                ..default()
            }
        };
        commands.entity(entity).insert((
            sp,
            PointLight2d {
                color: LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                intensity: 2.6,
                radius: (size.x * 0.85).clamp(140.0, 260.0),
                height: 24.0,
                falloff: 1.45,
            },
            Transform::from_xyz(rail.center.x, rail.center.y - rail.half_extents.y + 5.0, -2.4),
            world_layer.clone(),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn decorate_added_checkpoint_beacons(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Option<Res<SharedVfxQuadMesh>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &CheckpointBeacon), Added<CheckpointBeacon>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let cp_tex = match campaign.active_stage.art_stage() {
        StageId::Stage2Cryo => cryo.checkpoint.as_ref().or(foundry.checkpoint.as_ref()),
        StageId::Stage3OrbitalSpire => spire.checkpoint.as_ref().or(foundry.checkpoint.as_ref()),
        StageId::Stage4AegisPrime => aegis.checkpoint.as_ref().or(foundry.checkpoint.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.checkpoint.as_ref(),
    };
    for (entity, beacon) in &added {
        let beam_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::LAMP_LIGHT_CONE, 0.0, 0.0, 1.0),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: checkpoint_beam_color(beacon.activated),
                color_b: Vec4::new(1.2, 1.2, 1.2, 1.0),
            },
        });
        commands.entity(entity).with_children(|parent| {
            if let Some(quad) = shared_quad.as_deref() {
                // The lamp cone flipped upright: narrow at the crystal, fading as it rises to
                // the top of the trigger gate.
                let height = crate::enemies::CHECKPOINT_GATE_HEIGHT - 40.0;
                parent.spawn((
                    CheckpointGateBeam { owner: entity },
                    AnimatedVfxEnergy {
                        phase_offset: beacon.pos.x * 0.01,
                    },
                    Mesh2d(quad.0.clone()),
                    MeshMaterial2d(beam_mat),
                    Transform::from_xyz(0.0, 40.0 + height * 0.5, -0.2)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::PI))
                        .with_scale(Vec3::new(30.0, height, 1.0)),
                    world_layer.clone(),
                ));
            }
            if let Some(cp_img) = cp_tex {
                parent.spawn((
                    Sprite {
                        image: cp_img.clone(),
                        custom_size: Some(Vec2::new(20.0, 44.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 22.0, 0.0),
                    world_layer.clone(),
                ));
            } else {
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.22, 0.27, 0.36),
                        custom_size: Some(Vec2::new(12.0, 32.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 16.0, 0.0),
                    world_layer.clone(),
                ));
            }
            // Faceted luminous diamond resonance crystal (amber idle -> electric cyan activated!)
            let crystal_sp = if let Some(ref img) = vfx.beacon_crystal {
                Sprite {
                    image: img.clone(),
                    color: Color::linear_rgb(2.2, 1.1, 0.3),
                    custom_size: Some(Vec2::new(14.0, 20.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(2.2, 1.1, 0.3),
                    custom_size: Some(Vec2::new(9.0, 11.0)),
                    ..default()
                }
            };
            parent.spawn((
                CheckpointBeaconVisual { owner: entity },
                crystal_sp,
                PointLight2d {
                    color: LinearRgba::new(1.0, 0.55, 0.18, 1.0),
                    intensity: 1.5,
                    radius: 140.0,
                    height: 24.0,
                    falloff: 1.5,
                },
                Transform::from_xyz(0.0, 40.0, 0.4),
                world_layer.clone(),
            ));
        });
    }
}

fn decorate_added_collectibles(
    mut commands: Commands,
    foundry: Res<FoundryArtAssets>,
    added: Query<(Entity, &CollectibleItem), Added<CollectibleItem>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, item) in &added {
        match item.kind {
            CollectibleKind::EnergyCore => {
                let sp = if let Some(ref img) = foundry.core {
                    Sprite {
                        image: img.clone(),
                        color: Color::linear_rgb(1.4, 2.2, 2.6),
                        custom_size: Some(Vec2::new(14.0, 14.0)),
                        ..default()
                    }
                } else {
                    Sprite {
                        color: Color::linear_rgb(0.35, 3.8, 5.2),
                        custom_size: Some(Vec2::new(9.0, 9.0)),
                        ..default()
                    }
                };
                commands.entity(entity).insert((
                    sp,
                    Transform::from_xyz(item.pos.x, item.pos.y, 1.2),
                    world_layer.clone(),
                ));
            }
            CollectibleKind::SecretRelic => {
                let sp = if let Some(ref img) = foundry.relic {
                    Sprite {
                        image: img.clone(),
                        color: Color::linear_rgb(1.85, 1.65, 1.2),
                        custom_size: Some(Vec2::new(20.0, 20.0)),
                        ..default()
                    }
                } else {
                    Sprite {
                        color: Color::linear_rgb(5.2, 3.6, 0.55),
                        custom_size: Some(Vec2::new(15.0, 15.0)),
                        ..default()
                    }
                };
                commands.entity(entity).insert((
                    sp,
                    PointLight2d {
                        color: LinearRgba::new(1.0, 0.78, 0.22, 1.0),
                        intensity: 2.8,
                        radius: 160.0,
                        height: 24.0,
                        falloff: 1.4,
                    },
                    Transform::from_xyz(item.pos.x, item.pos.y, 1.5),
                    world_layer.clone(),
                ));
            }
            CollectibleKind::HealCanister => {
                let sp = if let Some(ref img) = foundry.heal {
                    Sprite {
                        image: img.clone(),
                        color: Color::linear_rgb(1.3, 1.8, 1.4),
                        custom_size: Some(Vec2::new(16.0, 20.0)),
                        ..default()
                    }
                } else {
                    Sprite {
                        color: Color::linear_rgb(0.35, 4.4, 1.8),
                        custom_size: Some(Vec2::new(12.0, 16.0)),
                        ..default()
                    }
                };
                commands.entity(entity).insert((
                    sp,
                    PointLight2d {
                        color: LinearRgba::new(0.25, 1.0, 0.50, 1.0),
                        intensity: 2.1,
                        radius: 135.0,
                        height: 20.0,
                        falloff: 1.5,
                    },
                    Transform::from_xyz(item.pos.x, item.pos.y, 1.3),
                    world_layer.clone(),
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decorate_added_breakable_walls(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &BreakableWall), Added<BreakableWall>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    let wall_tex = match stage {
        StageId::Stage2Cryo => cryo
            .breakable_wall
            .as_ref()
            .or(foundry.breakable_wall.as_ref()),
        StageId::Stage3OrbitalSpire => spire
            .breakable_wall
            .as_ref()
            .or(foundry.breakable_wall.as_ref()),
        StageId::Stage4AegisPrime => aegis
            .breakable_wall
            .as_ref()
            .or(foundry.breakable_wall.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.breakable_wall.as_ref(),
    };
    for (entity, wall) in &added {
        let sp = if let Some(img) = wall_tex {
            Sprite {
                image: img.clone(),
                color: match stage {
                    StageId::Stage2Cryo => Color::linear_rgb(1.10, 1.35, 1.55),
                    StageId::Stage3OrbitalSpire => Color::linear_rgb(1.20, 1.10, 1.45),
                    StageId::Stage4AegisPrime => Color::linear_rgb(1.32, 1.12, 1.05),
                    StageId::Prologue | StageId::Stage1Foundry => Color::linear_rgb(1.25, 1.15, 1.05),
                },
                custom_size: Some(wall.size),
                image_mode: SpriteImageMode::Tiled {
                    tile_x: true,
                    tile_y: true,
                    stretch_value: 1.0,
                },
                ..default()
            }
        } else {
            Sprite {
                color: match stage {
                    StageId::Stage2Cryo => Color::srgb(0.20, 0.42, 0.62),
                    StageId::Stage3OrbitalSpire => Color::srgb(0.32, 0.24, 0.48),
                    StageId::Stage4AegisPrime => Color::srgb(0.42, 0.22, 0.24),
                    StageId::Prologue | StageId::Stage1Foundry => Color::srgb(0.32, 0.20, 0.16),
                },
                custom_size: Some(wall.size),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                sp,
                PointLight2d {
                    color: match stage {
                        StageId::Stage2Cryo => LinearRgba::new(0.28, 0.88, 1.0, 1.0),
                        StageId::Stage3OrbitalSpire => LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                        StageId::Stage4AegisPrime => LinearRgba::new(1.0, 0.36, 0.24, 1.0),
                        StageId::Prologue | StageId::Stage1Foundry => LinearRgba::new(1.0, 0.45, 0.14, 1.0),
                    },
                    intensity: 1.8,
                    radius: 130.0,
                    height: 20.0,
                    falloff: 1.5,
                },
                world_layer.clone(),
            ))
            .with_children(|parent| {
                let crack_col = match stage {
                    StageId::Stage2Cryo => Color::linear_rgb(0.45, 3.8, 5.4),
                    StageId::Stage3OrbitalSpire => Color::linear_rgb(3.6, 1.4, 5.8),
                    StageId::Stage4AegisPrime => Color::linear_rgb(5.2, 1.5, 0.45),
                    StageId::Prologue | StageId::Stage1Foundry => Color::linear_rgb(4.6, 1.9, 0.32),
                };
                for (y_off, rot) in [(-14.0, 0.45_f32), (0.0, -0.48), (14.0, 0.40)] {
                    parent.spawn((
                        BreakableWallCrackVisual { owner: entity },
                        Sprite {
                            color: crack_col,
                            custom_size: Some(Vec2::new(wall.size.x * 0.88, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, y_off, 0.3)
                            .with_rotation(Quat::from_rotation_z(rot)),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

fn decorate_added_timed_hazard_beams(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &TimedHazardBeam), Added<TimedHazardBeam>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    for (entity, beam) in &added {
        let size = beam.half_extents * 2.0;
        let beam_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::PLASMA_BEAM, 0.0, 0.0, 0.0),
                params1: Vec4::new((size.y / size.x.max(12.0)).max(2.0), 1.0, 0.0, 1.0),
                color_a: match stage {
                    StageId::Stage2Cryo => Vec4::new(0.40, 3.6, 5.6, 0.96),
                    StageId::Stage3OrbitalSpire => Vec4::new(3.6, 1.2, 6.0, 0.98),
                    StageId::Stage4AegisPrime => Vec4::new(5.6, 1.35, 0.38, 0.98),
                    StageId::Prologue | StageId::Stage1Foundry => Vec4::new(5.2, 1.2, 0.32, 0.96),
                },
                color_b: match stage {
                    StageId::Stage2Cryo => Vec4::new(4.2, 5.6, 5.8, 1.0),
                    StageId::Stage3OrbitalSpire => Vec4::new(5.8, 5.0, 6.0, 1.0),
                    StageId::Stage4AegisPrime => Vec4::new(6.0, 4.8, 2.0, 1.0),
                    StageId::Prologue | StageId::Stage1Foundry => Vec4::new(5.8, 4.8, 2.4, 1.0),
                },
            },
        });
        commands.entity(entity).with_children(|parent| {
            // Heavy armored industrial plasma vent emitter anchored flush at the floor!
            let nozzle_sp = if let Some(ref img) = vfx.emitter_nozzle {
                Sprite {
                    image: img.clone(),
                    custom_size: Some(Vec2::new((size.x + 12.0).max(32.0), 12.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgb(0.32, 0.24, 0.30),
                    custom_size: Some(Vec2::new(size.x + 8.0, 8.0)),
                    ..default()
                }
            };
            parent.spawn((
                nozzle_sp,
                Transform::from_xyz(0.0, -beam.half_extents.y + 6.0, 0.4),
                world_layer.clone(),
            ));
            // GPU-shader plasma laser column (Off -> Flickering Dashed Targeting Sightline -> Crackling Active Beam!)
            parent.spawn((
                TimedBeamColumnVisual {
                    owner: entity,
                    size,
                },
                AnimatedVfxEnergy {
                    phase_offset: beam.center.x * 0.017,
                },
                Mesh2d(shared_quad.0.clone()),
                MeshMaterial2d(beam_mat),
                PointLight2d {
                    color: LinearRgba::new(1.0, 0.28, 0.18, 1.0),
                    intensity: 0.0,
                    radius: 150.0,
                    height: 22.0,
                    falloff: 1.4,
                },
                Transform::from_xyz(0.0, 0.0, 0.2)
                    .with_scale(Vec3::new((size.x * 1.75).max(28.0), size.y, 1.0)),
                world_layer.clone(),
            ));
        });
    }
}

fn decorate_added_loop_splines(
    mut commands: Commands,
    added: Query<&LoopSpline, Added<LoopSpline>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for spline in &added {
        let pts = spline.polyline_points(48);
        for window in pts.windows(2) {
            let a = window[0];
            let b = window[1];
            let delta = b - a;
            let seg_len = delta.length().max(1.0);
            let mid = (a + b) * 0.5;
            let angle = delta.y.atan2(delta.x);
            let tangent = delta / seg_len;
            let inward_n = Vec2::new(-tangent.y, tangent.x);

            commands.spawn((
                StageWorldEntity,
                Sprite {
                    color: Color::srgb(0.16, 0.21, 0.32),
                    custom_size: Some(Vec2::new(seg_len + 2.5, 10.0)),
                    ..default()
                },
                Transform::from_xyz(mid.x - inward_n.x * 5.0, mid.y - inward_n.y * 5.0, -8.0)
                    .with_rotation(Quat::from_rotation_z(angle)),
                world_layer.clone(),
            ));
            commands.spawn((
                StageWorldEntity,
                Sprite {
                    color: Color::linear_rgb(0.22, 2.35, 3.8),
                    custom_size: Some(Vec2::new(seg_len + 1.5, 2.0)),
                    ..default()
                },
                Transform::from_xyz(mid.x - inward_n.x * 1.0, mid.y - inward_n.y * 1.0, -7.0)
                    .with_rotation(Quat::from_rotation_z(angle)),
                world_layer.clone(),
            ));
        }

        let apex = spline.sample(0.5);
        commands.spawn((
            StageWorldEntity,
            PointLight2d {
                color: LinearRgba::new(0.25, 0.88, 1.0, 1.0),
                intensity: 2.6,
                radius: 230.0,
                height: 36.0,
                falloff: 1.35,
            },
            Sprite {
                color: Color::linear_rgb(0.35, 3.2, 4.5),
                custom_size: Some(Vec2::new(10.0, 10.0)),
                ..default()
            },
            Transform::from_xyz(apex.position.x, apex.position.y - 26.0, -5.0),
            world_layer.clone(),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn decorate_added_spike_hazards(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &SpikeHazard, Option<&PhaseEra>), Added<SpikeHazard>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let stage = campaign.active_stage.art_stage();
    let spike_tex = match stage {
        StageId::Stage2Cryo => cryo.spikes.as_ref().or(foundry.spikes.as_ref()),
        StageId::Stage3OrbitalSpire => spire.spikes.as_ref().or(foundry.spikes.as_ref()),
        StageId::Stage4AegisPrime => aegis.spikes.as_ref().or(foundry.spikes.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.spikes.as_ref(),
    };
    for (entity, spike, maybe_era) in &added {
        let era = maybe_era.copied().unwrap_or(PhaseEra::Both);
        let size = spike.half_extents * 2.0;
        let active_col = match stage {
            StageId::Stage2Cryo => Color::linear_rgb(1.1, 1.35, 1.55),
            StageId::Stage3OrbitalSpire => Color::linear_rgb(1.40, 1.15, 1.75),
            StageId::Stage4AegisPrime => Color::linear_rgb(1.65, 1.05, 0.85),
            StageId::Prologue | StageId::Stage1Foundry => Color::linear_rgb(1.45, 1.05, 1.05),
        };
        if let Some(img) = spike_tex {
            commands.entity(entity).insert((
                Sprite {
                    image: img.clone(),
                    color: active_col,
                    custom_size: Some(Vec2::new(size.x, size.y.max(14.0))),
                    image_mode: SpriteImageMode::Tiled {
                        tile_x: true,
                        tile_y: false,
                        stretch_value: 1.0,
                    },
                    ..default()
                },
                Transform::from_xyz(
                    spike.center.x,
                    spike.center.y - spike.half_extents.y + size.y.max(14.0) * 0.5,
                    -3.2,
                ),
                world_layer.clone(),
            ));
            if era != PhaseEra::Both {
                commands.entity(entity).insert(PhaseEraVisual {
                    era,
                    active_color: active_col,
                });
            }
        } else {
            commands
                .entity(entity)
                .insert((
                    Sprite {
                        color: Color::srgb(0.30, 0.10, 0.14),
                        custom_size: Some(Vec2::new(size.x, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        spike.center.x,
                        spike.center.y - spike.half_extents.y + 2.0,
                        -4.0,
                    ),
                    world_layer.clone(),
                ))
                .with_children(|parent| {
                    let teeth = ((size.x / 8.0).floor() as i32).max(2);
                    let step = size.x / teeth as f32;
                    for i in 0..teeth {
                        let tx = -spike.half_extents.x + step * (i as f32 + 0.5);
                        parent.spawn((
                            Sprite {
                                color: Color::linear_rgb(4.0, 0.35, 0.45),
                                custom_size: Some(Vec2::new(4.0, size.y - 2.0)),
                                ..default()
                            },
                            Transform::from_xyz(tx, size.y * 0.45, 0.2),
                            world_layer.clone(),
                        ));
                    }
                });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decorate_added_wall_turrets(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    foundry: Res<FoundryArtAssets>,
    cryo: Res<CryoArtAssets>,
    spire: Res<SpireArtAssets>,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &WallTurret), Added<WallTurret>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let turret_tex = match campaign.active_stage.art_stage() {
        StageId::Stage2Cryo => cryo.turret.as_ref().or(foundry.turret.as_ref()),
        StageId::Stage3OrbitalSpire => spire.turret.as_ref().or(foundry.turret.as_ref()),
        StageId::Stage4AegisPrime => aegis.turret.as_ref().or(foundry.turret.as_ref()),
        StageId::Prologue | StageId::Stage1Foundry => foundry.turret.as_ref(),
    };
    for (entity, turret) in &added {
        commands.entity(entity).with_children(|parent| {
            if let Some(img) = turret_tex {
                parent.spawn((
                    Sprite {
                        image: img.clone(),
                        flip_x: turret.facing < 0.0,
                        custom_size: Some(Vec2::new(24.0, 24.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 1.0),
                    world_layer.clone(),
                ));
            } else {
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.24, 0.27, 0.36),
                        custom_size: Some(Vec2::new(18.0, 18.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 1.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Sprite {
                        color: Color::srgb(0.38, 0.42, 0.52),
                        custom_size: Some(Vec2::new(12.0, 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(turret.facing * 9.0, 0.0, 1.2),
                    world_layer.clone(),
                ));
            }
            // Glowing telegraph sensor LED right over optical eye
            parent.spawn((
                TurretTelegraphLed { owner: entity },
                Sprite {
                    color: Color::linear_rgb(3.6, 0.35, 0.45),
                    custom_size: Some(Vec2::new(5.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(turret.facing * 2.0, 1.5, 1.4),
                world_layer.clone(),
            ));
        });
    }
}

fn decorate_added_enemy_fighters(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    vfx: Res<VfxArtAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    added: Query<(Entity, &EnemyFighter, &KinematicBody), Added<EnemyFighter>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    for (entity, fighter, body) in &added {
        let is_boss = fighter.archetype.is_boss();
        // Exact measured boot-sole height from each baked sprite sheet so EVERY enemy plants
        // flush on solid decks, slopes, and one-way catwalks with ZERO hovering!
        let (pack, foot_dist) = match fighter.archetype {
            EnemyArchetype::LightStriker => ("rogue", 34.5_f32),
            EnemyArchetype::HeavyBrawler => ("barbarian", 26.0),
            EnemyArchetype::ArcaneZoner => ("mage", 26.5),
            EnemyArchetype::ShadowAssassin => ("assassin", 35.0),
            EnemyArchetype::FoundryBoss => ("boss", 33.5),
            EnemyArchetype::CryoBoss => ("borealis", 34.5),
            EnemyArchetype::VoltBoss => ("vex9", 36.0),
            EnemyArchetype::ArchitectBoss => ("architect", 36.0),
        };
        let foot_offset_y = foot_dist - body.half_extents.y;

        if let Some(baked) = load_baked_sprite_handles(
            &asset_server,
            &mut meshes,
            &mut sprite_materials,
            pack,
            "idle",
            OutlineTeam::for_enemy(is_boss),
        ) {
            commands.entity(entity).with_children(|parent| {
                // Ground contact shadow anchoring enemy boots firmly onto every platform!
                let shadow_w = if fighter.archetype == EnemyArchetype::VoltBoss {
                    32.0
                } else if is_boss {
                    52.0
                } else if fighter.archetype == EnemyArchetype::HeavyBrawler {
                    32.0
                } else {
                    26.0
                };
                let shadow_h = if is_boss { 10.0 } else { 7.0 };
                let enemy_shadow_sp = if let Some(ref img) = vfx.shadow_oval {
                    Sprite {
                        image: img.clone(),
                        color: Color::srgba(1.0, 1.0, 1.0, 0.70),
                        custom_size: Some(Vec2::new(shadow_w, shadow_h)),
                        ..default()
                    }
                } else {
                    Sprite {
                        color: Color::srgba(0.02, 0.03, 0.06, 0.56),
                        custom_size: Some(Vec2::new(shadow_w, if is_boss { 6.0 } else { 4.0 })),
                        ..default()
                    }
                };
                parent.spawn((
                    Name::new(format!("EnemyContactShadow_{}", pack)),
                    GroundContactShadow {
                        owner: entity,
                        base_width: shadow_w,
                    },
                    enemy_shadow_sp,
                    Transform::from_xyz(0.0, -body.half_extents.y + 1.0, 1.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Name::new(format!("EnemyVisual_{}", pack)),
                    EnemySpriteVisual {
                        owner: entity,
                        jitter_phase: 0.0,
                        base_y: foot_offset_y,
                        foot_dist,
                        last_state_tag: 0,
                        last_variant: 255,
                        was_grounded: true,
                        squash: Vec2::ONE,
                        lean_rad: 0.0,
                    },
                    baked.animator,
                    Mesh2d(baked.mesh),
                    MeshMaterial2d(baked.material),
                    Transform::from_xyz(0.0, foot_offset_y, if is_boss { 1.8 } else { 1.5 }),
                    world_layer.clone(),
                ));
                if is_boss {
                    // Dramatic boss rim light: molten orange (Vulcanus), glacial cyan (Borealis), electric violet (VEX-9), or Crimson-Gold (THE ARCHITECT)!
                    let (rim_color, rim_intensity) = match fighter.archetype {
                        EnemyArchetype::CryoBoss => (LinearRgba::new(0.28, 0.85, 1.0, 1.0), 2.15),
                        EnemyArchetype::VoltBoss => (LinearRgba::new(0.76, 0.34, 1.0, 1.0), 2.30),
                        EnemyArchetype::ArchitectBoss => (LinearRgba::new(1.0, 0.44, 0.22, 1.0), 2.60),
                        _ => (LinearRgba::new(1.0, 0.44, 0.14, 1.0), 2.35),
                    };
                    parent.spawn((
                        Name::new("BossRimLight"),
                        PointLight2d {
                            color: rim_color,
                            intensity: rim_intensity,
                            radius: 185.0,
                            height: 36.0,
                            falloff: 1.4,
                        },
                        Transform::from_xyz(0.0, 18.0, 4.0),
                    ));
                    if fighter.archetype == EnemyArchetype::ArchitectBoss {
                        // Iconic floating Crimson-Gold Core Diamond halo rotating behind THE ARCHITECT!
                        for i in 0..4 {
                            let angle = (i as f32 / 4.0) * std::f32::consts::FRAC_PI_2;
                            parent.spawn((
                                ArchitectHaloVisual,
                                Sprite {
                                    color: if i % 2 == 0 {
                                        Color::linear_rgba(5.2, 2.0, 0.48, 0.82)
                                    } else {
                                        Color::linear_rgba(5.6, 3.8, 0.95, 0.72)
                                    },
                                    custom_size: Some(Vec2::new(56.0, 2.5)),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 28.0, 1.3)
                                    .with_rotation(Quat::from_rotation_z(angle)),
                                world_layer.clone(),
                            ));
                        }
                    }
                }
            });
        } else {
            let fallback_color = match fighter.archetype {
                EnemyArchetype::HeavyBrawler => Color::srgb(0.65, 0.22, 0.25),
                EnemyArchetype::LightStriker => Color::srgb(0.75, 0.34, 0.24),
                EnemyArchetype::ArcaneZoner => Color::srgb(0.58, 0.20, 0.78),
                EnemyArchetype::ShadowAssassin => Color::srgb(0.72, 0.16, 0.48),
                EnemyArchetype::FoundryBoss => Color::linear_rgb(4.0, 1.2, 0.3),
                EnemyArchetype::CryoBoss => Color::linear_rgb(0.35, 3.6, 5.2),
                EnemyArchetype::VoltBoss => Color::linear_rgb(3.6, 1.4, 5.8),
                EnemyArchetype::ArchitectBoss => Color::linear_rgb(5.4, 1.6, 0.55),
            };
            commands.entity(entity).with_children(|parent| {
                parent.spawn((
                    Sprite {
                        color: fallback_color,
                        custom_size: Some(body.half_extents * 2.0),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 1.5),
                    world_layer.clone(),
                ));
            });
        }

        // Attach crisp miniature overhead pixel-art HP bar cleanly above enemy head
        if !is_boss {
            let bar_w = if fighter.archetype == EnemyArchetype::HeavyBrawler {
                32.0
            } else {
                24.0
            };
            let bar_y = body.half_extents.y + 22.0;
            commands.entity(entity).with_children(|parent| {
                parent.spawn((
                    Sprite {
                        color: Color::srgba(0.04, 0.05, 0.08, 0.85),
                        custom_size: Some(Vec2::new(bar_w + 2.0, 5.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, bar_y, 7.0),
                    world_layer.clone(),
                ));
                parent.spawn((
                    EnemyHealthBarFill {
                        owner: entity,
                        max_width: bar_w,
                    },
                    Sprite {
                        color: Color::srgb(0.95, 0.26, 0.28),
                        custom_size: Some(Vec2::new(bar_w, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, bar_y, 7.1),
                    world_layer.clone(),
                ));
            });
        }
    }
}

fn decorate_added_buster_projectiles(
    mut commands: Commands,
    vfx: Res<VfxArtAssets>,
    added: Query<(Entity, &BusterProjectile), Added<BusterProjectile>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, proj) in &added {
        let flip_x = proj.velocity.x < 0.0;
        if proj.charged {
            let sp = if let Some(ref img) = vfx.buster_charged {
                Sprite {
                    image: img.clone(),
                    flip_x,
                    color: Color::linear_rgb(1.45, 2.2, 2.8),
                    custom_size: Some(Vec2::new(36.0, 22.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(0.35, 3.6, 5.2),
                    custom_size: Some(Vec2::new(26.0, 15.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(0.22, 0.95, 1.0, 1.0),
                    intensity: 3.2,
                    radius: 195.0,
                    height: 22.0,
                    falloff: 1.35,
                },
                world_layer.clone(),
            ));
        } else {
            let sp = if let Some(ref img) = vfx.buster_pellet {
                Sprite {
                    image: img.clone(),
                    flip_x,
                    color: Color::linear_rgb(1.4, 2.1, 2.6),
                    custom_size: Some(Vec2::new(18.0, 10.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(0.6, 3.8, 4.8),
                    custom_size: Some(Vec2::new(10.0, 5.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(0.25, 0.9, 1.0, 1.0),
                    intensity: 1.5,
                    radius: 110.0,
                    height: 18.0,
                    falloff: 1.6,
                },
                world_layer.clone(),
            ));
        }
    }
}

fn decorate_added_breaker_waves(
    mut commands: Commands,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &BreakerWaveProjectile), Added<BreakerWaveProjectile>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, wave) in &added {
        let dir = wave.facing.signum();
        let (col_a, col_b, light_col, scale_px) = match wave.aspect {
            AspectDiamond::Rift => (
                Vec4::new(0.24, 3.4, 5.0, 0.98),
                Vec4::new(4.6, 5.4, 5.8, 1.0),
                LinearRgba::new(0.20, 0.95, 1.0, 1.0),
                48.0,
            ),
            AspectDiamond::Forge => (
                Vec4::new(5.2, 2.2, 0.32, 0.98),
                Vec4::new(5.8, 5.2, 2.4, 1.0),
                LinearRgba::new(1.0, 0.52, 0.16, 1.0),
                58.0,
            ),
            AspectDiamond::Stasis => (
                Vec4::new(0.42, 3.2, 5.6, 0.98),
                Vec4::new(4.4, 5.6, 5.8, 1.0),
                LinearRgba::new(0.35, 0.84, 1.0, 1.0),
                50.0,
            ),
            AspectDiamond::Volt => (
                Vec4::new(3.6, 1.2, 5.8, 0.98),
                Vec4::new(5.6, 4.8, 6.0, 1.0),
                LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                54.0,
            ),
            AspectDiamond::Core => (
                Vec4::new(5.6, 1.45, 0.42, 0.99),
                Vec4::new(6.0, 4.9, 1.9, 1.0),
                LinearRgba::new(1.0, 0.42, 0.22, 1.0),
                62.0,
            ),
        };
        let wave_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CRESCENT_SLASH, 0.0, 0.15, 1.2),
                params1: Vec4::new(1.0, 1.48, 0.0, dir),
                color_a: col_a,
                color_b: col_b,
            },
        });
        commands
            .entity(entity)
            .insert((
                PointLight2d {
                    color: light_col,
                    intensity: 3.0,
                    radius: 175.0,
                    height: 22.0,
                    falloff: 1.4,
                },
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    AnimatedVfxEnergy { phase_offset: 0.0 },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(wave_mat),
                    Transform::from_xyz(-dir * 8.0, 0.0, 0.1)
                        .with_scale(Vec3::new(scale_px, scale_px, 1.0)),
                    world_layer.clone(),
                ));
            });
    }
}

fn decorate_added_turret_projectiles(
    mut commands: Commands,
    vfx: Res<VfxArtAssets>,
    mut added: Query<(Entity, &TurretProjectile, &mut Transform), Added<TurretProjectile>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, proj, mut tf) in &mut added {
        let flip_x = proj.velocity.x < 0.0;
        if proj.is_golden_lance {
            let ang = proj.velocity.y.atan2(proj.velocity.x);
            tf.rotation = Quat::from_rotation_z(ang);
            let sp = if let Some(ref img) = vfx.buster_charged {
                Sprite {
                    image: img.clone(),
                    color: Color::linear_rgb(3.6, 1.45, 0.55),
                    custom_size: Some(Vec2::new(34.0, 12.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(5.6, 2.4, 0.55),
                    custom_size: Some(Vec2::new(28.0, 6.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(1.0, 0.44, 0.20, 1.0),
                    intensity: 3.1,
                    radius: 175.0,
                    height: 22.0,
                    falloff: 1.4,
                },
                world_layer.clone(),
            ));
        } else if proj.is_volt_wave {
            let sp = if let Some(ref img) = vfx.magma_wave {
                Sprite {
                    image: img.clone(),
                    flip_x,
                    color: Color::linear_rgb(2.6, 0.95, 4.6),
                    custom_size: Some(Vec2::new(32.0, 24.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(3.6, 1.4, 5.8),
                    custom_size: Some(Vec2::new(20.0, 18.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                    intensity: 2.8,
                    radius: 165.0,
                    height: 22.0,
                    falloff: 1.4,
                },
                world_layer.clone(),
            ));
        } else if proj.is_cryo_wave {
            let sp = if let Some(ref img) = vfx.magma_wave {
                Sprite {
                    image: img.clone(),
                    flip_x,
                    color: Color::linear_rgb(0.45, 2.6, 3.6),
                    custom_size: Some(Vec2::new(30.0, 22.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(0.42, 3.8, 5.6),
                    custom_size: Some(Vec2::new(18.0, 16.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(0.28, 0.88, 1.0, 1.0),
                    intensity: 2.6,
                    radius: 155.0,
                    height: 20.0,
                    falloff: 1.4,
                },
                world_layer.clone(),
            ));
        } else if proj.is_magma_wave {
            let sp = if let Some(ref img) = vfx.magma_wave {
                Sprite {
                    image: img.clone(),
                    flip_x,
                    color: Color::linear_rgb(2.0, 1.5, 1.0),
                    custom_size: Some(Vec2::new(30.0, 22.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(5.2, 2.0, 0.32),
                    custom_size: Some(Vec2::new(18.0, 16.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(1.0, 0.50, 0.12, 1.0),
                    intensity: 2.6,
                    radius: 155.0,
                    height: 20.0,
                    falloff: 1.4,
                },
                world_layer.clone(),
            ));
        } else if proj.is_arcane {
            let sp = if let Some(ref img) = vfx.arcane_orb {
                Sprite {
                    image: img.clone(),
                    color: Color::linear_rgb(1.9, 1.3, 2.4),
                    custom_size: Some(Vec2::new(18.0, 18.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(3.8, 0.55, 5.2),
                    custom_size: Some(Vec2::new(12.0, 12.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(0.82, 0.24, 1.0, 1.0),
                    intensity: 2.2,
                    radius: 135.0,
                    height: 20.0,
                    falloff: 1.5,
                },
                world_layer.clone(),
            ));
        } else {
            let sp = if let Some(ref img) = vfx.turret_bolt {
                Sprite {
                    image: img.clone(),
                    color: Color::linear_rgb(2.1, 1.2, 1.4),
                    custom_size: Some(Vec2::new(14.0, 14.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::linear_rgb(4.6, 0.45, 0.65),
                    custom_size: Some(Vec2::new(9.0, 9.0)),
                    ..default()
                }
            };
            commands.entity(entity).insert((
                sp,
                PointLight2d {
                    color: LinearRgba::new(1.0, 0.2, 0.35, 1.0),
                    intensity: 1.7,
                    radius: 105.0,
                    height: 18.0,
                    falloff: 1.6,
                },
                world_layer.clone(),
            ));
        }
    }
}

/// Renders subtle neon danger border rails outlining the Zone C Smash Blast Zone.
fn decorate_added_blast_zones(mut commands: Commands, added: Query<&BlastZone, Added<BlastZone>>) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let border_color = Color::srgba(0.65, 0.20, 0.90, 0.35);

    for zone in &added {
        let w = zone.max.x - zone.min.x;
        let h = zone.max.y - zone.min.y;
        let cx = (zone.min.x + zone.max.x) * 0.5;
        let cy = (zone.min.y + zone.max.y) * 0.5;

        for (pos, size) in [
            (Vec2::new(zone.max.x, cy), Vec2::new(2.0, h)),
            (Vec2::new(cx, zone.max.y), Vec2::new(w, 2.0)),
            (Vec2::new(cx, zone.min.y), Vec2::new(w, 2.0)),
        ] {
            commands.spawn((
                StageWorldEntity,
                Sprite {
                    color: border_color,
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, -12.0),
                world_layer.clone(),
            ));
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn drive_player_visuals_and_animations(
    time: Res<Time>,
    state: Res<State<AppState>>,
    config: Res<PhysicsConfig>,
    overdrive: Res<OverdriveResonance>,
    mut last_attack: ResMut<LastVisualAttack>,
    players: Query<
        (
            &KinematicBody,
            &AttackState,
            Option<&SnowmobileRider>,
            Option<&ShieldState>,
            Option<&CounterStance>,
            Option<&MeteorDiveState>,
            Option<&AirDodgeState>,
            Option<&GroundDodgeState>,
            Option<&SmashChargeState>,
            Option<&Hitstop>,
            Option<&Hitstun>,
            Option<&Invulnerable>,
            Option<&RiftOvercharge>,
        ),
        With<Player>,
    >,
    mut pivots: Query<&mut Transform, (With<PlayerFeetPivot>, Without<PlayerSpriteVisual>)>,
    mut visuals: Query<
        (
            &mut SpriteSheetAnimator,
            &MeshMaterial2d<SpriteLitMaterial>,
            &mut Transform,
        ),
        (With<PlayerSpriteVisual>, Without<PlayerFeetPivot>),
    >,
    mut materials: ResMut<Assets<SpriteLitMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let Ok((
        body,
        attack,
        rider,
        shield,
        counter,
        dive,
        air_dodge,
        ground_dodge,
        smash_charge,
        hitstop,
        hitstun,
        invuln,
        overcharge,
    )) = players.single()
    else {
        return;
    };

    let dt = time.delta_secs();
    let in_hitstop = hitstop.is_some_and(Hitstop::is_active);
    let in_hitstun = hitstun.is_some_and(Hitstun::is_active);
    let in_overcharge = overcharge.is_some_and(RiftOvercharge::is_active);
    let in_air_dodge = air_dodge.is_some_and(|a| a.active_timer > 0.0);
    let in_ground_dodge = ground_dodge.is_some_and(GroundDodgeState::is_active);
    let smash_charge_ratio = smash_charge
        .filter(|s| s.is_visibly_charging())
        .map(SmashChargeState::charge_ratio);
    let in_shield = shield.is_some_and(|s| s.active);
    let in_counter = counter.is_some_and(CounterStance::is_active);
    let in_dive = dive.is_some_and(|d| d.active);
    let spin_charge = match body.state {
        MovementState::SpinCharging { charge } => Some(charge),
        _ => None,
    };

    let blink_alpha = if in_air_dodge || in_ground_dodge {
        0.54
    } else if invuln.is_some_and(Invulnerable::is_active) {
        if ((time.elapsed_secs() * 24.0) as u32).is_multiple_of(2) {
            0.35
        } else {
            1.0
        }
    } else {
        1.0
    };

    let grav_sign = if body.is_gravity_inverted() {
        -1.0_f32
    } else {
        1.0_f32
    };
    let foot_pivot_y = -body.half_extents.y * grav_sign;

    let on_snowmobile = rider.is_some_and(|r| r.mounted);
    let dismount_flip_t = rider.map_or(0.0, |r| r.dismount_flip_timer);

    for mut pivot_tf in &mut pivots {
        pivot_tf.translation.y = foot_pivot_y;
        if dismount_flip_t > 0.0 && !on_snowmobile {
            // Heroic 360-degree somersault vault off the Snowmobile cliff kicker!
            let frac = 1.0 - (dismount_flip_t / 0.65).clamp(0.0, 1.0);
            pivot_tf.rotation = Quat::from_rotation_z(-frac * std::f32::consts::TAU);
            pivot_tf.scale = Vec3::new(1.0, grav_sign, 1.0);
        } else if in_hitstun {
            // Unmistakable electric dazed rattle while stunned/hitstunned!
            let rattle = (time.elapsed_secs() * 68.0).sin() * 0.085;
            pivot_tf.rotation = Quat::from_rotation_z(body.visual_angle + rattle);
            pivot_tf.scale = Vec3::new(1.04, 0.96 * grav_sign, 1.0);
        } else if let Some(charge) = spin_charge {
            let vib = ((time.elapsed_secs() * (45.0 + charge * 55.0)).sin()) * 0.14;
            pivot_tf.rotation = Quat::from_rotation_z(body.visual_angle - body.facing * 0.28 + vib);
            pivot_tf.scale = Vec3::new(1.0 + charge * 0.12, (0.80 - charge * 0.12) * grav_sign, 1.0);
        } else if let Some(ratio) = smash_charge_ratio {
            // Iconic Smash Bros. weapon charge squash + rapid rumble vibration!
            let vib = ((time.elapsed_secs() * (52.0 + ratio * 48.0)).sin()) * (0.04 + ratio * 0.08);
            pivot_tf.rotation = Quat::from_rotation_z(body.visual_angle + vib);
            pivot_tf.scale = Vec3::new(1.0 + ratio * 0.10, (0.96 - ratio * 0.08) * grav_sign, 1.0);
        } else {
            pivot_tf.rotation = Quat::from_rotation_z(body.visual_angle);
            pivot_tf.scale = Vec3::new(1.0, grav_sign, 1.0);
        }
    }

    for (mut animator, mat_handle, mut sprite_tf) in &mut visuals {
        if on_snowmobile {
            sprite_tf.translation.x = -6.0;
            sprite_tf.translation.y = 34.0;
        } else {
            sprite_tf.translation.x = 0.0;
            sprite_tf.translation.y = 28.0;
        }
        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            if in_hitstun {
                // High-visibility electric yellow-amber / white pulse so Hitstun & Shield Break
                // stun are 100% unmistakable and never feel like dropped inputs!
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 34.0).sin();
                mat.data.tint = Vec4::new(
                    2.25 + pulse * 1.35,
                    1.85 + pulse * 1.15,
                    0.45 + pulse * 1.10,
                    1.0,
                );
            } else if let Some(ratio) = smash_charge_ratio {
                // Pulsing golden-amber Smash Charge aura!
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * (24.0 + ratio * 22.0)).sin();
                mat.data.tint = Vec4::new(
                    1.6 + ratio * 1.4 + pulse * 0.6,
                    1.3 + ratio * 1.0 + pulse * 0.4,
                    0.55 + (1.0 - ratio) * 0.6,
                    1.0,
                );
            } else if in_counter {
                // Radiant Aegis gold-white counter stance aura!
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 32.0).sin();
                mat.data.tint = Vec4::new(2.3 + pulse * 0.9, 1.9 + pulse * 0.6, 0.65, 1.0);
            } else if in_dive {
                // Blazing molten meteor-dive tint!
                mat.data.tint = Vec4::new(2.5, 1.35, 0.45, 1.0);
            } else if in_air_dodge || in_ground_dodge {
                mat.data.tint = Vec4::new(0.45, 1.85, 2.8, blink_alpha);
            } else if let Some(charge) = spin_charge {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 34.0).sin();
                mat.data.tint = Vec4::new(
                    1.0 + charge * 1.4 * pulse,
                    1.0 + charge * 1.1,
                    1.2 + charge * 1.8 * (1.0 - pulse),
                    1.0,
                );
            } else if in_overcharge {
                // Stage 4 Singularity Orb RIFT OVERCHARGE (1.5x damage): blazing crimson-gold / cyan aura!
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 18.0).sin();
                mat.data.tint = Vec4::new(
                    1.55 + 0.75 * pulse,
                    1.10 + 0.45 * pulse,
                    0.72 + 0.78 * (1.0 - pulse),
                    blink_alpha,
                );
            } else if overdrive.active {
                // Phase 3 Finale Overdrive Resonance: radiant golden-cyan heroic aura!
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 14.0).sin();
                mat.data.tint = Vec4::new(
                    1.05 + 0.35 * pulse,
                    1.05 + 0.25 * (1.0 - pulse),
                    1.10 + 0.30 * (1.0 - pulse),
                    blink_alpha,
                );
            } else {
                // Balanced true-color hero lighting preserving Levy's 1700s steel-navy coat
                // and leather boots without washing them out.
                mat.data.tint = Vec4::new(0.86, 0.88, 0.92, blink_alpha);
            }
            mat.data.fx_params.y = if in_hitstop && in_hitstun {
                0.90
            } else if in_hitstun {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 34.0).sin();
                0.28 + pulse * 0.34
            } else {
                0.0
            };
        }

        if *state.get() == AppState::Title {
            animator.flip_x = false;
            animator.play("idle");
            animator.tick(dt);
            continue;
        }

        if in_hitstop {
            continue;
        }

        if matches!(body.state, MovementState::LoopLocked { .. }) {
            animator.flip_x = false;
            animator.play("sprint");
            animator.tick(dt * 1.25);
            continue;
        }

        animator.flip_x = body.facing < 0.0;

        if on_snowmobile {
            animator.flip_x = false;
            if attack.buster_anim_timer > 0.0 {
                animator.play("buster_shot");
            } else {
                animator.play("sprint");
            }
            animator.tick(dt * 0.75);
            continue;
        }

        if hitstun.is_some_and(Hitstun::is_active) {
            animator.play("hitstun");
            animator.tick(dt);
            continue;
        }

        if let Some(gd) = ground_dodge
            && gd.is_active()
        {
            animator.play(gd.animation_name());
        } else if let Some(sc) = smash_charge
            && sc.is_visibly_charging()
            && sc.kind.is_some()
        {
            // Hold Levy's dramatic sky-high raised-saber coiled windup (`telegraph`) during Smash Charge!
            if last_attack.last_move != sc.kind {
                animator.play_restart("telegraph");
                last_attack.last_move = sc.kind;
            } else {
                animator.play("telegraph");
            }
            animator.tick(dt * 0.85);
            continue;
        } else if in_counter || in_dive {
            animator.play("down_special");
        } else if let Some(move_kind) = attack.active_move {
            // New moves play their own clip once it is baked, and a stand-in clip until then.
            let has_own_clip = animator.has_clip(move_kind.animation_name());
            let clip = if has_own_clip {
                move_kind.animation_name()
            } else {
                move_kind.animation_fallback()
            };
            // The F-air stand-in for B-air has to be mirrored to swing behind Levy.
            let flip_override = if move_kind == AttackKind::BackAir && !has_own_clip {
                !animator.flip_x
            } else {
                animator.flip_x
            };
            animator.flip_x = flip_override;
            let restarted = last_attack.last_move != Some(move_kind)
                || attack.active_timer > last_attack.last_active_timer + 0.005;
            if restarted {
                animator.play_restart(clip);
            } else {
                animator.play(clip);
            }
            last_attack.last_move = Some(move_kind);
            last_attack.last_active_timer = attack.active_timer;
        } else {
            last_attack.last_move = None;
            last_attack.last_active_timer = 0.0;

            if in_shield {
                animator.play("guard");
            } else if attack.buster_anim_timer > 0.0 {
                animator.play("buster");
            } else {
                match body.state {
                    MovementState::Grounded => {
                        let spd = body.speed();
                        if spd >= config.run_max_speed * 1.15 {
                            animator.play("sprint");
                        } else if spd >= 18.0 {
                            animator.play("run");
                        } else {
                            animator.play("idle");
                        }
                    }
                    MovementState::SpinCharging { .. } => {
                        animator.play("sprint");
                    }
                    MovementState::Airborne | MovementState::WallSliding { .. } => {
                        if body.velocity.y * grav_sign > 20.0 {
                            animator.play("jump");
                        } else {
                            animator.play("fall");
                        }
                    }
                    MovementState::LoopLocked { .. } => {}
                }
            }
        }

        animator.tick(dt);
    }
}

/// Spawns translucent cyan/amber Sonic afterimage ghost trails every `0.04s` whenever
/// player speed exceeds `80%` of `sprint_max_speed` (or while traversing a 360° loop).
#[allow(clippy::too_many_arguments)]
fn spawn_and_fade_speed_afterimages(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    config: Res<PhysicsConfig>,
    cache: Option<Res<HeroSpriteCache>>,
    mut spawner: ResMut<AfterimageSpawner>,
    players: Query<(&KinematicBody, Option<&RiftOvercharge>), With<Player>>,
    hero_visuals: Query<(&GlobalTransform, &SpriteSheetAnimator), With<PlayerSpriteVisual>>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    mut ghosts: Query<(Entity, &mut AfterimageGhost, &MeshMaterial2d<SpriteLitMaterial>)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();

    // Fade existing afterimages smoothly
    for (entity, mut ghost, mat_handle) in &mut ghosts {
        ghost.remaining -= dt;
        if ghost.remaining <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        if let Some(mut mat) = sprite_materials.get_mut(&mat_handle.0) {
            let frac = (ghost.remaining / ghost.max_lifetime).clamp(0.0, 1.0);
            mat.data.tint.w = ghost.base_alpha * frac;
        }
    }

    if *state.get() != AppState::Playing {
        return;
    }

    let Some(cache) = cache else {
        return;
    };
    let Ok((body, overcharge)) = players.single() else {
        return;
    };
    let Ok((global_tf, animator)) = hero_visuals.single() else {
        return;
    };

    let overcharged = overcharge.is_some_and(RiftOvercharge::is_active);
    let speed_threshold = config.sprint_max_speed * 0.80;
    let fast_enough = overcharged
        || body.speed() >= speed_threshold
        || matches!(body.state, MovementState::LoopLocked { .. });

    if !fast_enough {
        spawner.timer = 0.0;
        return;
    }

    spawner.timer -= dt;
    if spawner.timer > 0.0 {
        return;
    }
    spawner.timer = if overcharged && body.speed() < speed_threshold {
        AFTERIMAGE_INTERVAL_SECS * 1.45
    } else {
        AFTERIMAGE_INTERVAL_SECS
    };
    spawner.alternate = !spawner.alternate;

    let (_, rot, trans) = global_tf.to_scale_rotation_translation();
    let (_, _, rot_z) = rot.to_euler(EulerRot::XYZ);
    let (sin_r, cos_r) = rot_z.sin_cos();

    let tint = if overcharged {
        if spawner.alternate {
            Vec4::new(4.4, 1.45, 0.38, 0.66) // blazing Rift Overcharge crimson-gold ghost
        } else {
            Vec4::new(0.42, 3.6, 4.6, 0.60) // hyper-charged Rift cyan ghost
        }
    } else if campaign.active_diamond == AspectDiamond::Core {
        if spawner.alternate {
            Vec4::new(3.8, 1.15, 0.42, 0.62) // blazing crimson-gold Core Diamond ghost
        } else {
            Vec4::new(4.2, 2.8, 0.72, 0.56) // sovereign gold ghost
        }
    } else if campaign.active_diamond == AspectDiamond::Volt {
        if spawner.alternate {
            Vec4::new(2.2, 0.85, 3.8, 0.62) // electric-violet Volt ghost
        } else {
            Vec4::new(3.6, 3.0, 4.2, 0.54) // white-hot lightning core ghost
        }
    } else if spawner.alternate {
        Vec4::new(0.25, 2.2, 3.6, 0.56) // electric cyan ghost
    } else {
        Vec4::new(3.4, 1.5, 0.25, 0.50) // molten amber ghost
    };

    let uniform = SpriteLitUniform {
        atlas_rect: animator.current_uv_rect(),
        ambient: Vec4::new(1.0, 1.0, 1.0, 1.0),
        transform_params: Vec4::new(
            if animator.flip_x { -1.0 } else { 1.0 },
            cos_r,
            sin_r,
            0.0,
        ),
        fx_params: Vec4::new(2.2, 0.0, 0.0, 0.0),
        tint,
        ..default()
    };

    let mat_handle = sprite_materials.add(SpriteLitMaterial {
        data: uniform,
        diffuse: cache.diffuse.clone(),
        normal: cache.normal.clone(),
        emission: cache.emission.clone(),
    });

    let ghost_scale_y = if body.is_gravity_inverted() { -1.0 } else { 1.0 };
    commands.spawn((
        Name::new("SonicAfterimage"),
        AfterimageGhost {
            remaining: 0.22,
            max_lifetime: 0.22,
            base_alpha: tint.w,
        },
        Mesh2d(cache.mesh.clone()),
        MeshMaterial2d(mat_handle),
        Transform::from_xyz(trans.x.round(), trans.y.round(), 1.2)
            .with_rotation(Quat::from_rotation_z(rot_z))
            .with_scale(Vec3::new(1.0, ghost_scale_y, 1.0)),
        RenderLayers::layer(WORLD_RENDER_LAYER),
    ));
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_buster_charge_aura(
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    overdrive: Res<OverdriveResonance>,
    players: Query<&BusterState, With<Player>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut auras: Query<(
        &mut BusterChargeAura,
        &MeshMaterial2d<VfxEnergyMaterial>,
        &mut Transform,
        &mut PointLight2d,
    )>,
    mut tracking_glows: Query<&mut Sprite, With<HeroTrackingGlow>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 3.2).sin();
    let (gr, gg, gb) = if overdrive.active {
        (1.65, 1.28, 0.65) // Overdrive Resonance radiant golden-cyan tracking aura!
    } else {
        match campaign.active_diamond {
            AspectDiamond::Rift => (0.28, 0.95, 1.35),
            AspectDiamond::Forge => (1.45, 0.72, 0.22),
            AspectDiamond::Stasis => (0.38, 1.05, 1.50),
            AspectDiamond::Volt => (0.95, 0.42, 1.55),
            AspectDiamond::Core => (1.65, 0.55, 0.30),
        }
    };
    let glow_alpha = if overdrive.active {
        0.18 + 0.08 * pulse
    } else {
        0.09 + 0.04 * pulse
    };
    for mut glow in &mut tracking_glows {
        // Subtle, restrained tracking aura tinted to the active Aspect Diamond (or Overdrive Resonance!)
        glow.color = Color::linear_rgba(gr, gg, gb, glow_alpha);
        glow.custom_size = Some(Vec2::new(30.0 + 2.0 * pulse, 38.0 + 2.0 * pulse));
    }
    let Ok(buster) = players.single() else {
        return;
    };

    for (mut aura, mat_handle, mut tf, mut light) in &mut auras {
        aura.pulse += time.delta_secs() * 18.0;
        let ratio = buster.charge_ratio();
        let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) else {
            continue;
        };
        if buster.charge_secs < 0.18 {
            mat.data.params0.w = 0.0;
            light.intensity = 0.0;
        } else if buster.is_fully_charged() {
            let flick = 0.65 + 0.35 * aura.pulse.sin();
            let sz = 46.0 + 6.0 * flick;
            tf.scale = Vec3::new(sz, sz, 1.0);
            mat.data.params0.z = 1.0;
            mat.data.params0.w = 1.05;
            mat.data.color_a = Vec4::new(0.4 + 2.2 * flick, 3.2, 4.8, 0.88);
            mat.data.color_b = Vec4::new(5.2, 4.8, 2.4, 1.0);
            light.color = LinearRgba::new(0.25 + 0.55 * flick, 0.92, 1.0, 1.0);
            light.intensity = 2.4 + 0.8 * flick;
        } else {
            let flick = 0.5 + 0.5 * aura.pulse.sin();
            let sz = 32.0 + 14.0 * ratio;
            tf.scale = Vec3::new(sz, sz, 1.0);
            mat.data.params0.z = ratio;
            mat.data.params0.w = 0.85 * ratio;
            mat.data.color_a = Vec4::new(0.18, 2.5, 4.2, 0.82);
            mat.data.color_b = Vec4::new(3.8, 5.0, 5.6, 1.0);
            light.color = LinearRgba::new(0.18, 0.85, 1.0, 1.0);
            light.intensity = 1.3 * ratio * (0.7 + 0.3 * flick);
        }
    }
}

fn update_shield_bubble_visual(
    time: Res<Time>,
    players: Query<&ShieldState, With<Player>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut bubbles: Query<(&MeshMaterial2d<VfxEnergyMaterial>, &mut Transform), With<ShieldBubbleVisual>>,
) {
    let Ok(shield) = players.single() else {
        return;
    };
    let pulse = 0.90 + 0.10 * (time.elapsed_secs() * 18.0).sin();
    for (mat_handle, mut tf) in &mut bubbles {
        let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) else {
            continue;
        };
        if shield.active {
            let ratio = shield.health_ratio();
            let size = 30.0 + 26.0 * ratio;
            tf.scale = Vec3::new(size, size * 1.06, 1.0);
            mat.data.params0.z = ratio;
            mat.data.params0.w = 1.05 * pulse;
            if ratio > 0.55 {
                mat.data.color_a = Vec4::new(0.20, 2.4, 4.2, 0.90);
                mat.data.color_b = Vec4::new(3.8, 5.0, 5.6, 1.0);
            } else if ratio > 0.25 {
                mat.data.color_a = Vec4::new(3.6, 1.9, 0.25, 0.92);
                mat.data.color_b = Vec4::new(5.4, 4.4, 1.6, 1.0);
            } else {
                mat.data.color_a = Vec4::new(4.6, 0.42, 0.48, 0.96);
                mat.data.color_b = Vec4::new(5.6, 3.2, 2.4, 1.0);
            }
        } else {
            mat.data.params0.w = 0.0;
        }
    }
}

/// Animates Levy's orbiting electric stun halo and crackling head sparks during `Hitstun` / Shield Break.
#[allow(clippy::type_complexity)]
fn update_player_stun_fx(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut spark_timer: ResMut<StunSparkTimer>,
    players: Query<(&KinematicBody, Option<&Hitstun>), With<Player>>,
    mut halos: Query<&mut Visibility, With<PlayerStunHalo>>,
    mut stars: Query<(&PlayerStunStar, &mut Transform)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let Ok((body, hitstun)) = players.single() else {
        return;
    };
    let stunned = hitstun.is_some_and(Hitstun::is_active);
    let t = time.elapsed_secs();

    for mut vis in &mut halos {
        *vis = if stunned {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    if !stunned {
        spark_timer.0 = 0.0;
        return;
    }

    for (star, mut tf) in &mut stars {
        let a = t * 9.5 + star.0;
        tf.translation.x = (a.cos() * 14.0).round();
        tf.translation.y = (a.sin() * 4.5).round();
        tf.rotation = Quat::from_rotation_z(a * 1.8);
    }

    spark_timer.0 -= time.delta_secs();
    if spark_timer.0 <= 0.0 {
        spark_timer.0 = 0.055;
        let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
        let head = body.position + Vec2::new(0.0, 20.0);
        for i in 0..3 {
            let a = t * 17.0 + i as f32 * 2.1;
            let dir = Vec2::new(a.cos(), a.sin());
            commands.spawn((
                HitSpark {
                    velocity: dir * (78.0 + (i as f32) * 24.0) + Vec2::new(0.0, 22.0),
                    lifetime: 0.14,
                    max_lifetime: 0.14,
                },
                Sprite {
                    color: if i % 2 == 0 {
                        Color::linear_rgb(5.5, 4.6, 0.55)
                    } else {
                        Color::linear_rgb(5.2, 5.2, 4.2)
                    },
                    custom_size: Some(Vec2::new(6.0, 2.0)),
                    ..default()
                },
                Transform::from_xyz(head.x + dir.x * 8.0, head.y + dir.y * 5.0, 8.7)
                    .with_rotation(Quat::from_rotation_z(a)),
                world_layer.clone(),
            ));
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_respawn_angel_platform_and_p1_marker(
    time: Res<Time>,
    players: Query<&PlayerRespawnState, With<Player>>,
    mut markers: Query<&mut Transform, (With<PlayerP1Marker>, Without<RespawnAngelPlatformVisual>)>,
    mut platforms: Query<
        (&mut Transform, &mut Visibility),
        (With<RespawnAngelPlatformVisual>, Without<PlayerP1Marker>),
    >,
) {
    let bob = (time.elapsed_secs() * 5.2).sin() * 2.0;
    for mut m_tf in &mut markers {
        m_tf.translation.y = (46.0 + bob).round();
    }

    let Ok(respawn) = players.single() else {
        return;
    };
    for (mut p_tf, mut vis) in &mut platforms {
        if respawn.active {
            *vis = Visibility::Visible;
            p_tf.translation.x = respawn.platform_pos.x.round();
            p_tf.translation.y = respawn.platform_pos.y.round();
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Emits thick billowing white/gold Smash Bros. launch smoke trails behind high-speed fighters in `Hitstun`.
#[allow(clippy::type_complexity)]
fn spawn_knockback_smoke_trails(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    vfx: Res<VfxArtAssets>,
    mut timer: ResMut<SmokeTrailTimer>,
    launched: Query<
        (&KinematicBody, &DamagePercent, Option<&LaunchTumble>),
        (With<Hitstun>, Without<Hitstop>),
    >,
) {
    if *state.get() != AppState::Playing {
        return;
    }
    timer.0 -= time.delta_secs();
    if timer.0 > 0.0 {
        return;
    }
    timer.0 = 0.022;

    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (body, percent, tumble) in &launched {
        let spd = body.velocity.length();
        if spd < 195.0 {
            continue;
        }
        let high_pct = percent.0 >= 75.0 || tumble.is_some() || spd >= 320.0;
        let back_dir = -body.velocity.normalize_or(Vec2::X);
        let perp = Vec2::new(-back_dir.y, back_dir.x);
        let puffs = if high_pct { 2 } else { 1 };
        for i in 0..puffs {
            let is_gold_core = high_pct && i == 1;
            let puff_color = if is_gold_core {
                Color::linear_rgba(4.4, 2.5, 0.72, 0.90)
            } else if high_pct {
                Color::srgba(0.98, 0.96, 0.92, 0.92)
            } else {
                Color::srgba(0.86, 0.92, 0.98, 0.76)
            };
            let puff_size = if is_gold_core {
                Vec2::new(14.0, 14.0)
            } else if high_pct {
                Vec2::new(19.0, 19.0)
            } else {
                Vec2::new(12.0, 12.0)
            };
            let lateral = if i == 0 { 0.0 } else { 4.0 * ((time.elapsed_secs() * 37.0).sin()) };
            let spawn_pos = body.position + back_dir * (i as f32 * 7.0) + perp * lateral;
            let sp = if let Some(ref img) = vfx.smoke_puff {
                Sprite {
                    image: img.clone(),
                    color: puff_color,
                    custom_size: Some(puff_size),
                    ..default()
                }
            } else {
                Sprite {
                    color: puff_color,
                    custom_size: Some(puff_size * 0.65),
                    ..default()
                }
            };
            commands.spawn((
                HitSpark {
                    velocity: back_dir * (38.0 + i as f32 * 18.0) + Vec2::new(0.0, 20.0),
                    lifetime: if high_pct { 0.36 } else { 0.28 },
                    max_lifetime: if high_pct { 0.36 } else { 0.28 },
                },
                sp,
                Transform::from_xyz(
                    spawn_pos.x.round(),
                    spawn_pos.y.round(),
                    if is_gold_core { 5.9 } else { 5.7 },
                ),
                world_layer.clone(),
            ));
        }
    }
}

/// Spawns sculpted pixel-art dust clouds, speed streaks, rev sparks, and shield/dodge starbursts.
fn spawn_movement_particles(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    vfx: Res<VfxArtAssets>,
    mut move_events: MessageReader<MovementEvent>,
    mut shake: ResMut<CameraShake>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let is_alpine = campaign.active_stage.art_stage() == StageId::Stage2Cryo;

    for ev in move_events.read() {
        match ev.kind {
            MovementFxKind::Jump | MovementFxKind::Land => {
                let count = if ev.kind == MovementFxKind::Land {
                    if is_alpine { 8 } else { 6 }
                } else if is_alpine {
                    7
                } else {
                    5
                };
                for i in 0..count {
                    let frac = (i as f32 / (count - 1).max(1) as f32) * 2.0 - 1.0;
                    let vel = Vec2::new(
                        frac * if is_alpine { 105.0 } else { 92.0 },
                        24.0 + (1.0 - frac.abs()) * if is_alpine { 46.0 } else { 38.0 },
                    );
                    let puff_col = if is_alpine {
                        Color::srgba(0.96, 0.99, 1.0, 0.92)
                    } else {
                        Color::srgba(0.80, 0.88, 0.96, 0.74)
                    };
                    let sp = if let Some(ref img) = vfx.smoke_puff {
                        Sprite {
                            image: img.clone(),
                            color: puff_col,
                            custom_size: Some(Vec2::new(if is_alpine { 10.0 } else { 9.0 }, if is_alpine { 10.0 } else { 9.0 })),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: puff_col,
                            custom_size: Some(Vec2::new(4.0, 4.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: vel,
                            lifetime: if is_alpine { 0.28 } else { 0.22 },
                            max_lifetime: if is_alpine { 0.28 } else { 0.22 },
                        },
                        sp,
                        Transform::from_xyz(ev.pos.x + frac * 6.0, ev.pos.y + 3.0, 6.2),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::WallJump => {
                let base_angle = ev.dir.y.atan2(ev.dir.x);
                for i in 0..6 {
                    let spread = ((i as f32 / 5.0) - 0.5) * 1.3;
                    let a = base_angle + spread;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (110.0 + (i % 3) as f32 * 35.0),
                            lifetime: 0.22,
                            max_lifetime: 0.22,
                        },
                        Sprite {
                            color: Color::linear_rgb(3.6, 1.8, 0.4),
                            custom_size: Some(Vec2::new(4.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 6.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::MagRail | MovementFxKind::VoltBlink => {
                shake.add_impulse(0.22, ev.dir);
                for i in 0..12 {
                    let spread = ((i as f32 / 11.0) - 0.5) * 1.1;
                    let back = (-ev.dir).y.atan2((-ev.dir).x) + spread;
                    let color = if i % 2 == 0 {
                        Color::linear_rgb(3.6, 1.2, 5.8)
                    } else {
                        Color::linear_rgb(5.4, 4.8, 6.0)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(back.cos(), back.sin())
                                * (210.0 + (i % 3) as f32 * 65.0),
                            lifetime: 0.22,
                            max_lifetime: 0.22,
                        },
                        Sprite {
                            color,
                            custom_size: Some(Vec2::new(9.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 6.8)
                            .with_rotation(Quat::from_rotation_z(back)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::BoostPad | MovementFxKind::SpinDashRelease => {
                shake.add_impulse(0.26, ev.dir);
                for i in 0..10 {
                    let spread = ((i as f32 / 9.0) - 0.5) * 0.9;
                    let back = (-ev.dir).y.atan2((-ev.dir).x) + spread;
                    let color = if i % 2 == 0 {
                        Color::linear_rgb(0.3, 3.8, 5.0)
                    } else {
                        Color::linear_rgb(4.6, 2.2, 0.35)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(back.cos(), back.sin()) * (190.0 + (i % 3) as f32 * 55.0),
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        Sprite {
                            color,
                            custom_size: Some(Vec2::new(8.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 6.6)
                            .with_rotation(Quat::from_rotation_z(back)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::JumpPad => {
                shake.add_impulse(0.24, Vec2::Y);
                for i in 0..10 {
                    let spread = ((i as f32 / 9.0) - 0.5) * 1.1;
                    let a = std::f32::consts::FRAC_PI_2 + spread;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (170.0 + (i % 3) as f32 * 45.0),
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(5.0, 3.4, 0.5)
                            } else {
                                Color::linear_rgb(0.35, 4.0, 5.2)
                            },
                            custom_size: Some(Vec2::new(7.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 6.8)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::Checkpoint => {
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos() * 110.0, 55.0 + a.sin() * 110.0),
                            lifetime: 0.34,
                            max_lifetime: 0.34,
                        },
                        Sprite {
                            color: Color::linear_rgb(0.35, 4.4, 5.5),
                            custom_size: Some(Vec2::new(5.0, 5.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.2),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::CollectCore => {
                for i in 0..6 {
                    let a = (i as f32 / 6.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 95.0,
                            lifetime: 0.20,
                            max_lifetime: 0.20,
                        },
                        Sprite {
                            color: Color::linear_rgb(0.45, 4.2, 5.4),
                            custom_size: Some(Vec2::new(4.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.0),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::CollectRelic | MovementFxKind::CollectHeal => {
                let is_heal = ev.kind == MovementFxKind::CollectHeal;
                for i in 0..14 {
                    let a = (i as f32 / 14.0) * std::f32::consts::TAU;
                    let col = if is_heal {
                        Color::linear_rgb(0.4, 4.8, 2.2)
                    } else {
                        Color::linear_rgb(5.4, 4.2, 0.75)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (140.0 + (i % 3) as f32 * 45.0),
                            lifetime: 0.36,
                            max_lifetime: 0.36,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(6.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::WallBreak => {
                shake.add_impulse(0.65, Vec2::X);
                for i in 0..16 {
                    let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                    let spd = 120.0 + (i % 4) as f32 * 65.0;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos() * spd, a.sin() * spd + 65.0),
                            lifetime: 0.38,
                            max_lifetime: 0.38,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(5.2, 2.2, 0.35)
                            } else {
                                Color::srgb(0.42, 0.36, 0.32)
                            },
                            custom_size: Some(Vec2::new(6.0, 6.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.6),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::SpinDashRev => {
                for i in 0..4 {
                    let back_x = ev.dir.x.signum();
                    let vel = Vec2::new(
                        back_x * (120.0 + i as f32 * 32.0),
                        35.0 + (i % 2) as f32 * 48.0,
                    );
                    commands.spawn((
                        HitSpark {
                            velocity: vel,
                            lifetime: 0.16,
                            max_lifetime: 0.16,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(0.35, 3.6, 5.0)
                            } else {
                                Color::linear_rgb(4.8, 2.6, 0.4)
                            },
                            custom_size: Some(Vec2::new(5.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 3.0, 6.5),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::ShieldBlock => {
                shake.add_impulse(0.22, ev.dir);
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 160.0,
                            lifetime: 0.18,
                            max_lifetime: 0.18,
                        },
                        Sprite {
                            color: Color::linear_rgb(0.4, 3.8, 5.2),
                            custom_size: Some(Vec2::new(4.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.2),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::AirDodge | MovementFxKind::RollDodge | MovementFxKind::SpotDodge => {
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 105.0,
                            lifetime: 0.22,
                            max_lifetime: 0.22,
                        },
                        Sprite {
                            color: Color::linear_rgba(0.35, 3.2, 5.0, 0.85),
                            custom_size: Some(Vec2::new(4.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 6.5),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::FastFall => {
                // Iconic Smash Bros. white-cyan sparkle star flash on Fast-Fall!
                for i in 0..6 {
                    let a = (i as f32 / 6.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 85.0,
                            lifetime: 0.14,
                            max_lifetime: 0.14,
                        },
                        Sprite {
                            color: Color::linear_rgb(4.6, 5.0, 5.4),
                            custom_size: Some(Vec2::new(6.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 8.0, 7.0)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::Taunt => {
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos() * 90.0, 45.0 + a.sin().abs() * 80.0),
                            lifetime: 0.30,
                            max_lifetime: 0.30,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(0.4, 4.2, 5.4)
                            } else {
                                Color::linear_rgb(5.2, 3.8, 0.6)
                            },
                            custom_size: Some(Vec2::new(4.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 10.0, 7.2),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::DiamondSwitch => {
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 135.0,
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(5.2, 3.2, 0.65)
                            } else {
                                Color::linear_rgb(0.45, 4.2, 5.6)
                            },
                            custom_size: Some(Vec2::new(5.0, 5.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 8.0, 7.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::EraShift => {
                // Crisp temporal reality-snap ring of alternating crimson-gold (2085) & amber-cyan (1700s) shards!
                shake.add_impulse(0.24, Vec2::Y);
                for i in 0..14 {
                    let a = (i as f32 / 14.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(5.4, 2.1, 0.55)
                    } else {
                        Color::linear_rgb(0.45, 4.4, 5.4)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (155.0 + (i % 3) as f32 * 40.0),
                            lifetime: 0.26,
                            max_lifetime: 0.26,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(7.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.8)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::GravityFlip => {
                // Vertical crimson-gold gravimetric inversion burst!
                shake.add_impulse(0.32, ev.dir);
                for i in 0..12 {
                    let spread = ((i as f32 / 11.0) - 0.5) * 1.4;
                    let base = ev.dir.y.atan2(ev.dir.x);
                    let a = base + spread;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (165.0 + (i % 3) as f32 * 45.0),
                            lifetime: 0.26,
                            max_lifetime: 0.26,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                Color::linear_rgb(5.6, 1.4, 0.45)
                            } else {
                                Color::linear_rgb(5.8, 4.4, 1.4)
                            },
                            custom_size: Some(Vec2::new(8.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.6)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::SingularityPulse => {
                // THE ARCHITECT casting a hazard singularity: violet / crimson danger sparks.
                for i in 0..10 {
                    let a = (i as f32 / 10.0) * std::f32::consts::TAU;
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 130.0,
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        Sprite {
                            color: palette::linear_color(palette::hazard::PULSE_SPARKS[i % 2]),
                            custom_size: Some(Vec2::new(5.0, 5.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.5),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::SnowmobileMount | MovementFxKind::SnowmobileDismount => {
                shake.add_impulse(0.26, Vec2::Y);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::srgba(0.96, 0.99, 1.0, 0.95)
                    } else {
                        Color::linear_rgb(0.45, 4.0, 5.6)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos() * 135.0, a.sin() * 115.0 + 45.0),
                            lifetime: 0.30,
                            max_lifetime: 0.30,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(6.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::SnowmobileBoost => {
                shake.add_impulse(0.30, Vec2::X);
                for i in 0..14 {
                    let spread = ((i as f32 / 13.0) - 0.5) * 0.85;
                    let back = std::f32::consts::PI + spread;
                    let col = match i % 3 {
                        0 => Color::linear_rgb(5.4, 2.6, 0.45),
                        1 => Color::linear_rgb(0.42, 4.2, 5.8),
                        _ => Color::srgba(0.96, 0.99, 1.0, 0.95),
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(back.cos(), back.sin())
                                * (220.0 + (i % 3) as f32 * 70.0),
                            lifetime: 0.26,
                            max_lifetime: 0.26,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(9.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 7.3)
                            .with_rotation(Quat::from_rotation_z(back)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::WallBounce => {
                // Crisp Smash Wall-Bounce impact flash, shockwave ring segments & spark spray!
                shake.add_impulse(0.58, ev.dir);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(5.6, 4.4, 1.5)
                    } else {
                        Color::linear_rgb(4.6, 2.2, 0.65)
                    };
                    let vel = (Vec2::new(a.cos(), a.sin()) * 165.0) + ev.dir * 90.0;
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(11.0, 11.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(8.0, 3.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: vel,
                            lifetime: 0.26,
                            max_lifetime: 0.26,
                        },
                        sp,
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 8.2)
                            .with_rotation(Quat::from_rotation_z(vel.y.atan2(vel.x))),
                        world_layer.clone(),
                    ));
                }
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    commands.spawn((
                        ShockwaveRingSeg {
                            center: ev.pos,
                            angle: a,
                            max_radius: 44.0,
                            lifetime: 0.22,
                            max_lifetime: 0.22,
                        },
                        Sprite {
                            color: Color::linear_rgb(5.5, 4.5, 1.8),
                            custom_size: Some(Vec2::new(8.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 8.1)
                            .with_rotation(Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::LightningStrike => {
                // Stage 3 live platform lightning impact burst + electric ground scorch shockwave!
                shake.add_impulse(0.46, Vec2::NEG_Y);
                for i in 0..16 {
                    let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(5.4, 4.8, 6.2)
                    } else {
                        Color::linear_rgb(3.4, 1.4, 6.0)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(
                                a.cos() * (145.0 + (i % 4) as f32 * 45.0),
                                a.sin().abs() * 195.0 + 45.0,
                            ),
                            lifetime: 0.26,
                            max_lifetime: 0.26,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(8.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 4.0, 8.3)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
                for i in 0..10 {
                    let a = (i as f32 / 10.0) * std::f32::consts::TAU;
                    commands.spawn((
                        ShockwaveRingSeg {
                            center: ev.pos + Vec2::new(0.0, 4.0),
                            angle: a,
                            max_radius: 42.0,
                            lifetime: 0.20,
                            max_lifetime: 0.20,
                        },
                        Sprite {
                            color: Color::linear_rgb(4.4, 2.6, 6.2),
                            custom_size: Some(Vec2::new(8.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y + 4.0, 8.2)
                            .with_rotation(Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2)),
                        world_layer.clone(),
                    ));
                }
            }
            MovementFxKind::RiftEnter | MovementFxKind::RiftExit => {
                rift_gates::spawn_rift_burst(&mut commands, ev, &vfx, &mut shake);
            }
            MovementFxKind::SingularityOvercharge => {
                // Stage 4 hazard Singularity Orb struck: magenta / violet & Rift cyan OVERCHARGE surge
                // (hazard palette, so it never reads as Levy's own orange Singularity Nova).
                shake.add_impulse(0.36, Vec2::Y);
                for i in 0..18 {
                    let a = (i as f32 / 18.0) * std::f32::consts::TAU;
                    let col = match i % 3 {
                        0 => palette::linear_color(palette::hazard::RIM),
                        1 => palette::linear_color(palette::hazard::PULSE_SPARKS[1]),
                        _ => Color::linear_rgb(0.45, 4.6, 5.8),
                    };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(11.0, 11.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(7.0, 3.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin())
                                * (165.0 + (i % 4) as f32 * 48.0),
                            lifetime: 0.34,
                            max_lifetime: 0.34,
                        },
                        sp,
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 8.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
                for i in 0..14 {
                    let a = (i as f32 / 14.0) * std::f32::consts::TAU;
                    commands.spawn((
                        ShockwaveRingSeg {
                            center: ev.pos,
                            angle: a,
                            max_radius: 68.0,
                            lifetime: 0.28,
                            max_lifetime: 0.28,
                        },
                        Sprite {
                            color: if i % 2 == 0 {
                                palette::linear_color(palette::hazard::RIM)
                            } else {
                                Color::linear_rgb(0.45, 4.4, 5.6)
                            },
                            custom_size: Some(Vec2::new(10.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(ev.pos.x, ev.pos.y, 8.3)
                            .with_rotation(Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2)),
                        world_layer.clone(),
                    ));
                }
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn drive_enemy_fighter_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    enemies: Query<(
        &EnemyFighter,
        &KinematicBody,
        Option<&BossState>,
        Option<&Hitstop>,
        Option<&Hitstun>,
        Option<&LaunchTumble>,
        Option<&Invulnerable>,
    )>,
    mut visuals: Query<(
        &mut EnemySpriteVisual,
        &mut SpriteSheetAnimator,
        &mut Transform,
        &MeshMaterial2d<SpriteLitMaterial>,
    )>,
    mut materials: ResMut<Assets<SpriteLitMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();

    for (mut vis, mut animator, mut tf, mat_handle) in &mut visuals {
        let Ok((fighter, body, boss, hitstop, hitstun, tumble, invuln)) = enemies.get(vis.owner) else {
            continue;
        };

        let in_hitstop = hitstop.is_some_and(Hitstop::is_active);
        let in_hitstun = hitstun.is_some_and(Hitstun::is_active);
        let telegraph = fighter.is_telegraphing();
        let grounded = body.state == MovementState::Grounded;
        let g_sign = if body.is_gravity_inverted() { -1.0 } else { 1.0 };
        let base_y = vis.base_y;

        // Landing impact squash-and-stretch impulse!
        if grounded && !vis.was_grounded {
            vis.squash = Vec2::new(1.18, 0.82);
        } else if !grounded && vis.was_grounded && body.velocity.y * g_sign > 120.0 {
            vis.squash = Vec2::new(0.86, 1.16);
        }
        vis.was_grounded = grounded;

        // Target procedural squash & directional body lean so enemies feel weighty, aggressive, and alive!
        let (target_squash, target_lean) = if in_hitstun {
            let tumble_tilt = (-body.velocity.x * 0.0008).clamp(-0.32, 0.32);
            (Vec2::new(0.92, 1.08), tumble_tilt)
        } else if telegraph {
            // Pull-back anticipation crouch & slight tremble before striking!
            let vib = (time.elapsed_secs() * 52.0).sin() * 0.03;
            (Vec2::new(1.08, 0.90), -body.facing * 0.14 + vib)
        } else if matches!(fighter.state, EnemyAiState::Attacking { .. }) {
            // Forward attack lunge stretch!
            (Vec2::new(1.08, 0.94), body.facing * 0.13)
        } else if !grounded {
            let stretch = (body.velocity.y.abs() * 0.00028).clamp(0.0, 0.10);
            (Vec2::new(1.0 - stretch * 0.7, 1.0 + stretch), body.facing * 0.06)
        } else if body.speed() > 25.0 {
            // Forward running lean into pursuit/patrol!
            (Vec2::ONE, body.facing * 0.08)
        } else {
            (Vec2::ONE, 0.0)
        };

        let blend = (dt * 16.0).min(1.0);
        vis.squash = vis.squash.lerp(target_squash, blend);
        vis.lean_rad += (target_lean - vis.lean_rad) * blend;

        if in_hitstop {
            vis.jitter_phase += dt * 115.0;
            tf.translation.x = (vis.jitter_phase.sin() * 3.0).round();
            tf.translation.y = base_y * g_sign + ((vis.jitter_phase * 1.6).cos() * 2.0).round();
            tf.scale = Vec3::new(vis.squash.x, vis.squash.y * g_sign, 1.0);
        } else if let Some(lt) = tumble {
            // High-% Smash Launch Tumble: dramatic spinning flight!
            tf.translation.x = 0.0;
            tf.translation.y = base_y * g_sign;
            tf.scale = Vec3::new(0.94, 1.06 * g_sign, 1.0);
            tf.rotation = Quat::from_rotation_z(lt.angle);
        } else {
            // Anchor squash cleanly at exact boot-sole pivot (upright floor OR inverted ceiling!)
            let foot_comp = (vis.squash.y - 1.0) * vis.foot_dist;
            tf.translation.x = 0.0;
            tf.translation.y = (base_y + foot_comp) * g_sign;
            tf.scale = Vec3::new(vis.squash.x, vis.squash.y * g_sign, 1.0);
            tf.rotation = Quat::from_rotation_z(vis.lean_rad * g_sign);
        }

        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            let phase = boss.map_or(1, |b| b.phase);
            let phase2 = phase >= 2;
            // Preserve crisp true-color 2085 baked textures!
            let base_enemy_tint = match fighter.archetype {
                EnemyArchetype::FoundryBoss if phase2 => {
                    let rage = 0.5 + 0.5 * (time.elapsed_secs() * 14.0).sin();
                    Vec4::new(1.38 + rage * 0.45, 1.06 + rage * 0.18, 0.88, 1.0)
                }
                EnemyArchetype::CryoBoss if phase2 => {
                    let rage = 0.5 + 0.5 * (time.elapsed_secs() * 14.0).sin();
                    Vec4::new(0.82 + rage * 0.20, 1.18 + rage * 0.32, 1.42 + rage * 0.42, 1.0)
                }
                EnemyArchetype::VoltBoss if phase2 => {
                    let rage = 0.5 + 0.5 * (time.elapsed_secs() * 18.0).sin();
                    Vec4::new(1.18 + rage * 0.36, 0.90 + rage * 0.16, 1.48 + rage * 0.45, 1.0)
                }
                EnemyArchetype::ArchitectBoss if phase >= 3 => {
                    let rage = 0.5 + 0.5 * (time.elapsed_secs() * 22.0).sin();
                    Vec4::new(1.55 + rage * 0.65, 1.10 + rage * 0.35, 0.85 + rage * 0.25, 1.0)
                }
                EnemyArchetype::ArchitectBoss if phase >= 2 => {
                    let rage = 0.5 + 0.5 * (time.elapsed_secs() * 14.0).sin();
                    Vec4::new(1.30 + rage * 0.35, 1.02 + rage * 0.20, 0.90, 1.0)
                }
                _ => Vec4::new(0.86, 0.86, 0.90, 1.0),
            };
            let breakout_active = boss.is_some_and(|b| b.breakout_flash_timer > 0.0);
            mat.data.fx_params.y = if in_hitstop {
                1.0
            } else if breakout_active {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 44.0).sin();
                0.55 + pulse * 0.45
            } else if in_hitstun {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 30.0).sin();
                0.20 + pulse * 0.24
            } else {
                0.0
            };
            mat.data.tint = if breakout_active {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 44.0).sin();
                Vec4::new(2.75 + pulse * 0.95, 2.40 + pulse * 0.85, 1.35 + pulse * 0.95, 1.0)
            } else if in_hitstun {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 30.0).sin();
                Vec4::new(2.0 + pulse * 0.8, 1.7 + pulse * 0.7, 0.65 + pulse * 0.6, 1.0)
            } else if telegraph {
                let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 30.0).sin();
                match fighter.archetype {
                    EnemyArchetype::ArcaneZoner => Vec4::new(1.45 + pulse * 0.55, 1.05, 1.75 + pulse * 0.65, 1.0),
                    EnemyArchetype::ShadowAssassin => Vec4::new(1.70 + pulse * 0.55, 0.95, 1.45 + pulse * 0.45, 1.0),
                    EnemyArchetype::FoundryBoss => Vec4::new(1.90 + pulse * 0.75, 1.25 + pulse * 0.35, 0.72, 1.0),
                    EnemyArchetype::CryoBoss => Vec4::new(0.75 + pulse * 0.35, 1.50 + pulse * 0.55, 1.95 + pulse * 0.65, 1.0),
                    EnemyArchetype::VoltBoss => Vec4::new(1.55 + pulse * 0.65, 0.95 + pulse * 0.30, 2.05 + pulse * 0.70, 1.0),
                    EnemyArchetype::ArchitectBoss => Vec4::new(2.05 + pulse * 0.80, 1.30 + pulse * 0.45, 0.62, 1.0),
                    _ => Vec4::new(1.75 + pulse * 0.60, 1.18 + pulse * 0.28, 0.78, 1.0),
                }
            } else if invuln.is_some_and(Invulnerable::is_active) {
                let blink = if ((time.elapsed_secs() * 22.0) as u32).is_multiple_of(2) {
                    0.45
                } else {
                    1.0
                };
                Vec4::new(base_enemy_tint.x, base_enemy_tint.y, base_enemy_tint.z, blink)
            } else {
                base_enemy_tint
            };
        }

        if in_hitstop {
            continue;
        }

        animator.flip_x = body.facing < 0.0;
        let state_tag: u8 = if in_hitstun {
            3
        } else {
            match fighter.state {
                EnemyAiState::Attacking { .. } => 2,
                EnemyAiState::Telegraph { .. } => 1,
                _ if !grounded => 4,
                _ => 0,
            }
        };
        let state_changed = state_tag != vis.last_state_tag
            || (state_tag == 2 && fighter.attack_variant != vis.last_variant);
        vis.last_state_tag = state_tag;
        vis.last_variant = fighter.attack_variant;

        if in_hitstun {
            if state_changed {
                animator.play_restart("hitstun");
            } else {
                animator.play("hitstun");
            }
        } else {
            match fighter.state {
                EnemyAiState::Attacking { .. } => {
                    let clip = if fighter.archetype.is_boss() {
                        match fighter.attack_variant {
                            0 => "f_smash",
                            1 => "down_special",
                            2 => "neutral_special",
                            6 => "sword_spin",
                            7 => "up_tilt",
                            _ => "side_special",
                        }
                    } else {
                        match fighter.attack_variant {
                            1 => "down_special",    // Slag Enforcer seismic stomp
                            2 => "neutral_special", // Arc Weaver plasma orb cast
                            3 => "side_special",    // Phantom Interceptor dash-through blitz
                            4 => "jab_2",           // Strider Drone 2nd rising cross-slash
                            5 | 8 => "dodge_back",  // Strider evade / Phantom smoke backflip
                            6 => "sword_spin",      // Slag Enforcer 360° whirlwind hammer spin
                            7 => "up_tilt",         // Arc Weaver Arcane Pillar cast
                            _ => {
                                if fighter.archetype == EnemyArchetype::HeavyBrawler {
                                    "f_smash"
                                } else if fighter.archetype == EnemyArchetype::ShadowAssassin {
                                    "jab_2"
                                } else {
                                    "jab"
                                }
                            }
                        }
                    };
                    if state_changed {
                        animator.play_restart(clip);
                    } else {
                        animator.play(clip);
                    }
                }
                EnemyAiState::Telegraph { .. } => {
                    if state_changed {
                        animator.play_restart("telegraph");
                    } else {
                        animator.play("telegraph");
                    }
                }
                _ if !grounded => {
                    if body.velocity.y > 20.0 {
                        animator.play("jump");
                    } else {
                        animator.play("fall");
                    }
                }
                EnemyAiState::Patrol | EnemyAiState::Chase if body.speed() > 10.0 => {
                    if body.speed() > 165.0 {
                        animator.play("sprint");
                    } else {
                        animator.play("run");
                    }
                }
                _ => animator.play("idle"),
            }
        }
        animator.tick(dt);
    }
}

fn update_enemy_health_bars(
    enemies: Query<&EnemyHealth>,
    mut bars: Query<(&EnemyHealthBarFill, &mut Sprite, &mut Transform)>,
) {
    for (bar, mut sprite, mut tf) in &mut bars {
        let Ok(hp) = enemies.get(bar.owner) else {
            continue;
        };
        let ratio = hp.ratio();
        let w = (bar.max_width * ratio).max(0.0);
        sprite.custom_size = Some(Vec2::new(w, 3.0));
        tf.translation.x = -0.5 * (bar.max_width - w);
        sprite.color = if ratio > 0.55 {
            Color::srgb(0.95, 0.30, 0.32)
        } else if ratio > 0.25 {
            Color::srgb(1.0, 0.68, 0.20)
        } else {
            Color::linear_rgb(4.2, 1.4, 0.35)
        };
    }
}

/// Drives live visual feedback for Checkpoints, Collectibles, Breakable Walls, and GPU Plasma Hazard Beams!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_stage_feature_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    world_era: Res<WorldEra>,
    beacons: Query<&CheckpointBeacon>,
    beams: Query<(&TimedHazardBeam, Option<&PhaseEra>)>,
    walls: Query<&BreakableWall>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut beacon_vis: Query<
        (&CheckpointBeaconVisual, &mut Sprite, &mut PointLight2d),
        (Without<TimedBeamColumnVisual>, Without<BreakableWallCrackVisual>),
    >,
    mut beam_vis: Query<
        (
            &TimedBeamColumnVisual,
            &MeshMaterial2d<VfxEnergyMaterial>,
            &mut Transform,
            &mut PointLight2d,
        ),
        (Without<CheckpointBeaconVisual>, Without<BreakableWallCrackVisual>),
    >,
    mut wall_cracks: Query<
        (&BreakableWallCrackVisual, &mut Sprite),
        (Without<CheckpointBeaconVisual>, Without<TimedBeamColumnVisual>),
    >,
    mut collectibles: Query<(&CollectibleItem, &mut Transform), Without<TimedBeamColumnVisual>>,
    gate_beams: Query<(&CheckpointGateBeam, &MeshMaterial2d<VfxEnergyMaterial>)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    for (beam, mat) in &gate_beams {
        let activated = beacons.get(beam.owner).is_ok_and(|b| b.activated);
        let want = checkpoint_beam_color(activated);
        if vfx_materials.get(&mat.0).is_some_and(|m| m.data.color_a != want)
            && let Some(mut m) = vfx_materials.get_mut(&mat.0)
        {
            m.data.color_a = want;
        }
    }
    let t = time.elapsed_secs();
    let stage = campaign.active_stage.art_stage();
    let is_cryo = stage == StageId::Stage2Cryo;
    let is_spire = stage == StageId::Stage3OrbitalSpire;
    let is_aegis = stage == StageId::Stage4AegisPrime;

    // 1. Checkpoint Beacons: warm amber idle -> blazing pulsing electric cyan when activated!
    for (vis, mut sprite, mut light) in &mut beacon_vis {
        let Ok(beacon) = beacons.get(vis.owner) else {
            continue;
        };
        if beacon.activated {
            let pulse = 0.8 + 0.2 * (t * 8.0).sin();
            sprite.color = Color::linear_rgb(0.35 * pulse, 4.2 * pulse, 5.4 * pulse);
            light.color = LinearRgba::new(0.20, 0.92, 1.0, 1.0);
            light.intensity = 2.6 * pulse;
        } else {
            sprite.color = Color::linear_rgb(2.0, 0.95, 0.25);
            light.color = LinearRgba::new(1.0, 0.50, 0.16, 1.0);
            light.intensity = 1.2;
        }
    }

    // 2. Collectibles: silky floating bob & subtle sway
    for (item, mut tf) in &mut collectibles {
        let bob = (t * 4.2 + item.bob_phase).sin() * 3.5;
        tf.translation.x = item.pos.x.round();
        tf.translation.y = (item.pos.y + bob).round();
        if item.kind != CollectibleKind::HealCanister {
            tf.rotation = Quat::from_rotation_z((t * 2.2 + item.bob_phase).sin() * 0.16);
        }
    }

    // 3. Timed Hazard Beams: GPU plasma laser shader (Off -> Dashed Targeting Sightline -> Crackling Active Column!)
    let flash = 0.45 + 0.55 * (t * 34.0).sin();
    for (vis, mat_handle, mut tf, mut light) in &mut beam_vis {
        let Ok((beam, maybe_era)) = beams.get(vis.owner) else {
            continue;
        };
        let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) else {
            continue;
        };
        let era_solid = maybe_era
            .copied()
            .unwrap_or(PhaseEra::Both)
            .is_solid_in(world_era.active);
        if !era_solid {
            mat.data.params0.w = 0.16;
            mat.data.params1.z = 1.0;
            light.intensity = 0.0;
            continue;
        }
        match beam.phase() {
            HazardBeamPhase::Off => {
                mat.data.params0.w = 0.0;
                light.intensity = 0.0;
            }
            HazardBeamPhase::Telegraph => {
                tf.scale = Vec3::new((vis.size.x * 0.95).max(16.0), vis.size.y, 1.0);
                mat.data.params0.w = 1.05;
                mat.data.params1.z = 1.0; // Telegraph dashed sightline mode!
                if is_cryo {
                    mat.data.color_a = Vec4::new(0.85, 4.4, 6.0, 0.96);
                    mat.data.color_b = Vec4::new(5.6, 5.9, 6.0, 1.0);
                    light.color = LinearRgba::new(0.35, 0.92, 1.0, 1.0);
                } else if is_spire {
                    mat.data.color_a = Vec4::new(3.8, 1.4, 6.0, 0.96);
                    mat.data.color_b = Vec4::new(5.8, 5.2, 6.0, 1.0);
                    light.color = LinearRgba::new(0.76, 0.34, 1.0, 1.0);
                } else if is_aegis {
                    mat.data.color_a = Vec4::new(5.8, 2.2, 0.55, 0.96);
                    mat.data.color_b = Vec4::new(6.0, 5.0, 2.2, 1.0);
                    light.color = LinearRgba::new(1.0, 0.42, 0.22, 1.0);
                } else {
                    mat.data.color_a = Vec4::new(5.4, 3.2, 0.45, 0.92);
                    mat.data.color_b = Vec4::new(5.8, 5.2, 3.0, 1.0);
                    light.color = LinearRgba::new(1.0, 0.65, 0.18, 1.0);
                }
                light.intensity = 1.55 * flash;
            }
            HazardBeamPhase::Active => {
                let w = (vis.size.x * 1.85).max(30.0) * (0.94 + 0.10 * flash);
                tf.scale = Vec3::new(w, vis.size.y, 1.0);
                mat.data.params0.w = 1.38;
                mat.data.params1.z = 0.0; // Full roaring plasma / cryo / electric-violet / crimson-gold jet!
                if is_cryo {
                    mat.data.color_a = Vec4::new(0.55 + 0.45 * flash, 3.9, 6.0, 1.0);
                    mat.data.color_b = Vec4::new(5.8, 5.95, 6.0, 1.0);
                    light.color = LinearRgba::new(0.32, 0.94, 1.0, 1.0);
                } else if is_spire {
                    mat.data.color_a = Vec4::new(3.8 + 0.6 * flash, 1.2 + 0.4 * flash, 6.0, 1.0);
                    mat.data.color_b = Vec4::new(5.8, 5.4, 6.0, 1.0);
                    light.color = LinearRgba::new(0.76, 0.34, 1.0, 1.0);
                } else if is_aegis {
                    mat.data.color_a = Vec4::new(5.8, 1.45 + 0.4 * flash, 0.42, 1.0);
                    mat.data.color_b = Vec4::new(6.0, 5.2, 2.2, 1.0);
                    light.color = LinearRgba::new(1.0, 0.38, 0.22, 1.0);
                } else {
                    mat.data.color_a = Vec4::new(5.2, 1.15 + 0.4 * flash, 0.30, 0.98);
                    mat.data.color_b = Vec4::new(5.8, 5.0, 2.8, 1.0);
                    light.color = LinearRgba::new(1.0, 0.30, 0.15, 1.0);
                }
                light.intensity = 3.2;
            }
        }
    }

    // 4. Breakable Walls: fracture cracks glow hotter (Foundry), frostier (Cryo), electric-violet (Spire), or crimson-gold (Aegis)!
    let pulse = 0.7 + 0.3 * (t * 14.0).sin();
    for (vis, mut sprite) in &mut wall_cracks {
        let Ok(wall) = walls.get(vis.owner) else {
            continue;
        };
        let dmg = 1.0 - wall.hp_ratio();
        sprite.color = if is_cryo {
            Color::linear_rgb(
                (0.45 + dmg * 2.2) * pulse,
                (3.4 + dmg * 1.6) * pulse,
                (5.2 + dmg * 0.6) * pulse,
            )
        } else if is_spire {
            Color::linear_rgb(
                (3.6 + dmg * 1.6) * pulse,
                (1.4 + dmg * 2.0) * pulse,
                (5.6 + dmg * 0.4) * pulse,
            )
        } else if is_aegis {
            Color::linear_rgb(
                (5.2 + dmg * 0.8) * pulse,
                (1.6 + dmg * 2.2) * pulse,
                (0.45 + dmg * 1.1) * pulse,
            )
        } else {
            Color::linear_rgb(
                (4.4 + dmg * 1.4) * pulse,
                (1.6 + dmg * 2.2) * pulse,
                0.3 + dmg * 0.9,
            )
        };
    }
}

/// Animates Stage 3 [`WindZone`] organic curving air-stream ribbons, scrolling translucent mist
/// wisps, directional rain/spark streaks, feathered edge shimmer, and telegraph-only chevrons!
#[allow(clippy::type_complexity)]
fn update_wind_zone_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    wind_zones: Query<&WindZone>,
    mut streaks: Query<(&WindStreakVisual, &mut Transform, &mut Sprite)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();

    for (streak, mut tf, mut sprite) in &mut streaks {
        let Ok(wz) = wind_zones.get(streak.owner) else {
            continue;
        };
        let phase = wz.phase();
        let count = streak.count.max(1) as f32;
        let lane_frac = ((streak.index as f32 + 0.5) / count) - 0.5;
        let is_updraft = wz.direction.y.abs() >= wz.direction.x.abs();
        let base_angle = wz.direction.y.atan2(wz.direction.x);
        let dir_sign = if is_updraft {
            if wz.direction.y >= 0.0 { 1.0 } else { -1.0 }
        } else if wz.direction.x >= 0.0 {
            1.0
        } else {
            -1.0
        };

        match streak.kind {
            WindParticleKind::StreamRibbon => {
                let speed = match phase {
                    WindZonePhase::Active => 1.85 + (streak.index % 3) as f32 * 0.25,
                    WindZonePhase::Telegraph => 0.65,
                    WindZonePhase::Off => 0.15,
                };
                let progress = (t * speed + streak.phase_seed).fract();
                let span_pos = (progress - 0.5) * 1.92;
                let wave_phase = progress * std::f32::consts::TAU * 1.5 + streak.phase_seed * 3.0;
                let curl = wave_phase.sin() * 8.5;
                let slope_tilt = wave_phase.cos() * 0.18;
                if is_updraft {
                    tf.translation.x = (lane_frac * wz.half_extents.x * 1.65 + curl).round();
                    tf.translation.y = (span_pos * dir_sign * wz.half_extents.y).round();
                } else {
                    tf.translation.x = (span_pos * dir_sign * wz.half_extents.x).round();
                    tf.translation.y = (lane_frac * wz.half_extents.y * 1.65 + curl).round();
                }
                tf.rotation = Quat::from_rotation_z(base_angle + slope_tilt);
                let fade = (progress * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                sprite.color = match phase {
                    WindZonePhase::Active => {
                        if is_updraft {
                            Color::linear_rgba(0.95, 1.75, 2.25, 0.42 * fade)
                        } else {
                            Color::linear_rgba(1.25, 1.15, 2.25, 0.40 * fade)
                        }
                    }
                    WindZonePhase::Telegraph => {
                        let blink = 0.4 + 0.6 * (0.5 + 0.5 * (t * 22.0).sin());
                        Color::linear_rgba(1.9, 1.25, 3.0, 0.30 * blink * fade)
                    }
                    WindZonePhase::Off => Color::srgba(0.8, 0.9, 1.0, 0.0),
                };
            }
            WindParticleKind::MistWisp => {
                let speed = match phase {
                    WindZonePhase::Active => 0.95 + (streak.index % 2) as f32 * 0.22,
                    WindZonePhase::Telegraph => 0.45,
                    WindZonePhase::Off => 0.12,
                };
                let progress = (t * speed + streak.phase_seed).fract();
                let span_pos = (progress - 0.5) * 1.80;
                let drift = (t * 2.2 + streak.phase_seed * 4.0).sin() * 11.0;
                if is_updraft {
                    tf.translation.x = (lane_frac * wz.half_extents.x * 1.45 + drift).round();
                    tf.translation.y = (span_pos * dir_sign * wz.half_extents.y).round();
                } else {
                    tf.translation.x = (span_pos * dir_sign * wz.half_extents.x).round();
                    tf.translation.y = (lane_frac * wz.half_extents.y * 1.45 + drift).round();
                }
                let breath = 0.85 + 0.28 * (progress * std::f32::consts::PI).sin();
                tf.scale = Vec3::new(breath, breath, 1.0);
                let fade = (progress * std::f32::consts::PI).sin().powi(2).clamp(0.0, 1.0);
                sprite.color = match phase {
                    WindZonePhase::Active => {
                        if is_updraft {
                            Color::srgba(0.76, 0.91, 1.0, 0.18 * fade)
                        } else {
                            Color::srgba(0.82, 0.78, 0.98, 0.17 * fade)
                        }
                    }
                    WindZonePhase::Telegraph => Color::srgba(0.85, 0.72, 1.0, 0.13 * fade),
                    WindZonePhase::Off => Color::srgba(0.78, 0.88, 1.0, 0.03 * fade),
                };
            }
            WindParticleKind::RainSpark => {
                let speed = match phase {
                    WindZonePhase::Active => 3.05 + (streak.index % 3) as f32 * 0.45,
                    WindZonePhase::Telegraph => 1.1,
                    WindZonePhase::Off => 0.0,
                };
                let progress = (t * speed + streak.phase_seed).fract();
                let span_pos = (progress - 0.5) * 1.96;
                let jitter = ((streak.index as f32 * 2.3 + t * 5.0).sin()) * 4.0;
                if is_updraft {
                    tf.translation.x = (lane_frac * wz.half_extents.x * 1.78 + jitter).round();
                    tf.translation.y = (span_pos * dir_sign * wz.half_extents.y).round();
                } else {
                    tf.translation.x = (span_pos * dir_sign * wz.half_extents.x).round();
                    tf.translation.y = (lane_frac * wz.half_extents.y * 1.78 + jitter).round();
                }
                let fade = (progress * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                sprite.color = match phase {
                    WindZonePhase::Active => Color::linear_rgba(1.5, 2.2, 2.8, 0.50 * fade),
                    WindZonePhase::Telegraph => Color::linear_rgba(2.2, 1.5, 3.4, 0.28 * fade),
                    WindZonePhase::Off => Color::srgba(0.9, 0.96, 1.0, 0.0),
                };
            }
            WindParticleKind::EdgeShimmer => {
                // Soft feathered entry/exit mist plumes (idx 0,1 = entry margin; idx 2,3 = exit margin)
                let is_exit = streak.index >= 2;
                let side_frac = if streak.index % 2 == 0 { -0.45 } else { 0.45 };
                let end_sign = if is_exit { dir_sign } else { -dir_sign };
                let shimmer = 0.5 + 0.5 * (t * 4.2 + streak.phase_seed).sin();
                if is_updraft {
                    tf.translation.x = (side_frac * wz.half_extents.x).round();
                    tf.translation.y = (end_sign * wz.half_extents.y * 0.88).round();
                    tf.rotation = Quat::IDENTITY;
                } else {
                    tf.translation.x = (end_sign * wz.half_extents.x * 0.88).round();
                    tf.translation.y = (side_frac * wz.half_extents.y).round();
                    tf.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
                }
                let alpha = match phase {
                    WindZonePhase::Active => 0.14 + 0.08 * shimmer,
                    WindZonePhase::Telegraph => 0.10 + 0.10 * shimmer,
                    WindZonePhase::Off => 0.03,
                };
                sprite.color = if is_updraft {
                    Color::srgba(0.74, 0.92, 1.0, alpha)
                } else {
                    Color::srgba(0.84, 0.76, 1.0, alpha)
                };
            }
            WindParticleKind::TelegraphChevron => {
                // Directional pulsing chevrons shown ONLY during cyclic WindZonePhase::Telegraph!
                if phase != WindZonePhase::Telegraph {
                    sprite.color.set_alpha(0.0);
                    continue;
                }
                let progress = (t * 2.4 + streak.phase_seed).fract();
                let span_pos = (progress - 0.5) * 1.55;
                if is_updraft {
                    tf.translation.x = (lane_frac * wz.half_extents.x * 1.15).round();
                    tf.translation.y = (span_pos * dir_sign * wz.half_extents.y).round();
                } else {
                    tf.translation.x = (span_pos * dir_sign * wz.half_extents.x).round();
                    tf.translation.y = (lane_frac * wz.half_extents.y * 1.15).round();
                }
                let blink = 0.35 + 0.65 * (0.5 + 0.5 * (t * 30.0).sin());
                let fade = (progress * std::f32::consts::PI).sin().clamp(0.0, 1.0);
                sprite.color = Color::linear_rgba(2.8, 1.6, 4.4, 0.78 * blink * fade);
            }
        }
    }
}

/// Animates grounded fighter contact shadows (visible when boots touch deck, hidden airborne)
/// and shimmering molten slag lava horizon + pouring smelter cascades!
#[allow(clippy::type_complexity)]
fn update_ground_contact_shadows_and_molten_fx(
    time: Res<Time>,
    state: Res<State<AppState>>,
    bodies: Query<&KinematicBody>,
    mut shadows: Query<(&GroundContactShadow, &mut Transform, &mut Sprite), Without<MoltenFlowVisual>>,
    mut flows: Query<(&MoltenFlowVisual, &mut Transform, &mut Sprite), Without<GroundContactShadow>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();

    for (shadow, mut tf, mut sprite) in &mut shadows {
        let Ok(body) = bodies.get(shadow.owner) else {
            continue;
        };
        let sign = if body.is_gravity_inverted() { -1.0 } else { 1.0 };
        tf.translation.y = (-body.half_extents.y + 1.0) * sign;
        if body.state == MovementState::Grounded {
            let speed_stretch = (body.speed() * 0.018).min(5.0);
            sprite.color.set_alpha(0.72);
            if let Some(ref mut sz) = sprite.custom_size {
                sz.x = shadow.base_width + speed_stretch;
            }
        } else {
            sprite.color.set_alpha(0.0);
        }
    }

    for (flow, mut tf, mut sprite) in &mut flows {
        if flow.is_lava_horizon {
            let wave_x = (t * 1.4).sin() * 14.0;
            let wave_y = (t * 2.6).cos() * 1.5;
            let glow = 0.92 + 0.08 * (t * 3.8).sin();
            tf.translation.x = (flow.base_pos.x + wave_x).round();
            tf.translation.y = (flow.base_pos.y + wave_y).round();
            sprite.color = match flow.stage {
                StageId::Stage2Cryo => Color::srgba(0.56 * glow, 0.76 * glow, 0.92 * glow, 0.86),
                StageId::Stage3OrbitalSpire => {
                    Color::srgba(0.44 * glow, 0.40 * glow, 0.64 * glow, 0.88)
                }
                StageId::Stage4AegisPrime => {
                    Color::srgba(0.68 * glow, 0.36 * glow, 0.44 * glow, 0.88)
                }
                StageId::Prologue | StageId::Stage1Foundry => Color::srgba(0.66 * glow, 0.48 * glow, 0.35 * glow, 0.90),
            };
        } else {
            let shimmer = 0.90 + 0.10 * (t * 6.5 + flow.phase).sin();
            let sway = (t * 2.2 + flow.phase).sin() * 1.0;
            tf.translation.x = (flow.base_pos.x + sway).round();
            sprite.color = match flow.stage {
                StageId::Stage2Cryo => {
                    Color::srgba(0.52 * shimmer, 0.76 * shimmer, 0.92 * shimmer, 0.52)
                }
                StageId::Stage3OrbitalSpire => {
                    // Cranked-up distant sheet-lightning double-flickers in the storm backdrop
                    // (strictly dimmed behind foreground titanium/gold platforms for razor readability!)
                    let primary = ((t * 2.85 + flow.phase * 2.1).sin()).max(0.0).powi(6);
                    let double_flash = ((t * 5.20 + flow.phase * 3.7).sin()).max(0.0).powi(10);
                    let flash_wave = (primary + double_flash * 0.75).min(1.0);
                    let alpha = 0.12 + 0.30 * flash_wave;
                    Color::srgba(
                        (0.62 + 0.24 * flash_wave) * shimmer,
                        (0.50 + 0.30 * flash_wave) * shimmer,
                        (0.96 + 0.04 * flash_wave) * shimmer,
                        alpha,
                    )
                }
                StageId::Stage4AegisPrime => {
                    let rift_pulse = 0.14 + 0.16 * (0.5 + 0.5 * (t * 2.4 + flow.phase).sin());
                    Color::srgba(0.84 * shimmer, 0.36 * shimmer, 0.32 * shimmer, rift_pulse)
                }
                StageId::Prologue | StageId::Stage1Foundry => {
                    Color::srgba(0.62 * shimmer, 0.46 * shimmer, 0.34 * shimmer, 0.58)
                }
            };
        }
    }
}

/// Spawns rising Foundry embers (Stage 1), Cryo snowflakes (Stage 2), storm mist (Stage 3),
/// or swirling 1700s autumn leaves bleeding through the Temporal Fracture (Stage 4)!
fn spawn_ambient_foundry_embers(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    enc_status: Res<EncounterStatus>,
    mut embers: ResMut<AmbientEmberTimer>,
    cameras: Query<&Transform, With<PixelWorldCamera>>,
) {
    if *state.get() != AppState::Playing {
        return;
    }
    embers.timer -= time.delta_secs();
    if embers.timer > 0.0 {
        return;
    }
    let stage = campaign.active_stage.art_stage();
    embers.timer = match stage {
        StageId::Stage2Cryo => 0.042,
        StageId::Stage3OrbitalSpire => 0.11,
        StageId::Stage4AegisPrime => {
            if enc_status.boss_climax_active {
                0.038
            } else if enc_status.boss_phase >= 2 {
                0.055
            } else {
                0.10
            }
        }
        StageId::Prologue | StageId::Stage1Foundry => 0.18,
    };
    embers.seed = embers.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);

    let Ok(cam_tf) = cameras.single() else {
        return;
    };
    let rx = ((embers.seed & 0xFFFF) as f32 / 65535.0) * 640.0 - 320.0;
    let ry_raw = ((embers.seed >> 16) & 0xFFFF) as f32 / 65535.0;

    // Stage 2: Continuous layered alpine snowfall (far subtle drift + bright crisp diagonal foreground snow!)
    if stage == StageId::Stage2Cryo {
        // Layer 1: Distant subtle snowfall behind platforms
        let far_pos = Vec2::new(
            cam_tf.translation.x + rx + 40.0,
            cam_tf.translation.y + 185.0 + ry_raw * 24.0,
        );
        let far_vel = Vec2::new(-24.0 - (embers.seed % 14) as f32, -34.0 - (embers.seed % 18) as f32);
        commands.spawn((
            HitSpark {
                velocity: far_vel,
                lifetime: 4.2,
                max_lifetime: 4.2,
            },
            Sprite {
                color: Color::srgba(0.84, 0.92, 1.0, 0.56),
                custom_size: Some(Vec2::new(2.0, 2.0)),
                ..default()
            },
            Transform::from_xyz(far_pos.x, far_pos.y, -5.5),
            RenderLayers::layer(WORLD_RENDER_LAYER),
        ));
        // Layer 2: Crisp bright foreground alpine snowflakes drifting diagonally
        let fg_rx = ((((embers.seed.wrapping_mul(31)) & 0xFFFF) as f32 / 65535.0) * 680.0) - 300.0;
        let fg_pos = Vec2::new(
            cam_tf.translation.x + fg_rx,
            cam_tf.translation.y + 185.0 + ((embers.seed >> 8) & 0x1F) as f32,
        );
        let fg_vel = Vec2::new(-42.0 - (embers.seed % 26) as f32, -52.0 - (embers.seed % 28) as f32);
        let flake_sz = if embers.seed.is_multiple_of(3) { 3.0 } else { 2.0 };
        commands.spawn((
            HitSpark {
                velocity: fg_vel,
                lifetime: 3.6,
                max_lifetime: 3.6,
            },
            Sprite {
                color: Color::srgba(0.96, 0.99, 1.0, 0.88),
                custom_size: Some(Vec2::new(flake_sz, flake_sz)),
                ..default()
            },
            Transform::from_xyz(fg_pos.x, fg_pos.y, 7.1),
            RenderLayers::layer(WORLD_RENDER_LAYER),
        ));
        return;
    }

    let (pos, vel, color, size, rot) = match stage {
        StageId::Stage2Cryo => unreachable!(),
        StageId::Stage3OrbitalSpire => {
            // High-altitude windswept storm mist & electric-violet ozone sparks streaking diagonally!
            let pos = Vec2::new(cam_tf.translation.x + rx + 80.0, cam_tf.translation.y + 160.0 + ry_raw * 30.0);
            let vel = Vec2::new(-95.0 - (embers.seed % 45) as f32, -85.0 - (embers.seed % 35) as f32);
            let col = if embers.seed.is_multiple_of(4) {
                Color::linear_rgba(2.8, 1.1, 4.8, 0.75)
            } else {
                Color::srgba(0.76, 0.84, 1.0, 0.45)
            };
            (pos, vel, col, Vec2::new(2.0, 2.0), 0.0)
        }
        StageId::Stage4AegisPrime => {
            // Swirling 1700s autumn leaves (amber, burnt-orange, crimson) + temporal gold motes!
            let pos = Vec2::new(
                cam_tf.translation.x + rx + 60.0,
                cam_tf.translation.y + 165.0 + ry_raw * 32.0,
            );
            let warp_active = enc_status.boss_climax_active || enc_status.boss_phase >= 2;
            let swirl_x = if warp_active {
                -135.0 - ((embers.seed % 95) as f32)
            } else {
                -34.0 + ((embers.seed % 44) as f32)
            };
            let fall_y = if warp_active {
                -46.0 + ((embers.seed % 64) as f32) - 32.0
            } else {
                -24.0 - (embers.seed % 20) as f32
            };
            let (col, sz) = match embers.seed % 4 {
                0 => (Color::srgba(0.95, 0.48, 0.16, 0.88), Vec2::new(5.0, 3.0)), // burnt-orange autumn leaf
                1 => (Color::srgba(0.86, 0.22, 0.18, 0.86), Vec2::new(4.0, 3.0)), // crimson maple leaf
                2 => (Color::srgba(0.96, 0.72, 0.22, 0.88), Vec2::new(5.0, 2.5)), // golden oak leaf
                _ => (Color::linear_rgba(3.4, 2.2, 0.65, 0.78), Vec2::new(2.5, 2.5)), // temporal spark
            };
            let tilt = ((embers.seed & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
            (pos, Vec2::new(swirl_x, fall_y), col, sz, tilt)
        }
        StageId::Prologue | StageId::Stage1Foundry => {
            let pos = Vec2::new(cam_tf.translation.x + rx, cam_tf.translation.y + ry_raw * 90.0 - 175.0);
            let vel = Vec2::new((rx * 0.08).clamp(-18.0, 18.0), 34.0 + (embers.seed % 26) as f32);
            let col = if embers.seed.is_multiple_of(3) {
                Color::linear_rgba(0.4, 3.2, 4.8, 0.75)
            } else {
                Color::linear_rgba(4.8, 1.9, 0.35, 0.80)
            };
            (pos, vel, col, Vec2::new(2.0, 2.0), 0.0)
        }
    };
    commands.spawn((
        HitSpark {
            velocity: vel,
            lifetime: 2.2,
            max_lifetime: 2.2,
        },
        Sprite {
            color,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, -2.5).with_rotation(Quat::from_rotation_z(rot)),
        RenderLayers::layer(WORLD_RENDER_LAYER),
    ));
}

fn update_wall_turret_visuals(
    time: Res<Time>,
    turrets: Query<&WallTurret>,
    mut leds: Query<(&TurretTelegraphLed, &mut Sprite)>,
) {
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 26.0).sin();
    for (led, mut sprite) in &mut leds {
        let Ok(turret) = turrets.get(led.owner) else {
            continue;
        };
        if !turret.is_active() {
            sprite.color = Color::srgb(0.12, 0.14, 0.18);
        } else if turret.is_telegraphing() {
            sprite.color = Color::linear_rgb(5.0, 1.8 * pulse, 0.4);
        } else {
            sprite.color = Color::linear_rgb(2.6, 0.28, 0.40);
        }
    }
}

fn handle_combat_hit_and_shot_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut hit_events: MessageReader<CombatHitEvent>,
    mut shot_events: MessageReader<BusterShotEvent>,
    mut shake: ResMut<CameraShake>,
    mut burst_lights: Query<(&mut ActionBurstLight, &mut PointLight2d, &mut Transform)>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let dt = time.delta_secs();
    let mut latest_flash: Option<(Vec2, LinearRgba, f32)> = None;

    for ev in hit_events.read() {
        let heavy = ev.is_charged || ev.knockback_mag >= 300.0;
        let trauma = ((ev.knockback_mag - 80.0) / 520.0).clamp(0.18, 0.95);
        shake.add_impulse(trauma, ev.knockback_vec);

        let spark_count = if heavy { 14 } else { 8 };
        let base_angle = ev.knockback_vec.y.atan2(ev.knockback_vec.x);
        for i in 0..spark_count {
            let spread = ((i as f32 / spark_count as f32) - 0.5) * 2.4;
            let angle = base_angle + spread;
            let speed = if i % 2 == 0 { 240.0 } else { 150.0 } + ev.knockback_mag * 0.25;
            let vel = Vec2::new(angle.cos(), angle.sin()) * speed;
            let color = if ev.is_charged || i % 3 == 0 {
                Color::linear_rgb(0.4, 3.8, 5.2)
            } else {
                Color::linear_rgb(4.8, 2.5, 0.45)
            };
            commands.spawn((
                HitSpark {
                    velocity: vel,
                    lifetime: 0.22,
                    max_lifetime: 0.22,
                },
                Sprite {
                    color,
                    custom_size: Some(if heavy {
                        Vec2::new(5.0, 3.0)
                    } else {
                        Vec2::new(3.0, 3.0)
                    }),
                    ..default()
                },
                Transform::from_xyz(ev.hit_pos.x, ev.hit_pos.y, 7.0)
                    .with_rotation(Quat::from_rotation_z(angle)),
                world_layer.clone(),
            ));
        }

        let flash_color = if ev.is_charged {
            LinearRgba::new(0.2, 0.95, 1.0, 1.0)
        } else {
            LinearRgba::new(1.0, 0.55, 0.18, 1.0)
        };
        latest_flash = Some((ev.hit_pos, flash_color, if heavy { 4.4 } else { 3.0 }));
    }

    for shot in shot_events.read() {
        if shot.charged {
            shake.add_impulse(0.45, Vec2::new(-shot.direction, 0.15));
            latest_flash = Some((shot.origin, LinearRgba::new(0.2, 0.95, 1.0, 1.0), 4.0));
            for i in 0..6 {
                let spread = ((i as f32 / 5.0) - 0.5) * 1.1;
                let base = if shot.direction < 0.0 {
                    std::f32::consts::PI
                } else {
                    0.0
                };
                let angle = base + spread;
                commands.spawn((
                    HitSpark {
                        velocity: Vec2::new(angle.cos(), angle.sin()) * 210.0,
                        lifetime: 0.16,
                        max_lifetime: 0.16,
                    },
                    Sprite {
                        color: Color::linear_rgb(0.35, 3.8, 5.2),
                        custom_size: Some(Vec2::new(4.0, 2.0)),
                        ..default()
                    },
                    Transform::from_xyz(shot.origin.x, shot.origin.y, 7.0)
                        .with_rotation(Quat::from_rotation_z(angle)),
                    world_layer.clone(),
                ));
            }
        } else {
            latest_flash = Some((shot.origin, LinearRgba::new(0.22, 0.92, 1.0, 1.0), 2.2));
        }
    }

    for (mut burst, mut light, mut tf) in &mut burst_lights {
        if let Some((pos, color, intensity)) = latest_flash {
            tf.translation.x = pos.x.round();
            tf.translation.y = pos.y.round();
            light.color = color;
            burst.decay = 1.0;
            light.intensity = intensity;
        } else {
            burst.decay = (burst.decay - dt * 6.0).max(0.0);
            light.intensity *= (1.0 - dt * 8.0).max(0.0);
            if burst.decay <= 0.0 {
                light.intensity = 0.0;
            }
        }
    }
}

/// Spawns a dramatic Smash-style GPU plasma KO explosion beam + heavy camera trauma on blast-zone KO!
fn handle_blast_zone_ko_flash(
    mut commands: Commands,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut ko_events: MessageReader<BlastZoneKoEvent>,
    mut shake: ResMut<CameraShake>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    for ko in ko_events.read() {
        let inward = match ko.edge {
            BlastEdge::Right => Vec2::new(-1.0, 0.0),
            BlastEdge::Left => Vec2::new(1.0, 0.0),
            BlastEdge::Top => Vec2::new(0.0, -1.0),
            BlastEdge::Bottom => Vec2::new(0.0, 1.0),
        };
        let angle = inward.y.atan2(inward.x);
        shake.add_impulse(1.0, inward);

        // GPU plasma KO blast column erupting inward from the blast boundary (zero flat rectangles!)
        let beam_origin = ko.ko_pos + inward * 105.0;
        let ko_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::PLASMA_BEAM, 0.0, 0.0, 1.4),
                params1: Vec4::new(3.6, 1.0, 0.0, 1.0),
                color_a: Vec4::new(0.45, 3.8, 5.4, 0.98),
                color_b: Vec4::new(5.6, 4.8, 2.2, 1.0),
            },
        });
        commands.spawn((
            TransientShaderVfx {
                velocity: Vec2::ZERO,
                lifetime: 0.45,
                max_lifetime: 0.45,
                start_scale: Vec2::new(82.0, 270.0),
                end_scale: Vec2::new(16.0, 285.0),
                base_intensity: 1.4,
            },
            Mesh2d(shared_quad.0.clone()),
            MeshMaterial2d(ko_mat),
            Transform::from_xyz(beam_origin.x, beam_origin.y, 9.0)
                .with_rotation(Quat::from_rotation_z(angle - std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(82.0, 270.0, 1.0)),
            world_layer.clone(),
        ));

        // Burst of 18 crisp 4-point KO starbursts spraying inward
        for i in 0..18 {
            let spread = ((i as f32 / 17.0) - 0.5) * 1.4;
            let a = angle + spread;
            let spd = 220.0 + (i % 4) as f32 * 75.0;
            let col = if i % 2 == 0 {
                Color::linear_rgb(0.4, 4.2, 5.4)
            } else {
                Color::linear_rgb(5.0, 2.8, 0.5)
            };
            let sp = if let Some(ref img) = vfx.star_spark {
                Sprite {
                    image: img.clone(),
                    color: col,
                    custom_size: Some(Vec2::new(11.0, 11.0)),
                    ..default()
                }
            } else {
                Sprite {
                    color: col,
                    custom_size: Some(Vec2::new(8.0, 4.0)),
                    ..default()
                }
            };
            commands.spawn((
                HitSpark {
                    velocity: Vec2::new(a.cos(), a.sin()) * spd,
                    lifetime: 0.42,
                    max_lifetime: 0.42,
                },
                sp,
                Transform::from_xyz(ko.ko_pos.x, ko.ko_pos.y, 9.4)
                    .with_rotation(Quat::from_rotation_z(a)),
                world_layer.clone(),
            ));
        }
    }
}

/// Spawns GPU-shader curved saber crescents, silky radial shockwave rings, high-voltage plasma
/// eruptions, golden Aegis Counter starbursts, and pixel-art spark bursts!
fn handle_combat_visual_events(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    vfx: Res<VfxArtAssets>,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut vis_events: MessageReader<CombatVisualEvent>,
    mut shake: ResMut<CameraShake>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let is_cryo = campaign.active_stage.art_stage() == StageId::Stage2Cryo;

    let spawn_ring = |commands: &mut Commands,
                      vfx_materials: &mut Assets<VfxEnergyMaterial>,
                      center: Vec2,
                      max_radius: f32,
                      rgb: [f32; 3]| {
        let diam = (max_radius * 2.15).max(28.0);
        let ring_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::SHOCKWAVE_RING, 0.0, 0.0, 1.25),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: Vec4::new(rgb[0], rgb[1], rgb[2], 0.96),
                color_b: Vec4::new(
                    (rgb[0] + 2.4).min(5.8),
                    (rgb[1] + 2.4).min(5.8),
                    (rgb[2] + 2.4).min(5.8),
                    1.0,
                ),
            },
        });
        commands.spawn((
            TransientShaderVfx {
                velocity: Vec2::ZERO,
                lifetime: 0.24,
                max_lifetime: 0.24,
                start_scale: Vec2::splat(diam * 0.55),
                end_scale: Vec2::splat(diam),
                base_intensity: 1.25,
            },
            Mesh2d(shared_quad.0.clone()),
            MeshMaterial2d(ring_mat),
            Transform::from_xyz(center.x, center.y, 7.6)
                .with_scale(Vec3::new(diam * 0.55, diam * 0.55, 1.0)),
            world_layer.clone(),
        ));
    };

    for ev in vis_events.read() {
        match *ev {
            CombatVisualEvent::SlashArc {
                pos,
                facing,
                angle_rad,
                radius,
                heavy,
                color_rgb,
            } => {
                // Single silky GPU-shader curved crescent blade smear (zero jagged rectangular bars!)
                let base_dir_angle = if facing < 0.0 {
                    std::f32::consts::PI - angle_rad
                } else {
                    angle_rad
                };
                let lifetime = if heavy { 0.19 } else { 0.14 };
                let diam = (radius * if heavy { 2.35 } else { 2.05 }).max(34.0);
                let sweep_half = if heavy { 1.52 } else { 1.28 };
                let core_rgb = [
                    (color_rgb[0] + 2.8).min(5.8),
                    (color_rgb[1] + 2.8).min(5.8),
                    (color_rgb[2] + 2.8).min(5.8),
                ];
                let slash_mat = vfx_materials.add(VfxEnergyMaterial {
                    data: VfxEnergyUniform {
                        params0: Vec4::new(vfx_mode::CRESCENT_SLASH, 0.0, 0.0, 1.3),
                        params1: Vec4::new(1.0, sweep_half, 0.0, 1.0),
                        color_a: Vec4::new(color_rgb[0], color_rgb[1], color_rgb[2], 0.98),
                        color_b: Vec4::new(core_rgb[0], core_rgb[1], core_rgb[2], 1.0),
                    },
                });
                let dir_vec = Vec2::new(base_dir_angle.cos(), base_dir_angle.sin());
                commands.spawn((
                    TransientShaderVfx {
                        velocity: dir_vec * (if heavy { 52.0 } else { 36.0 }),
                        lifetime,
                        max_lifetime: lifetime,
                        start_scale: Vec2::splat(diam * 0.82),
                        end_scale: Vec2::splat(diam * 1.12),
                        base_intensity: 1.3,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(slash_mat),
                    Transform::from_xyz(pos.x, pos.y, 7.45)
                        .with_rotation(Quat::from_rotation_z(base_dir_angle))
                        .with_scale(Vec3::new(diam * 0.82, diam * 0.82, 1.0)),
                    world_layer.clone(),
                ));

                // Crisp 4-point starburst sparks peeling off the saber tip!
                let outer_color = Color::linear_rgb(color_rgb[0], color_rgb[1], color_rgb[2]);
                let core_color = Color::linear_rgb(core_rgb[0], core_rgb[1], core_rgb[2]);
                let spark_n = if heavy { 6 } else { 3 };
                for s in 0..spark_n {
                    let frac = (s as f32 / (spark_n - 1).max(1) as f32) * 2.0 - 1.0;
                    let a = base_dir_angle + frac * 0.95;
                    let dir = Vec2::new(a.cos(), a.sin());
                    let p = pos + dir * (radius * 0.65);
                    let col = if s % 2 == 0 { core_color } else { outer_color };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::splat(if heavy { 9.0 } else { 7.0 })),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(if heavy { 6.0 } else { 4.0 }, 2.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: dir * (if heavy { 190.0 } else { 135.0 }),
                            lifetime: 0.16,
                            max_lifetime: 0.16,
                        },
                        sp,
                        Transform::from_xyz(p.x, p.y, 7.6)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::ShockwaveRing {
                pos,
                max_radius,
                color_rgb,
            } => {
                spawn_ring(&mut commands, &mut vfx_materials, pos, max_radius, color_rgb);
            }
            CombatVisualEvent::CounterTrigger { pos } => {
                // Iconic Smash Bros. golden Aegis Counter shockwave + crisp starbursts!
                shake.add_impulse(0.75, Vec2::Y);
                spawn_ring(&mut commands, &mut vfx_materials, pos, 76.0, [5.2, 4.2, 0.9]);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                    let spd = if i % 2 == 0 { 280.0 } else { 185.0 };
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(5.4, 4.5, 1.2)
                    } else {
                        Color::linear_rgb(0.5, 4.2, 5.4)
                    };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(11.0, 11.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(14.0, 3.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * spd,
                            lifetime: 0.28,
                            max_lifetime: 0.28,
                        },
                        sp,
                        Transform::from_xyz(pos.x, pos.y, 8.2)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::GroundSlam { pos } => {
                // Heavy dual-sided seismic impact plumes + sculpted debris clouds & sparks!
                shake.add_impulse(0.72, -Vec2::Y);
                for side in [-1.0_f32, 1.0_f32] {
                    for i in 0..6 {
                        let lift = 0.25 + (i as f32 / 5.0) * 1.05;
                        let vx = side * (120.0 + i as f32 * 36.0);
                        let vy = 70.0 + lift * 140.0;
                        let col = if i % 2 == 0 {
                            Color::linear_rgb(5.0, 2.3, 0.40)
                        } else {
                            Color::linear_rgb(0.45, 3.8, 5.2)
                        };
                        let img = if i % 2 == 0 {
                            vfx.star_spark.as_ref()
                        } else {
                            vfx.smoke_puff.as_ref()
                        };
                        let sp = if let Some(tex) = img {
                            Sprite {
                                image: tex.clone(),
                                color: col,
                                custom_size: Some(Vec2::splat(if i % 2 == 0 { 9.0 } else { 11.0 })),
                                ..default()
                            }
                        } else {
                            Sprite {
                                color: col,
                                custom_size: Some(Vec2::new(7.0, 4.0)),
                                ..default()
                            }
                        };
                        commands.spawn((
                            HitSpark {
                                velocity: Vec2::new(vx, vy),
                                lifetime: 0.30,
                                max_lifetime: 0.30,
                            },
                            sp,
                            Transform::from_xyz(pos.x + side * 8.0, pos.y, 7.8)
                                .with_rotation(Quat::from_rotation_z(vy.atan2(vx))),
                            world_layer.clone(),
                        ));
                    }
                }
            }
            CombatVisualEvent::SideBlitz { pos, facing } => {
                // Electric horizontal Plasma Blitz lightning streaks!
                shake.add_impulse(0.32, Vec2::new(facing, 0.0));
                for i in 0..8 {
                    let y_off = ((i as f32 / 7.0) - 0.5) * 26.0;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(0.35, 4.2, 5.4)
                    } else {
                        Color::linear_rgb(4.8, 4.2, 1.2)
                    };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(14.0, 6.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(14.0, 2.5)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(-facing * (150.0 + (i % 3) as f32 * 55.0), y_off * 1.4),
                            lifetime: 0.20,
                            max_lifetime: 0.20,
                        },
                        sp,
                        Transform::from_xyz(pos.x, pos.y + y_off, 7.5),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::EnemyBlink { from, to } => {
                // Arcane phase-warp departure & arrival bursts!
                spawn_ring(&mut commands, &mut vfx_materials, from, 30.0, [3.8, 0.55, 5.4]);
                spawn_ring(&mut commands, &mut vfx_materials, to, 36.0, [4.6, 1.2, 5.6]);
                for anchor in [from, to] {
                    for i in 0..6 {
                        let a = (i as f32 / 6.0) * std::f32::consts::TAU;
                        let sp = if let Some(ref img) = vfx.star_spark {
                            Sprite {
                                image: img.clone(),
                                color: Color::linear_rgb(4.2, 0.85, 5.4),
                                custom_size: Some(Vec2::new(9.0, 9.0)),
                                ..default()
                            }
                        } else {
                            Sprite {
                                color: Color::linear_rgb(4.2, 0.85, 5.4),
                                custom_size: Some(Vec2::new(5.0, 3.0)),
                                ..default()
                            }
                        };
                        commands.spawn((
                            HitSpark {
                                velocity: Vec2::new(a.cos(), a.sin()) * 115.0,
                                lifetime: 0.22,
                                max_lifetime: 0.22,
                            },
                            sp,
                            Transform::from_xyz(anchor.x, anchor.y, 7.7)
                                .with_rotation(Quat::from_rotation_z(a)),
                            world_layer.clone(),
                        ));
                    }
                }
            }
            CombatVisualEvent::BossLaserTelegraph {
                origin,
                target_dir,
                duration,
            } => {
                // GPU-shader dashed aiming sightlines + swirling charge vortex (molten gold for Vulcanus, glacial cyan for Borealis!)
                let base_angle = target_dir.y.atan2(target_dir.x);
                let beam_len = 290.0;
                let (sight_a, sight_b) = if is_cryo {
                    (Vec4::new(0.42, 3.8, 5.6, 0.95), Vec4::new(4.2, 5.6, 5.8, 1.0))
                } else {
                    (Vec4::new(5.4, 3.2, 0.45, 0.95), Vec4::new(5.8, 5.2, 3.0, 1.0))
                };
                for spread in [-0.30_f32, 0.0, 0.30] {
                    let a = base_angle + spread;
                    let dir = Vec2::new(a.cos(), a.sin());
                    let mid = origin + dir * (beam_len * 0.5);
                    let sight_mat = vfx_materials.add(VfxEnergyMaterial {
                        data: VfxEnergyUniform {
                            params0: Vec4::new(vfx_mode::PLASMA_BEAM, 0.0, 0.0, 1.1),
                            params1: Vec4::new(14.0, 1.0, 1.0, 1.0), // Telegraph sightline mode!
                            color_a: sight_a,
                            color_b: sight_b,
                        },
                    });
                    commands.spawn((
                        TransientShaderVfx {
                            velocity: Vec2::ZERO,
                            lifetime: duration,
                            max_lifetime: duration,
                            start_scale: Vec2::new(10.0, beam_len),
                            end_scale: Vec2::new(6.0, beam_len),
                            base_intensity: 1.15,
                        },
                        Mesh2d(shared_quad.0.clone()),
                        MeshMaterial2d(sight_mat),
                        Transform::from_xyz(mid.x, mid.y, 7.9)
                            .with_rotation(Quat::from_rotation_z(a - std::f32::consts::FRAC_PI_2))
                            .with_scale(Vec3::new(10.0, beam_len, 1.0)),
                        world_layer.clone(),
                    ));
                }
                let orb_mat = vfx_materials.add(VfxEnergyMaterial {
                    data: VfxEnergyUniform {
                        params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 1.0, 1.3),
                        params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                        color_a: sight_a,
                        color_b: sight_b,
                    },
                });
                commands.spawn((
                    TransientShaderVfx {
                        velocity: Vec2::ZERO,
                        lifetime: duration,
                        max_lifetime: duration,
                        start_scale: Vec2::splat(18.0),
                        end_scale: Vec2::splat(38.0),
                        base_intensity: 1.35,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(orb_mat),
                    Transform::from_xyz(origin.x, origin.y, 8.1).with_scale(Vec3::new(18.0, 18.0, 1.0)),
                    world_layer.clone(),
                ));
            }
            CombatVisualEvent::CycloneSpin {
                pos,
                radius,
                color_rgb,
            } => {
                // Iconic 360° Hurricane Sword Spin / Whirlwind Axe multi-ring GPU tornado VFX!
                shake.add_impulse(0.32, Vec2::Y);
                spawn_ring(&mut commands, &mut vfx_materials, pos, radius, color_rgb);
                spawn_ring(
                    &mut commands,
                    &mut vfx_materials,
                    pos + Vec2::new(0.0, 8.0),
                    radius * 0.72,
                    [
                        (color_rgb[0] + 1.8).min(5.6),
                        (color_rgb[1] + 1.8).min(5.6),
                        (color_rgb[2] + 1.8).min(5.6),
                    ],
                );
                // Twin opposed curved crescent spin arcs!
                for side in [0.0_f32, std::f32::consts::PI] {
                    let diam = (radius * 2.1).max(46.0);
                    let mat = vfx_materials.add(VfxEnergyMaterial {
                        data: VfxEnergyUniform {
                            params0: Vec4::new(vfx_mode::CRESCENT_SLASH, 0.0, 0.0, 1.2),
                            params1: Vec4::new(1.0, 1.75, 0.0, 1.0),
                            color_a: Vec4::new(color_rgb[0], color_rgb[1], color_rgb[2], 0.94),
                            color_b: Vec4::new(5.4, 4.8, 2.6, 1.0),
                        },
                    });
                    commands.spawn((
                        TransientShaderVfx {
                            velocity: Vec2::new(0.0, 24.0),
                            lifetime: 0.22,
                            max_lifetime: 0.22,
                            start_scale: Vec2::splat(diam * 0.85),
                            end_scale: Vec2::splat(diam * 1.15),
                            base_intensity: 1.2,
                        },
                        Mesh2d(shared_quad.0.clone()),
                        MeshMaterial2d(mat),
                        Transform::from_xyz(pos.x, pos.y + 4.0, 7.8)
                            .with_rotation(Quat::from_rotation_z(side))
                            .with_scale(Vec3::new(diam * 0.85, diam * 0.85, 1.0)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::SmashChargeRelease {
                pos,
                facing,
                charge_ratio,
            } => {
                // Golden-white charged Smash detonation burst!
                shake.add_impulse(0.35 + charge_ratio * 0.45, Vec2::new(facing, 0.25));
                spawn_ring(&mut commands, &mut vfx_materials, pos, 36.0 + charge_ratio * 28.0, [5.4, 3.8, 0.7]);
                for i in 0..10 {
                    let a = (i as f32 / 10.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(5.5, 4.4, 1.0)
                    } else {
                        Color::linear_rgb(0.5, 4.4, 5.5)
                    };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(11.0, 11.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(10.0, 3.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * (160.0 + charge_ratio * 140.0),
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        sp,
                        Transform::from_xyz(pos.x, pos.y, 8.2)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::ArcanePillarTelegraph { pos, duration } => {
                // Pulsing violet ground rune + GPU dashed vertical targeting sightline before eruption!
                spawn_ring(&mut commands, &mut vfx_materials, pos + Vec2::new(0.0, 4.0), 36.0, [4.2, 0.65, 5.4]);
                let sight_mat = vfx_materials.add(VfxEnergyMaterial {
                    data: VfxEnergyUniform {
                        params0: Vec4::new(vfx_mode::PLASMA_BEAM, 0.0, 0.0, 1.05),
                        params1: Vec4::new(8.0, 1.0, 1.0, 1.0),
                        color_a: Vec4::new(4.2, 0.65, 5.6, 0.90),
                        color_b: Vec4::new(5.6, 3.8, 5.8, 1.0),
                    },
                });
                commands.spawn((
                    TransientShaderVfx {
                        velocity: Vec2::ZERO,
                        lifetime: duration,
                        max_lifetime: duration,
                        start_scale: Vec2::new(16.0, 128.0),
                        end_scale: Vec2::new(10.0, 128.0),
                        base_intensity: 1.05,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(sight_mat),
                    Transform::from_xyz(pos.x, pos.y + 64.0, 7.7)
                        .with_scale(Vec3::new(16.0, 128.0, 1.0)),
                    world_layer.clone(),
                ));
            }
            CombatVisualEvent::ArcanePillarErupt { pos } => {
                // Tall blazing GPU plasma violet arcane column erupting skyward!
                shake.add_impulse(0.45, Vec2::Y);
                let col_mat = vfx_materials.add(VfxEnergyMaterial {
                    data: VfxEnergyUniform {
                        params0: Vec4::new(vfx_mode::PLASMA_BEAM, 0.0, 0.0, 1.4),
                        params1: Vec4::new(4.0, 1.0, 0.0, 1.0),
                        color_a: Vec4::new(4.4, 0.68, 5.6, 0.98),
                        color_b: Vec4::new(5.6, 4.4, 5.8, 1.0),
                    },
                });
                commands.spawn((
                    TransientShaderVfx {
                        velocity: Vec2::ZERO,
                        lifetime: 0.30,
                        max_lifetime: 0.30,
                        start_scale: Vec2::new(46.0, 136.0),
                        end_scale: Vec2::new(12.0, 144.0),
                        base_intensity: 1.4,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(col_mat),
                    Transform::from_xyz(pos.x, pos.y + 66.0, 8.3)
                        .with_scale(Vec3::new(46.0, 136.0, 1.0)),
                    world_layer.clone(),
                ));
                for i in 0..10 {
                    let spread_x = ((i as f32 / 9.0) - 0.5) * 80.0;
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: Color::linear_rgb(4.6, 1.2, 5.6),
                            custom_size: Some(Vec2::new(9.0, 9.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::linear_rgb(4.6, 1.2, 5.6),
                            custom_size: Some(Vec2::new(5.0, 5.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(spread_x, 190.0 + (i % 3) as f32 * 70.0),
                            lifetime: 0.28,
                            max_lifetime: 0.28,
                        },
                        sp,
                        Transform::from_xyz(pos.x + spread_x * 0.2, pos.y + 12.0, 8.6),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::ChainLightningArc { from, to } => {
                // Multi-segment crackling electric-violet & white-hot Chain-Lightning bolt!
                let delta = to - from;
                let dist = delta.length().max(4.0);
                let dir = delta / dist;
                let perp = Vec2::new(-dir.y, dir.x);
                let segs: usize = 6;
                let mut prev = from;
                for i in 1..=segs {
                    let t = i as f32 / segs as f32;
                    let jitter = if i == segs {
                        0.0
                    } else {
                        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                        sign * (7.0 + ((from.x + i as f32 * 13.0).sin().abs() * 7.0))
                    };
                    let next = from.lerp(to, t) + perp * jitter;
                    let seg_delta = next - prev;
                    let seg_len = seg_delta.length().max(2.0);
                    let seg_mid = (prev + next) * 0.5;
                    let seg_ang = seg_delta.y.atan2(seg_delta.x);
                    // Outer electric-violet plasma bolt + inner white-hot filament
                    for (thick, col, z) in [
                        (4.5_f32, Color::linear_rgb(3.6, 1.1, 5.8), 8.2),
                        (1.8_f32, Color::linear_rgb(5.8, 5.4, 6.0), 8.3),
                    ] {
                        commands.spawn((
                            SlashArcSeg {
                                velocity: Vec2::ZERO,
                                lifetime: 0.16,
                                max_lifetime: 0.16,
                                base_len: seg_len + 2.0,
                            },
                            Sprite {
                                color: col,
                                custom_size: Some(Vec2::new(seg_len + 2.0, thick)),
                                ..default()
                            },
                            Transform::from_xyz(seg_mid.x, seg_mid.y, z)
                                .with_rotation(Quat::from_rotation_z(seg_ang)),
                            world_layer.clone(),
                        ));
                    }
                    prev = next;
                }
                spawn_ring(&mut commands, &mut vfx_materials, to, 26.0, [3.6, 1.4, 5.8]);
            }
            CombatVisualEvent::SingularityNovaDetonate { pos } => {
                // Levy's Core Diamond Singularity Nova detonation (player palette: orange / gold)!
                shake.add_impulse(0.82, Vec2::Y);
                let outer = palette::nova::BURST_OUTER.truncate().to_array();
                let inner = palette::nova::BURST_INNER.truncate().to_array();
                spawn_ring(&mut commands, &mut vfx_materials, pos, 92.0, outer);
                spawn_ring(&mut commands, &mut vfx_materials, pos, 58.0, inner);
                for i in 0..16 {
                    let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                    let spd = if i % 2 == 0 { 290.0 } else { 190.0 };
                    let col = palette::linear_color(palette::nova::BURST_SPARKS[i % 2]);
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(12.0, 12.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(10.0, 3.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * spd,
                            lifetime: 0.34,
                            max_lifetime: 0.34,
                        },
                        sp,
                        Transform::from_xyz(pos.x, pos.y, 8.6)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::GravityFlipWave { inverted } => {
                // Dramatic golden horizontal wave signaling Architect's Phase 2 Gravity Inversion!
                let dir_y = if inverted { 1.0_f32 } else { -1.0_f32 };
                shake.add_impulse(0.45, Vec2::new(0.0, dir_y));
            }
            CombatVisualEvent::KillSpark { pos, knockback_dir } => {
                // Iconic Smash Ultimate crimson-gold "Kill-Spark" lightning flash & camera punch!
                shake.add_impulse(0.95, knockback_dir);
                spawn_ring(&mut commands, &mut vfx_materials, pos, 76.0, [6.2, 0.65, 0.35]);
                spawn_ring(&mut commands, &mut vfx_materials, pos, 44.0, [6.5, 4.8, 1.4]);
                let base_ang = knockback_dir.y.atan2(knockback_dir.x);
                // 8 jagged crimson-gold lightning bolts radiating from the impact center!
                for i in 0..8 {
                    let a = base_ang + (i as f32 / 8.0) * std::f32::consts::TAU;
                    let dir = Vec2::new(a.cos(), a.sin());
                    let is_primary = i % 2 == 0;
                    let ray_len = if is_primary { 46.0 } else { 28.0 };
                    let col = if is_primary {
                        Color::linear_rgb(6.4, 0.55, 0.32)
                    } else {
                        Color::linear_rgb(6.4, 4.9, 1.3)
                    };
                    commands.spawn((
                        SlashArcSeg {
                            velocity: dir * (if is_primary { 210.0 } else { 150.0 }),
                            base_len: ray_len,
                            lifetime: 0.24,
                            max_lifetime: 0.24,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(ray_len, if is_primary { 4.5 } else { 3.0 })),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + dir.x * 10.0, pos.y + dir.y * 10.0, 9.2)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
                // Crisp diamond crimson-white starburst core!
                for i in 0..10 {
                    let a = (i as f32 / 10.0) * std::f32::consts::TAU;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(6.5, 1.2, 0.45)
                    } else {
                        Color::linear_rgb(6.5, 6.0, 3.8)
                    };
                    let sp = if let Some(ref img) = vfx.star_spark {
                        Sprite {
                            image: img.clone(),
                            color: col,
                            custom_size: Some(Vec2::new(15.0, 15.0)),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(12.0, 4.0)),
                            ..default()
                        }
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos(), a.sin()) * 260.0 + knockback_dir * 85.0,
                            lifetime: 0.28,
                            max_lifetime: 0.28,
                        },
                        sp,
                        Transform::from_xyz(pos.x, pos.y, 9.4)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            CombatVisualEvent::BlinkReticle {
                target,
                angle_kind,
                duration,
            } => {
                // Crisp 0.28s electric-violet flash + target reticle signaling VEX-9's next blink angle!
                spawn_ring(&mut commands, &mut vfx_materials, target, 34.0, [4.6, 1.4, 6.4]);
                let diag = if angle_kind == 1 {
                    std::f32::consts::FRAC_PI_2
                } else {
                    std::f32::consts::FRAC_PI_4
                };
                for k in 0..4 {
                    let a = diag + (k as f32) * std::f32::consts::FRAC_PI_2;
                    let dir = Vec2::new(a.cos(), a.sin());
                    commands.spawn((
                        SlashArcSeg {
                            velocity: -dir * 32.0,
                            base_len: 18.0,
                            lifetime: duration.max(0.18),
                            max_lifetime: duration.max(0.18),
                        },
                        Sprite {
                            color: Color::linear_rgb(5.2, 2.2, 6.5),
                            custom_size: Some(Vec2::new(18.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(target.x + dir.x * 16.0, target.y + dir.y * 16.0, 9.1)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
            // Drawn by `moveset_fx::handle_moveset_visual_events`.
            CombatVisualEvent::BreakerArtStart { .. }
            | CombatVisualEvent::BreakerArtStrike { .. }
            | CombatVisualEvent::BreakerArtFinish { .. } => {}
            CombatVisualEvent::FrostShatter { pos } => {
                // Crystalline glacial frost-shard burst when Borealis's Ice Walls or Icicles shatter!
                shake.add_impulse(0.32, Vec2::Y);
                spawn_ring(&mut commands, &mut vfx_materials, pos, 46.0, [0.55, 4.4, 6.2]);
                for i in 0..12 {
                    let a = (i as f32 / 12.0) * std::f32::consts::TAU + 0.17;
                    let spd = 120.0 + ((i % 3) as f32) * 58.0;
                    let col = if i % 2 == 0 {
                        Color::linear_rgb(0.65, 4.6, 6.4)
                    } else {
                        Color::linear_rgb(4.4, 5.4, 6.2)
                    };
                    commands.spawn((
                        HitSpark {
                            velocity: Vec2::new(a.cos() * spd, a.sin() * spd + 45.0),
                            lifetime: 0.34,
                            max_lifetime: 0.34,
                        },
                        Sprite {
                            color: col,
                            custom_size: Some(Vec2::new(6.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, 8.8)
                            .with_rotation(Quat::from_rotation_z(a)),
                        world_layer.clone(),
                    ));
                }
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_slash_and_shockwave_fx(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut slashes: Query<
        (Entity, &mut SlashArcSeg, &mut Transform, &mut Sprite),
        (Without<ShockwaveRingSeg>, Without<BossSightlineFx>),
    >,
    mut rings: Query<
        (Entity, &mut ShockwaveRingSeg, &mut Transform, &mut Sprite),
        (Without<SlashArcSeg>, Without<BossSightlineFx>),
    >,
    mut sightlines: Query<
        (Entity, &mut BossSightlineFx, &mut Sprite),
        (Without<SlashArcSeg>, Without<ShockwaveRingSeg>),
    >,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();

    for (entity, mut seg, mut tf, mut sprite) in &mut slashes {
        seg.lifetime -= dt;
        if seg.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let frac = (seg.lifetime / seg.max_lifetime).clamp(0.0, 1.0);
        tf.translation.x += seg.velocity.x * dt;
        tf.translation.y += seg.velocity.y * dt;
        let len_scale = 0.75 + (1.0 - frac) * 0.55;
        sprite.custom_size = Some(Vec2::new(seg.base_len * len_scale, (4.5 * frac).max(1.5)));
        sprite.color.set_alpha(frac);
    }

    for (entity, mut ring, mut tf, mut sprite) in &mut rings {
        ring.lifetime -= dt;
        if ring.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let frac = (ring.lifetime / ring.max_lifetime).clamp(0.0, 1.0);
        let progress = 1.0 - frac;
        let radius = ring.max_radius * (0.22 + progress * 0.78);
        let p = ring.center + Vec2::new(ring.angle.cos(), ring.angle.sin()) * radius;
        tf.translation.x = p.x;
        tf.translation.y = p.y;
        sprite.custom_size = Some(Vec2::new((radius * 0.85).max(4.0), (3.5 * frac).max(1.2)));
        sprite.color.set_alpha(frac);
    }

    let blink = 0.55 + 0.45 * (time.elapsed_secs() * 44.0).sin();
    for (entity, mut beam, mut sprite) in &mut sightlines {
        beam.lifetime -= dt;
        if beam.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let progress = 1.0 - (beam.lifetime / beam.max_lifetime).clamp(0.0, 1.0);
        if beam.length > 40.0 {
            // Aiming beam tightens & intensifies right before firing!
            let thick = (4.0 - progress * 2.2).max(1.4);
            sprite.custom_size = Some(Vec2::new(beam.length, thick));
            sprite.color = Color::linear_rgba(5.6, 3.0 + progress * 2.0, 0.55 + progress * 1.4, blink);
        } else {
            let sz = 12.0 + progress * 16.0;
            sprite.custom_size = Some(Vec2::new(sz, sz));
            sprite.color.set_alpha(0.5 + 0.5 * blink);
        }
    }
}

fn update_hit_sparks_and_ko_beams(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut sparks: Query<(Entity, &mut HitSpark, &mut Transform, &mut Sprite), Without<SmashKoFlashBeam>>,
    mut beams: Query<(Entity, &mut SmashKoFlashBeam, &mut Transform, &mut Sprite)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();

    for (entity, mut spark, mut tf, mut sprite) in &mut sparks {
        spark.lifetime -= dt;
        if spark.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        tf.translation.x += spark.velocity.x * dt;
        tf.translation.y += spark.velocity.y * dt;
        spark.velocity *= (1.0 - dt * 5.0).max(0.0);
        let alpha = (spark.lifetime / spark.max_lifetime).clamp(0.0, 1.0);
        sprite.color.set_alpha(alpha);
    }

    for (entity, mut beam, mut tf, mut sprite) in &mut beams {
        beam.lifetime -= dt;
        if beam.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let frac = (beam.lifetime / beam.max_lifetime).clamp(0.0, 1.0);
        tf.scale.y = frac;
        sprite.color.set_alpha(frac);
    }
}

/// Smooth look-ahead camera that tracks progression across all 5 Acts and smoothly locks onto
/// active Lockdown Ambush Arenas and the End-of-Level Boss Chamber.
#[allow(clippy::too_many_arguments)]
fn update_follow_camera(
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    spawn_point: Res<PlayerSpawnPoint>,
    checkpoint: Res<crate::enemies::PlayerCheckpoint>,
    enc_status: Res<EncounterStatus>,
    mut restarts: MessageReader<StageRestartEvent>,
    mut retries: MessageReader<CheckpointRetryEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    mut shake: ResMut<CameraShake>,
    players: Query<&KinematicBody, With<Player>>,
    mut cameras: Query<(&mut PixelWorldCamera, &mut Transform)>,
) {
    let switched_stage = switches.read().last().map(|ev| ev.0);
    let restarted = restarts.read().next().is_some();
    let retried_checkpoint = retries.read().next().is_some();
    if switched_stage.is_some() || restarted || retried_checkpoint {
        let base_spawn = if let Some(st) = switched_stage {
            if st == campaign.active_stage {
                campaign.active_default_spawn()
            } else {
                st.default_spawn()
            }
        } else if retried_checkpoint
            && checkpoint.0 != crate::player::DEFAULT_PLAYER_SPAWN
            && checkpoint.0.distance_squared(spawn_point.0) > 1.0
        {
            checkpoint.0
        } else if spawn_point.0 == crate::player::DEFAULT_PLAYER_SPAWN {
            campaign.active_default_spawn()
        } else {
            spawn_point.0
        };
        let snap = base_spawn + Vec2::new(50.0, 26.0);
        shake.trauma = 0.0;
        for (mut cam, mut transform) in &mut cameras {
            cam.smooth_pos = snap;
            cam.look_ahead = Vec2::ZERO;
            transform.translation.x = snap.x.round();
            transform.translation.y = snap.y.round();
        }
        return;
    }
    if matches!(*state.get(), AppState::Paused | AppState::GameOver) {
        return;
    }
    let Ok(body) = players.single() else {
        return;
    };
    let dt = time.delta_secs();

    shake.trauma = (shake.trauma - dt * 3.2).max(0.0);
    shake.phase += dt * 68.0;
    let shake_mag = shake.trauma * shake.trauma * 10.0;
    let shake_offset = if shake_mag > 0.05 {
        let dir = shake.direction.normalize_or(Vec2::X);
        let perp = Vec2::new(-dir.y, dir.x);
        dir * (shake.phase.sin() * shake_mag) + perp * ((shake.phase * 1.43).cos() * shake_mag * 0.45)
    } else {
        Vec2::ZERO
    };

    for (mut cam, mut transform) in &mut cameras {
        let target = if let Some(arena_center) = enc_status.camera_lock_center {
            // Frame the locked Ambush Arena / Boss Sanctum tightly so both gates and foes stay visible!
            let player_bias = body.position + Vec2::new(0.0, 22.0);
            arena_center.lerp(player_bias, 0.22)
        } else {
            let target_ahead = Vec2::new(
                (body.velocity.x * 0.22).clamp(-96.0, 118.0),
                (body.velocity.y * 0.08).clamp(-32.0, 48.0),
            );
            let ahead_blend = (dt * 4.5).min(1.0);
            cam.look_ahead = cam.look_ahead.lerp(target_ahead, ahead_blend);
            body.position + Vec2::new(0.0, 26.0) + cam.look_ahead
        };

        let follow_blend = (dt * 7.5).min(1.0);
        cam.smooth_pos = cam.smooth_pos.lerp(target, follow_blend);

        transform.translation.x = (cam.smooth_pos.x + shake_offset.x).round();
        transform.translation.y = (cam.smooth_pos.y + shake_offset.y).round();
    }
}

/// Scrolls multi-layer pixel-art Foundry parallax tiles seamlessly around `PixelWorldCamera`.
fn update_parallax_backdrop(
    cameras: Query<&Transform, (With<PixelWorldCamera>, Without<ParallaxLayer>)>,
    mut layers: Query<(&ParallaxLayer, &mut Transform)>,
) {
    let Ok(cam_tf) = cameras.single() else {
        return;
    };
    let cam_x = cam_tf.translation.x;
    let cam_y = cam_tf.translation.y;

    for (layer, mut tf) in &mut layers {
        let scroll_x = (cam_x * layer.factor_x).rem_euclid(layer.tile_width);
        let tile_x = cam_x - scroll_x + (layer.tile_index as f32) * layer.tile_width;
        let tile_y = cam_y - (cam_y * layer.factor_y).clamp(-48.0, 48.0);
        tf.translation.x = tile_x.round();
        tf.translation.y = tile_y.round();
        tf.translation.z = layer.z;
    }
}

fn animate_hero_companion_light(
    time: Res<Time>,
    state: Res<State<AppState>>,
    players: Query<&KinematicBody, With<Player>>,
    mut lights: Query<(&mut HeroCompanionLight, &mut Transform)>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let anchor = players
        .single()
        .map(|b| b.position + Vec2::new(0.0, 12.0))
        .unwrap_or(Vec2::ZERO);

    for (mut orbit, mut transform) in &mut lights {
        orbit.angle += time.delta_secs() * 1.45;
        let x = anchor.x + orbit.angle.cos() * orbit.orbit_radius_x;
        let y = anchor.y + orbit.angle.sin() * orbit.orbit_radius_y;
        transform.translation.x = x.round();
        transform.translation.y = y.round();
    }
}

// ============================================================================
// Stage 4: AEGIS PRIME (*THE TEMPORAL FRACTURE*) Decorators & Live Visualizers
// ============================================================================

fn decorate_added_chrono_bells(
    mut commands: Commands,
    aegis: Res<AegisArtAssets>,
    added: Query<(Entity, &ChronoBell), Added<ChronoBell>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, bell) in &added {
        let sp = if let Some(ref img) = aegis.chrono_bell {
            Sprite {
                image: img.clone(),
                color: Color::linear_rgb(1.45, 1.45, 1.45),
                custom_size: Some(Vec2::new(28.0, 28.0)),
                ..default()
            }
        } else {
            Sprite {
                color: Color::linear_rgb(4.6, 3.6, 1.2),
                custom_size: Some(Vec2::new(20.0, 22.0)),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(bell.center.x, bell.center.y, 1.4),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    ChronoBellVisual { owner: entity },
                    sp,
                    PointLight2d {
                        color: LinearRgba::new(1.0, 0.76, 0.30, 1.0),
                        intensity: 2.2,
                        radius: 155.0,
                        height: 24.0,
                        falloff: 1.4,
                    },
                    Transform::from_xyz(0.0, 0.0, 0.1),
                    world_layer.clone(),
                ));
            });
    }
}

fn decorate_added_gravity_flip_gates(
    mut commands: Commands,
    added: Query<(Entity, &GravityFlipGate), Added<GravityFlipGate>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, gate) in &added {
        let size = gate.half_extents * 2.0;
        let is_invert = gate.target_sign < 0.0;
        let base_col = if is_invert {
            Color::linear_rgba(4.8, 1.25, 0.45, 0.30)
        } else {
            Color::linear_rgba(0.45, 3.6, 4.8, 0.30)
        };
        commands
            .entity(entity)
            .insert((
                Sprite {
                    color: base_col,
                    custom_size: Some(size),
                    ..default()
                },
                PointLight2d {
                    color: if is_invert {
                        LinearRgba::new(1.0, 0.38, 0.22, 1.0)
                    } else {
                        LinearRgba::new(0.28, 0.90, 1.0, 1.0)
                    },
                    intensity: 1.9,
                    radius: size.x.max(size.y).clamp(110.0, 220.0),
                    height: 24.0,
                    falloff: 1.5,
                },
                Transform::from_xyz(gate.center.x, gate.center.y, -2.2),
                world_layer.clone(),
            ))
            .with_children(|parent| {
                // Crisp crimson-gold energy border bars + animated directional chevrons!
                for sy in [-1.0_f32, 1.0_f32] {
                    parent.spawn((
                        Sprite {
                            color: if is_invert {
                                Color::linear_rgb(5.4, 1.6, 0.55)
                            } else {
                                Color::linear_rgb(0.45, 4.2, 5.4)
                            },
                            custom_size: Some(Vec2::new(size.x, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, sy * (gate.half_extents.y - 1.5), 0.2),
                        world_layer.clone(),
                    ));
                }
                for i in 0..5u32 {
                    parent.spawn((
                        GravityFlipGateChevron {
                            owner: entity,
                            index: i,
                        },
                        Sprite {
                            color: Color::linear_rgba(5.6, 4.2, 1.2, 0.85),
                            custom_size: Some(Vec2::new(12.0, 2.5)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.0, 0.3),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

fn decorate_added_low_g_zones(
    mut commands: Commands,
    added: Query<(Entity, &LowGZone), Added<LowGZone>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, zone) in &added {
        let size = zone.half_extents * 2.0;
        commands
            .entity(entity)
            .insert((
                Sprite {
                    color: Color::srgba(0.68, 0.42, 0.92, 0.07),
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(zone.center.x, zone.center.y, -3.4),
                world_layer.clone(),
            ))
            .with_children(|parent| {
                for sy in [-1.0_f32, 1.0_f32] {
                    parent.spawn((
                        Sprite {
                            color: Color::linear_rgba(3.6, 2.6, 0.85, 0.55),
                            custom_size: Some(Vec2::new(size.x, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, sy * zone.half_extents.y, 0.1),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

fn decorate_added_singularity_wells(
    mut commands: Commands,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &SingularityWell), Added<SingularityWell>>,
) {
    use palette::hazard;

    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, well) in &added {
        // Hazard palette (violet-to-crimson body + crisp magenta rim), never Levy's orange Nova.
        let vortex_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 1.0, 1.25),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: hazard::VORTEX_BODY,
                color_b: hazard::VORTEX_CORE,
            },
        });
        // Even whole-pixel diameter so the pixel-snapped rim ring lands on the world pixel grid.
        let diam = ((well.radius * 0.78).clamp(52.0, 128.0) * 0.5).round() * 2.0;
        let rim_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CRISP_RING, 0.0, 1.0, 1.0),
                params1: Vec4::new(diam, hazard::RIM_THICKNESS_PX, 0.0, 1.0),
                color_a: hazard::RIM,
                color_b: hazard::KEYLINE,
            },
        });
        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(well.center.x, well.center.y, -1.5),
                Visibility::default(),
                PointLight2d {
                    color: palette::linear_light(hazard::LIGHT),
                    intensity: 2.5,
                    radius: well.radius.clamp(120.0, 260.0),
                    height: 26.0,
                    falloff: 1.4,
                },
            ))
            .with_children(|parent| {
                // Dark singularity event-horizon core
                parent.spawn((
                    Sprite {
                        color: hazard::EVENT_HORIZON,
                        custom_size: Some(Vec2::splat(18.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.3)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
                    world_layer.clone(),
                ));
                // GPU-shader swirling violet-to-crimson accretion vortex!
                parent.spawn((
                    AnimatedVfxEnergy {
                        phase_offset: well.center.x * 0.02,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(vortex_mat),
                    Transform::from_xyz(0.0, 0.0, 0.1).with_scale(Vec3::new(diam, diam, 1.0)),
                    world_layer.clone(),
                ));
                // Crisp, bright, pixel-snapped "danger zone" rim ring around the vortex.
                parent.spawn((
                    SingularityWellRim { owner: entity },
                    AnimatedVfxEnergy {
                        phase_offset: well.center.x * 0.02,
                    },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(rim_mat),
                    Transform::from_xyz(0.0, 0.0, 0.35).with_scale(Vec3::new(diam, diam, 1.0)),
                    world_layer.clone(),
                ));
                for r in 0..3u32 {
                    parent.spawn((
                        SingularityWellVisual {
                            owner: entity,
                            ring_idx: r,
                        },
                        Sprite {
                            color: palette::linear_color(hazard_ring_color(r, false, false)),
                            custom_size: Some(Vec2::new(26.0 + r as f32 * 12.0, 2.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 0.0, 0.25),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

/// Hazard well orbiting shard colour for ring `ring_idx` in its idle / surging / flaring state.
fn hazard_ring_color(ring_idx: u32, surging: bool, flaring: bool) -> Vec4 {
    use palette::hazard;
    if flaring {
        if ring_idx == 0 {
            hazard::RIM.with_w(0.96)
        } else {
            hazard::RING_FLARE_CYAN
        }
    } else if surging {
        hazard::RING_SURGE
    } else if ring_idx == 0 {
        hazard::RING_CRIMSON
    } else {
        hazard::RING_VIOLET
    }
}

fn decorate_added_singularity_nova_orbs(
    mut commands: Commands,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &SingularityNovaOrb), Added<SingularityNovaOrb>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, _orb) in &added {
        let orb_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 1.0, 1.45),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: palette::nova::ORB_BODY,
                color_b: palette::nova::ORB_CORE,
            },
        });
        commands
            .entity(entity)
            .insert((
                PointLight2d {
                    color: palette::linear_light(palette::nova::LIGHT),
                    intensity: 3.4,
                    radius: 195.0,
                    height: 24.0,
                    falloff: 1.35,
                },
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    SingularityNovaVisual { owner: entity },
                    AnimatedVfxEnergy { phase_offset: 0.0 },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(orb_mat),
                    Transform::from_xyz(0.0, 0.0, 0.2).with_scale(Vec3::new(44.0, 44.0, 1.0)),
                    world_layer.clone(),
                ));
                parent.spawn((
                    Sprite {
                        color: palette::nova::NUCLEUS,
                        custom_size: Some(Vec2::splat(12.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.35)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
                    world_layer.clone(),
                ));
            });
    }
}

fn decorate_added_boss_hologram_echoes(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    added: Query<(Entity, &BossHologramEcho), Added<BossHologramEcho>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, echo) in &added {
        let (pack, foot_offset_y) = match echo.source {
            EnemyArchetype::FoundryBoss => ("boss", 14.0_f32),
            EnemyArchetype::CryoBoss => ("borealis", 15.0_f32),
            EnemyArchetype::VoltBoss => ("vex9", 18.0_f32),
            _ => ("boss", 14.0_f32),
        };
        if let Some(baked) = load_baked_sprite_handles(
            &asset_server,
            &mut meshes,
            &mut sprite_materials,
            pack,
            "telegraph",
            OutlineTeam::Boss,
        ) {
            commands
                .entity(entity)
                .insert((
                    PointLight2d {
                        color: LinearRgba::new(1.0, 0.42, 0.24, 1.0),
                        intensity: 2.2,
                        radius: 170.0,
                        height: 30.0,
                        falloff: 1.4,
                    },
                    Visibility::default(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new(format!("BossHologramVisual_{pack}")),
                        BossHologramVisual {
                            owner: entity,
                            foot_offset_y,
                        },
                        baked.animator,
                        Mesh2d(baked.mesh),
                        MeshMaterial2d(baked.material),
                        Transform::from_xyz(0.0, foot_offset_y, 2.2),
                        world_layer.clone(),
                    ));
                });
        }
    }
}

/// Live Two-Eras Platform & Wireframe Renderer (`STAGE4_SPEC.md` Section 1):
/// Active-era platforms render at `100%` opacity; inactive-era platforms drop to `22%` ghost
/// opacity with a crisp dashed wireframe outline so the player always reads both eras cleanly!
#[allow(clippy::type_complexity)]
fn update_temporal_phase_visuals(
    time: Res<Time>,
    world_era: Res<WorldEra>,
    mut phase_sprites: Query<
        (&PhaseEraVisual, &mut Sprite),
        (Without<PhaseEraWireframe>, Without<EraShiftFlashOverlay>),
    >,
    mut wireframes: Query<
        (&PhaseEraWireframe, &mut Sprite),
        (Without<PhaseEraVisual>, Without<EraShiftFlashOverlay>),
    >,
    mut flashes: Query<
        &mut Sprite,
        (
            With<EraShiftFlashOverlay>,
            Without<PhaseEraVisual>,
            Without<PhaseEraWireframe>,
        ),
    >,
) {
    let active = world_era.active;
    let ghost_pulse = 0.20 + 0.04 * (time.elapsed_secs() * 5.0).sin();

    for (vis, mut sprite) in &mut phase_sprites {
        if vis.era.is_solid_in(active) {
            sprite.color = vis.active_color;
        } else {
            let mut ghost = vis.active_color;
            ghost.set_alpha(ghost_pulse);
            sprite.color = ghost;
        }
    }

    let dash_pulse = 0.65 + 0.22 * (time.elapsed_secs() * 6.5).sin();
    for (wire, mut sprite) in &mut wireframes {
        if wire.era.is_solid_in(active) {
            sprite.color.set_alpha(0.0);
        } else {
            let mut c = wire.dash_color;
            c.set_alpha(dash_pulse);
            sprite.color = c;
        }
    }

    // Crisp 3-frame chromatic era-shift screen flash!
    for mut flash_sp in &mut flashes {
        if world_era.shift_flash_timer > 0.0 {
            let frac = (world_era.shift_flash_timer / 0.06).clamp(0.0, 1.0);
            flash_sp.color = match active {
                WorldEraKind::Era2085 => Color::srgba(0.98, 0.34, 0.22, 0.28 * frac),
                WorldEraKind::Era1700 => Color::srgba(0.32, 0.90, 0.96, 0.28 * frac),
            };
        } else {
            flash_sp.color.set_alpha(0.0);
        }
    }
}

/// Animates Stage 4 Chrono Bells, Gravity Flip Gates, hazard Singularity Wells (violet-to-crimson
/// with a crisp magenta rim), Singularity Nova orbs, and THE ARCHITECT's floating crimson-gold halo!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_stage4_mechanic_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    world_era: Res<WorldEra>,
    bells: Query<&ChronoBell>,
    gates: Query<&GravityFlipGate>,
    mut wells: Query<(&SingularityWell, Option<&mut PointLight2d>), Without<ChronoBellVisual>>,
    novas: Query<&SingularityNovaOrb>,
    mut bell_vis: Query<
        (&ChronoBellVisual, &mut Transform, &mut PointLight2d),
        (
            Without<SingularityWell>,
            Without<GravityFlipGateChevron>,
            Without<SingularityWellVisual>,
            Without<SingularityNovaVisual>,
            Without<ArchitectHaloVisual>,
        ),
    >,
    mut gate_chevrons: Query<
        (&GravityFlipGateChevron, &mut Transform, &mut Sprite),
        (
            Without<ChronoBellVisual>,
            Without<SingularityWellVisual>,
            Without<SingularityNovaVisual>,
            Without<ArchitectHaloVisual>,
        ),
    >,
    mut well_vis: Query<
        (&SingularityWellVisual, &mut Transform, &mut Sprite),
        (
            Without<ChronoBellVisual>,
            Without<GravityFlipGateChevron>,
            Without<SingularityNovaVisual>,
            Without<ArchitectHaloVisual>,
        ),
    >,
    mut nova_vis: Query<
        (&SingularityNovaVisual, &mut Transform),
        (
            Without<ChronoBellVisual>,
            Without<GravityFlipGateChevron>,
            Without<SingularityWellVisual>,
            Without<ArchitectHaloVisual>,
        ),
    >,
    mut halos: Query<
        &mut Transform,
        (
            With<ArchitectHaloVisual>,
            Without<ChronoBellVisual>,
            Without<GravityFlipGateChevron>,
            Without<SingularityWellVisual>,
            Without<SingularityNovaVisual>,
        ),
    >,
    well_rims: Query<(&SingularityWellRim, &MeshMaterial2d<VfxEnergyMaterial>)>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
) {
    use palette::hazard;

    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();

    for (vis, mut tf, mut light) in &mut bell_vis {
        let Ok(bell) = bells.get(vis.owner) else {
            continue;
        };
        let bob = (t * 3.8 + bell.center.x * 0.02).sin() * 3.0;
        let ring_sway = if bell.ring_anim_timer > 0.0 {
            (t * 48.0).sin() * 0.42 * (bell.ring_anim_timer / 0.45).clamp(0.0, 1.0)
        } else {
            (t * 2.1).sin() * 0.06
        };
        tf.translation.y = bob.round();
        tf.rotation = Quat::from_rotation_z(ring_sway);
        light.color = match world_era.active {
            WorldEraKind::Era2085 => LinearRgba::new(1.0, 0.46, 0.25, 1.0),
            WorldEraKind::Era1700 => LinearRgba::new(0.32, 0.92, 1.0, 1.0),
        };
        light.intensity = if bell.ring_anim_timer > 0.0 { 4.2 } else { 2.0 };
    }

    for (chev, mut tf, mut sp) in &mut gate_chevrons {
        let Ok(gate) = gates.get(chev.owner) else {
            continue;
        };
        let lane = ((chev.index as f32 + 0.5) / 5.0) - 0.5;
        let progress = (t * 1.9 + chev.index as f32 * 0.25).fract();
        let dir = if gate.target_sign < 0.0 { 1.0 } else { -1.0 };
        tf.translation.x = (lane * gate.half_extents.x * 1.6).round();
        tf.translation.y = ((progress - 0.5) * 1.7 * gate.half_extents.y * dir).round();
        let fade = (1.0 - (progress - 0.5).abs() * 2.0).clamp(0.0, 1.0);
        sp.color.set_alpha(fade * 0.9);
    }

    for (well, light_opt) in &mut wells {
        if let Some(mut light) = light_opt {
            if well.flare_timer > 0.0 {
                let flare = (well.flare_timer / 0.55).clamp(0.0, 1.0);
                light.color = palette::linear_light(hazard::LIGHT.lerp(hazard::LIGHT_HOT, flare));
                light.intensity = 2.8 + 3.2 * flare;
            } else if well.surge_timer > 0.0 {
                let pulse = 0.5 + 0.5 * (t * 20.0).sin();
                light.color =
                    palette::linear_light(hazard::LIGHT_SURGE.lerp(hazard::LIGHT_HOT, 0.5 * pulse));
                light.intensity = 3.2 + 1.2 * pulse;
            } else {
                light.color = palette::linear_light(hazard::LIGHT);
                light.intensity = 2.5;
            }
        }
    }

    // Crisp danger rim: flashes Rift cyan when Levy strikes the orb, throbs while surging.
    for (rim, mat_handle) in &well_rims {
        let Ok((well, _)) = wells.get(rim.owner) else {
            continue;
        };
        let (color, intensity) = if well.flare_timer > 0.0 {
            (hazard::RIM_FLARE, 1.4)
        } else if well.surge_timer > 0.0 {
            (hazard::RIM, 1.15 + 0.25 * (0.5 + 0.5 * (t * 20.0).sin()))
        } else {
            (hazard::RIM, 1.0)
        };
        if let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) {
            mat.data.color_a = color;
            mat.data.params0.w = intensity;
        }
    }

    for (vis, mut tf, mut sp) in &mut well_vis {
        let Ok((well, _)) = wells.get(vis.owner) else {
            continue;
        };
        let surge_boost = if well.flare_timer > 0.0 {
            2.8
        } else if well.surge_timer > 0.0 {
            1.85
        } else {
            1.0
        };
        let speed = (2.6 + vis.ring_idx as f32 * 1.4) * surge_boost;
        let dir = if vis.ring_idx % 2 == 0 { 1.0 } else { -1.0 };
        tf.rotation = Quat::from_rotation_z(t * speed * dir);
        let scale_mult = if well.flare_timer > 0.0 {
            1.0 + 0.48 * (well.flare_timer / 0.55).clamp(0.0, 1.0)
        } else if well.surge_timer > 0.0 {
            1.18 + 0.08 * (t * 22.0).sin()
        } else {
            1.0
        };
        tf.scale = Vec3::new(scale_mult, scale_mult, 1.0);
        sp.color = palette::linear_color(hazard_ring_color(
            vis.ring_idx,
            well.surge_timer > 0.0,
            well.flare_timer > 0.0,
        ));
    }

    for (vis, mut tf) in &mut nova_vis {
        let Ok(orb) = novas.get(vis.owner) else {
            continue;
        };
        let progress = 1.0 - (orb.pull_timer / 0.65).clamp(0.0, 1.0);
        let pulse = (t * 24.0).sin() * 3.5;
        let sz = 44.0 + progress * 34.0 + pulse;
        tf.scale = Vec3::new(sz, sz, 1.0);
        tf.rotation = Quat::from_rotation_z(t * 8.5);
    }

    for mut halo_tf in &mut halos {
        halo_tf.rotation *= Quat::from_rotation_z(time.delta_secs() * 1.15);
    }
}

/// Drives translucent crimson-gold animations on Architect Phase 2 [`BossHologramEcho`] cameos!
fn update_boss_hologram_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    echoes: Query<&BossHologramEcho>,
    mut visuals: Query<(
        &BossHologramVisual,
        &mut SpriteSheetAnimator,
        &mut Transform,
        &MeshMaterial2d<SpriteLitMaterial>,
    )>,
    mut materials: ResMut<Assets<SpriteLitMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();
    let shimmer = 0.5 + 0.5 * (time.elapsed_secs() * 26.0).sin();

    for (vis, mut animator, mut tf, mat_handle) in &mut visuals {
        let Ok(echo) = echoes.get(vis.owner) else {
            continue;
        };
        animator.flip_x = echo.facing < 0.0;
        let clip = if !echo.attack_fired {
            "telegraph"
        } else {
            match echo.source {
                EnemyArchetype::FoundryBoss => "down_special",
                EnemyArchetype::CryoBoss => "neutral_special",
                EnemyArchetype::VoltBoss => "side_special",
                _ => "f_smash",
            }
        };
        animator.play(clip);
        animator.tick(dt);
        tf.translation.y = vis.foot_offset_y;

        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            let fade = (echo.lifetime / 0.35).clamp(0.0, 1.0);
            mat.data.tint = Vec4::new(
                1.85 + 0.45 * shimmer,
                0.76 + 0.22 * shimmer,
                0.42 + 0.14 * shimmer,
                0.66 * fade,
            );
            mat.data.fx_params.y = if echo.telegraph_timer > 0.0 {
                0.15 + 0.20 * shimmer
            } else {
                0.35
            };
        }
    }
}

#[derive(Component)]
struct ArchitectWarpVeil;

#[derive(Component, Debug, Clone, Copy)]
struct WarpStarStreak {
    lane_y: f32,
    base_speed: f32,
    phase: f32,
    length: f32,
}

#[derive(Component, Debug, Clone, Copy)]
struct WarpDebrisPiece {
    lane_y: f32,
    speed: f32,
    rot_speed: f32,
    phase: f32,
}

#[derive(Component)]
struct TransitLaneWarningVisual {
    owner: Entity,
}

#[derive(Component)]
struct TransitShuttleVisual {
    owner: Entity,
}

#[derive(Component)]
struct IcicleGlintVisual {
    owner: Entity,
}

#[derive(Component)]
struct IcicleSpearVisual;

#[derive(Component)]
struct Vex9DecoyVisual {
    owner: Entity,
}

/// Attaches the flashing amber telegraph lane strip + sleek high-speed Sky-Shuttle chassis
/// to every Stage 3 [`ArenaTransitHazard`]!
fn decorate_added_transit_hazards(
    mut commands: Commands,
    added: Query<(Entity, &ArenaTransitHazard), Added<ArenaTransitHazard>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, hazard) in &added {
        let span_w = (hazard.max_x - hazard.min_x).max(120.0);
        let mid_x = (hazard.min_x + hazard.max_x) * 0.5;
        commands.spawn((
            Name::new("TransitLaneWarningBeam"),
            StageWorldEntity,
            TransitLaneWarningVisual { owner: entity },
            Sprite {
                color: Color::srgba(1.0, 0.68, 0.12, 0.0),
                custom_size: Some(Vec2::new(span_w, 16.0)),
                ..default()
            },
            Transform::from_xyz(mid_x, hazard.lane_y, -2.0),
            world_layer.clone(),
        ));
        let sw = hazard.shuttle_half_size.x * 2.0;
        let sh = hazard.shuttle_half_size.y * 2.0;
        commands
            .spawn((
                Name::new("TransitSkyShuttleChassis"),
                StageWorldEntity,
                TransitShuttleVisual { owner: entity },
                Sprite {
                    color: Color::srgb(0.24, 0.28, 0.38),
                    custom_size: Some(Vec2::new(sw, sh)),
                    ..default()
                },
                Transform::from_xyz(hazard.min_x - 140.0, hazard.lane_y, 2.6),
                Visibility::Hidden,
                world_layer.clone(),
            ))
            .with_children(|p| {
                // Bright golden safety roof rail (clearly signals ridable top!)
                p.spawn((
                    Sprite {
                        color: Color::linear_rgb(4.4, 3.3, 0.7),
                        custom_size: Some(Vec2::new(sw - 6.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, sh * 0.5 - 1.5, 0.2),
                    world_layer.clone(),
                ));
                // Glowing electric-amber nose & thruster streak
                p.spawn((
                    Sprite {
                        color: Color::linear_rgb(5.2, 2.2, 0.45),
                        custom_size: Some(Vec2::new(sw + 14.0, 5.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, -2.0, -0.1),
                    world_layer.clone(),
                ));
            });
    }
}

/// Decorates Pass B Boss Arena Hazards: Borealis's [`BreakableIceWall`], [`FreezingFloorZone`],
/// [`FallingIcicle`], and VEX-9's translucent electric-violet [`Vex9DecoyClone`]!
#[allow(clippy::too_many_arguments)]
fn decorate_added_boss_arena_hazards(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    added_ice_walls: Query<(Entity, &BreakableIceWall), Added<BreakableIceWall>>,
    added_frost_zones: Query<(Entity, &FreezingFloorZone), Added<FreezingFloorZone>>,
    added_icicles: Query<(Entity, &FallingIcicle), Added<FallingIcicle>>,
    added_decoys: Query<(Entity, &Vex9DecoyClone), Added<Vex9DecoyClone>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    for (entity, wall) in &added_ice_walls {
        let size = wall.half_extents * 2.0;
        commands
            .entity(entity)
            .insert((
                Sprite {
                    color: Color::srgba(0.55, 0.88, 1.0, 0.92),
                    custom_size: Some(size),
                    ..default()
                },
                PointLight2d {
                    color: LinearRgba::new(0.32, 0.86, 1.0, 1.0),
                    intensity: 1.9,
                    radius: 115.0,
                    height: 24.0,
                    falloff: 1.5,
                },
                world_layer.clone(),
            ))
            .with_children(|p| {
                // Crystalline bright cyan inner ridge & jagged ice crown
                p.spawn((
                    Sprite {
                        color: Color::linear_rgba(0.85, 4.4, 6.0, 0.82),
                        custom_size: Some(Vec2::new(6.0, size.y - 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(-3.0, 0.0, 0.2),
                    world_layer.clone(),
                ));
                p.spawn((
                    Sprite {
                        color: Color::linear_rgba(2.2, 5.0, 6.2, 0.90),
                        custom_size: Some(Vec2::new(size.x + 2.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, wall.half_extents.y - 2.0, 0.3),
                    world_layer.clone(),
                ));
            });
    }

    for (entity, zone) in &added_frost_zones {
        let w = (zone.max_x - zone.min_x).max(40.0);
        commands
            .entity(entity)
            .insert((
                Sprite {
                    color: Color::linear_rgba(0.45, 3.6, 5.6, 0.52),
                    custom_size: Some(Vec2::new(w, 8.0)),
                    ..default()
                },
                world_layer.clone(),
            ))
            .with_children(|p| {
                p.spawn((
                    Sprite {
                        color: Color::linear_rgba(1.8, 5.0, 6.4, 0.82),
                        custom_size: Some(Vec2::new(w, 2.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 3.0, 0.1),
                    world_layer.clone(),
                ));
            });
    }

    for (entity, _icicle) in &added_icicles {
        commands.entity(entity).with_children(|p| {
            // Glinting diamond ceiling telegraph marker
            p.spawn((
                IcicleGlintVisual { owner: entity },
                Sprite {
                    color: Color::linear_rgba(1.2, 5.2, 6.6, 0.95),
                    custom_size: Some(Vec2::new(14.0, 14.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 0.2)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
                world_layer.clone(),
            ));
            // Razor-sharp descending ice spear
            p.spawn((
                IcicleSpearVisual,
                Sprite {
                    color: Color::linear_rgba(0.75, 4.4, 6.2, 0.96),
                    custom_size: Some(Vec2::new(10.0, 26.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, -8.0, 0.1),
                world_layer.clone(),
            ));
        });
    }

    for (entity, _decoy) in &added_decoys {
        if let Some(baked) = load_baked_sprite_handles(
            &asset_server,
            &mut meshes,
            &mut sprite_materials,
            "vex9",
            "telegraph",
            OutlineTeam::Boss,
        ) {
            commands
                .entity(entity)
                .insert(PointLight2d {
                    color: LinearRgba::new(0.76, 0.34, 1.0, 1.0),
                    intensity: 1.7,
                    radius: 120.0,
                    height: 24.0,
                    falloff: 1.5,
                })
                .with_children(|p| {
                    p.spawn((
                        Name::new("Vex9DecoySprite"),
                        Vex9DecoyVisual { owner: entity },
                        baked.animator,
                        Mesh2d(baked.mesh),
                        MeshMaterial2d(baked.material),
                        Transform::from_xyz(0.0, 18.0, 1.8),
                        world_layer.clone(),
                    ));
                });
        }
    }
}

/// Animates Pass B dynamic arena platforms (`CollapsingPlatform`, `DynamicBossPlatform`),
/// Stage 3 `ArenaTransitHazard` warning beams/shuttles, Borealis `FallingIcicle`s, and VEX-9 `Vex9DecoyClone`s!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_pass_b_arena_and_boss_visuals(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    collapsing_q: Query<(&CollapsingPlatform, &Children)>,
    dynamic_q: Query<(&DynamicBossPlatform, &Children)>,
    hazards_q: Query<&ArenaTransitHazard>,
    icicles_q: Query<&FallingIcicle>,
    decoys_q: Query<&Vex9DecoyClone>,
    mut child_sprites: Query<
        (&mut Sprite, &mut Transform),
        (
            Without<TransitLaneWarningVisual>,
            Without<TransitShuttleVisual>,
            Without<IcicleGlintVisual>,
            Without<IcicleSpearVisual>,
            Without<Vex9DecoyVisual>,
        ),
    >,
    mut transit_lanes: Query<
        (Entity, &TransitLaneWarningVisual, &mut Sprite),
        (
            Without<TransitShuttleVisual>,
            Without<IcicleGlintVisual>,
            Without<IcicleSpearVisual>,
        ),
    >,
    mut transit_shuttles: Query<
        (Entity, &TransitShuttleVisual, &mut Transform, &mut Visibility),
        (
            Without<TransitLaneWarningVisual>,
            Without<IcicleGlintVisual>,
            Without<IcicleSpearVisual>,
        ),
    >,
    mut icicle_glints: Query<
        (&IcicleGlintVisual, &mut Sprite, &mut Transform),
        (
            Without<TransitLaneWarningVisual>,
            Without<TransitShuttleVisual>,
            Without<IcicleSpearVisual>,
        ),
    >,
    mut decoy_visuals: Query<(
        &Vex9DecoyVisual,
        &mut SpriteSheetAnimator,
        &MeshMaterial2d<SpriteLitMaterial>,
    )>,
    mut materials: ResMut<Assets<SpriteLitMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let dt = time.delta_secs();
    let t = time.elapsed_secs();

    // 1. Stage 2 Collapsing Ice Ledges: jitter & white-cyan crack flash -> ghost fade when broken!
    for (ledge, children) in &collapsing_q {
        let shake_x = if ledge.is_cracking() {
            (t * 95.0).sin() * (1.2 + ledge.crack_progress() * 2.2)
        } else {
            0.0
        };
        let flash = 0.5 + 0.5 * (t * 36.0).sin();
        for child in children.iter() {
            if let Ok((mut sp, mut tf)) = child_sprites.get_mut(child) {
                match ledge.state {
                    CollapsingPlatformState::Intact => {
                        sp.color = Color::srgba(0.84, 0.96, 1.0, 1.0);
                        if tf.translation.x.abs() < 8.0 {
                            tf.translation.x = 0.0;
                        }
                    }
                    CollapsingPlatformState::Cracking { .. } => {
                        sp.color = Color::linear_rgba(
                            1.2 + flash * 3.0,
                            2.4 + flash * 2.8,
                            3.6 + flash * 2.6,
                            1.0,
                        );
                        if tf.translation.x.abs() < 8.0 {
                            tf.translation.x = shake_x;
                        }
                    }
                    CollapsingPlatformState::Broken { .. } => {
                        sp.color = Color::srgba(0.50, 0.84, 1.0, 0.14);
                        if tf.translation.x.abs() < 8.0 {
                            tf.translation.x = 0.0;
                        }
                    }
                }
            }
        }
    }

    // 2. Stage 4 Architect Dynamic Shifting Platforms: crisp 0.75s flickering wireframe warning!
    let flicker_on = ((t * 24.0) as u32).is_multiple_of(2);
    for (dyn_plat, children) in &dynamic_q {
        for child in children.iter() {
            if let Ok((mut sp, _)) = child_sprites.get_mut(child) {
                match dyn_plat.state {
                    DynamicPlatformPhase::Solid => {
                        sp.color = Color::srgba(0.98, 0.95, 0.88, 1.0);
                    }
                    DynamicPlatformPhase::TelegraphDespawn { .. } => {
                        sp.color = if flicker_on {
                            Color::linear_rgba(5.6, 1.6, 0.45, 0.95)
                        } else {
                            Color::srgba(0.95, 0.72, 0.25, 0.30)
                        };
                    }
                    DynamicPlatformPhase::PhasedOut { .. } => {
                        sp.color = Color::srgba(0.95, 0.42, 0.25, 0.14);
                    }
                }
            }
        }
    }

    // 3. Stage 3 ArenaTransitHazard lane warning & streaking Sky-Shuttle chassis
    let warn_pulse = 0.35 + 0.55 * (t * 22.0).sin().abs();
    for (vis_e, lane, mut sp) in &mut transit_lanes {
        let Ok(hazard) = hazards_q.get(lane.owner) else {
            commands.entity(vis_e).despawn();
            continue;
        };
        match hazard.phase {
            TransitHazardPhase::Telegraph { .. } => {
                sp.color = Color::linear_rgba(5.4, 2.6, 0.35, warn_pulse);
            }
            TransitHazardPhase::Sweeping { .. } => {
                sp.color = Color::linear_rgba(4.2, 1.6, 0.25, 0.22);
            }
            TransitHazardPhase::Idle { .. } => {
                sp.color = Color::srgba(1.0, 0.65, 0.12, 0.0);
            }
        }
    }
    for (vis_e, shuttle, mut tf, mut vis) in &mut transit_shuttles {
        let Ok(hazard) = hazards_q.get(shuttle.owner) else {
            commands.entity(vis_e).despawn();
            continue;
        };
        if let Some(sx) = hazard.shuttle_x() {
            *vis = Visibility::Visible;
            tf.translation.x = sx.round();
            tf.translation.y = hazard.lane_y.round();
            tf.scale.x = if hazard.dir < 0.0 { -1.0 } else { 1.0 };
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // 4. Borealis Ceiling Icicle glinting telegraph marker pulse
    let glint_pulse = 0.65 + 0.55 * (t * 32.0).sin().abs();
    for (glint, mut sp, mut tf) in &mut icicle_glints {
        if let Ok(icicle) = icicles_q.get(glint.owner) {
            if icicle.falling {
                sp.color.set_alpha(0.0);
            } else {
                sp.color = Color::linear_rgba(1.8, 5.4, 6.8, 0.92);
                tf.scale = Vec3::splat(glint_pulse);
            }
        }
    }

    // 5. VEX-9 translucent electric-violet Holographic Decoy Clones
    let shimmer = 0.5 + 0.5 * (t * 30.0).sin();
    for (vis, mut animator, mat_handle) in &mut decoy_visuals {
        let Ok(decoy) = decoys_q.get(vis.owner) else {
            continue;
        };
        animator.flip_x = decoy.facing < 0.0;
        animator.play(if decoy.slashed { "side_special" } else { "telegraph" });
        animator.tick(dt);
        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            let fade = (decoy.lifetime / 0.30).clamp(0.0, 1.0);
            mat.data.tint = Vec4::new(
                1.55 + 0.45 * shimmer,
                0.68 + 0.25 * shimmer,
                2.85 + 0.60 * shimmer,
                0.58 * fade,
            );
            mat.data.fx_params.y = 0.35 + 0.20 * shimmer;
        }
    }
}

/// Transitions Stage 4's Architect boss backdrop into a high-speed warping space-time starfield
/// & crimson-gold temporal tunnel with hurtling 1700s debris during Phases 2 (`< 65%`) & 3 (`< 25%`)!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_architect_warp_backdrop(
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    bosses: Query<(&EnemyFighter, &BossState)>,
    cameras: Query<&Transform, With<PixelWorldCamera>>,
    mut veils: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            With<ArchitectWarpVeil>,
            Without<PixelWorldCamera>,
            Without<WarpStarStreak>,
            Without<WarpDebrisPiece>,
        ),
    >,
    mut stars: Query<
        (&WarpStarStreak, &mut Transform, &mut Sprite, &mut Visibility),
        (
            Without<PixelWorldCamera>,
            Without<ArchitectWarpVeil>,
            Without<WarpDebrisPiece>,
        ),
    >,
    mut debris: Query<
        (&WarpDebrisPiece, &mut Transform, &mut Visibility),
        (
            Without<PixelWorldCamera>,
            Without<ArchitectWarpVeil>,
            Without<WarpStarStreak>,
        ),
    >,
) {
    if *state.get() == AppState::Paused || campaign.active_stage.art_stage() != StageId::Stage4AegisPrime {
        return;
    }
    let arch_phase = bosses
        .iter()
        .find(|(f, _)| f.archetype == EnemyArchetype::ArchitectBoss)
        .map_or(0, |(_, b)| b.phase);
    let warp_active = arch_phase >= 2;
    let Ok(cam_tf) = cameras.single() else {
        return;
    };
    let cam_x = cam_tf.translation.x;
    let cam_y = cam_tf.translation.y;
    let t = time.elapsed_secs();
    let speed_mult = if arch_phase >= 3 { 1.75 } else { 1.0 };

    for (mut tf, mut sp, mut vis) in &mut veils {
        if warp_active {
            *vis = Visibility::Visible;
            tf.translation.x = cam_x;
            tf.translation.y = cam_y;
            let pulse = 0.5 + 0.5 * (t * 4.5).sin();
            sp.color = if arch_phase >= 3 {
                Color::srgba(0.18 + 0.06 * pulse, 0.04, 0.08, 0.72)
            } else {
                Color::srgba(0.08, 0.03, 0.14 + 0.05 * pulse, 0.62)
            };
        } else {
            *vis = Visibility::Hidden;
        }
    }

    for (star, mut tf, mut sp, mut vis) in &mut stars {
        if warp_active {
            *vis = Visibility::Visible;
            let span = 760.0_f32;
            let sx = ((star.phase - t * star.base_speed * speed_mult).rem_euclid(span)) - span * 0.5;
            tf.translation.x = (cam_x + sx).round();
            tf.translation.y = (cam_y + star.lane_y).round();
            sp.custom_size = Some(Vec2::new(star.length * speed_mult, 2.0));
            sp.color = if arch_phase >= 3 {
                Color::linear_rgba(5.6, 2.2, 0.85, 0.90)
            } else {
                Color::linear_rgba(4.4, 3.6, 1.8, 0.80)
            };
        } else {
            *vis = Visibility::Hidden;
        }
    }

    for (piece, mut tf, mut vis) in &mut debris {
        if warp_active {
            *vis = Visibility::Visible;
            let span = 780.0_f32;
            let dx = ((piece.phase - t * piece.speed * speed_mult).rem_euclid(span)) - span * 0.5;
            let bob = (t * 2.4 + piece.phase).sin() * 14.0;
            tf.translation.x = (cam_x + dx).round();
            tf.translation.y = (cam_y + piece.lane_y + bob).round();
            tf.rotation = Quat::from_rotation_z(t * piece.rot_speed * speed_mult + piece.phase);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Decorates Stage 2 parked [`SnowmobileSpawn`] staging pads, [`SnowmobileDismountZone`]
/// cliff-kicker jump markers, and flying unmanned [`RunawaySnowmobile`] projectiles.
#[allow(clippy::type_complexity)]
fn decorate_added_snowmobile_entities(
    mut commands: Commands,
    cryo: Res<CryoArtAssets>,
    added_spawns: Query<(Entity, &SnowmobileSpawn), Added<SnowmobileSpawn>>,
    added_dismounts: Query<(Entity, &SnowmobileDismountZone), Added<SnowmobileDismountZone>>,
    added_runaways: Query<(Entity, &RunawaySnowmobile), Added<RunawaySnowmobile>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);

    for (entity, spawn) in &added_spawns {
        let sled_sp = if let Some(ref img) = cryo.snowmobile {
            Sprite {
                image: img.clone(),
                custom_size: Some(Vec2::new(72.0, 34.0)),
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgb(0.86, 0.94, 1.0),
                custom_size: Some(Vec2::new(64.0, 24.0)),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                SnowmobileSpawnVisual { owner: entity },
                sled_sp,
                Transform::from_xyz(spawn.pos.x, spawn.pos.y + 17.0, 1.8),
                world_layer.clone(),
            ))
            .with_children(|parent| {
                // Staging pad glowing cyan/amber beacon strip beneath parked Snowmobile
                parent.spawn((
                    Sprite {
                        color: Color::linear_rgba(0.45, 4.0, 5.4, 0.85),
                        custom_size: Some(Vec2::new(78.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, -16.0, -0.2),
                    world_layer.clone(),
                ));
                parent.spawn((
                    PointLight2d {
                        color: LinearRgba::new(0.45, 0.92, 1.0, 1.0),
                        intensity: 1.85,
                        radius: 145.0,
                        height: 22.0,
                        falloff: 1.4,
                    },
                    Transform::from_xyz(8.0, 6.0, 0.1),
                ));
            });
    }

    for (entity, zone) in &added_dismounts {
        // Dramatic alpine cliff-kicker amber/cyan jump chevron signposts!
        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(zone.center.x, zone.center.y, 0.4),
                Visibility::default(),
            ))
            .with_children(|parent| {
                for i in 0..3 {
                    let off_y = -24.0 + i as f32 * 22.0;
                    parent.spawn((
                        Sprite {
                            color: Color::linear_rgba(5.2, 2.8, 0.45, 0.88),
                            custom_size: Some(Vec2::new(22.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, off_y, 0.1)
                            .with_rotation(Quat::from_rotation_z(0.55)),
                        world_layer.clone(),
                    ));
                }
            });
    }

    for (entity, sled) in &added_runaways {
        let sled_sp = if let Some(ref img) = cryo.snowmobile {
            Sprite {
                image: img.clone(),
                custom_size: Some(Vec2::new(72.0, 34.0)),
                ..default()
            }
        } else {
            Sprite {
                color: Color::linear_rgb(5.2, 2.4, 0.45),
                custom_size: Some(Vec2::new(64.0, 24.0)),
                ..default()
            }
        };
        commands
            .entity(entity)
            .insert((
                sled_sp,
                Transform::from_xyz(sled.pos.x, sled.pos.y, 2.5),
                world_layer.clone(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Sprite {
                        color: Color::linear_rgba(5.6, 2.4, 0.35, 0.96),
                        custom_size: Some(Vec2::new(34.0, 11.0)),
                        ..default()
                    },
                    Transform::from_xyz(-44.0, 0.0, -0.1),
                    world_layer.clone(),
                ));
                parent.spawn((
                    PointLight2d {
                        color: LinearRgba::new(1.0, 0.56, 0.18, 1.0),
                        intensity: 2.6,
                        radius: 170.0,
                        height: 24.0,
                        falloff: 1.3,
                    },
                    Transform::from_xyz(12.0, 2.0, 0.1),
                ));
            });
    }
}

/// Drives mounted 2085 Snowmobile sprite, active forward 2D headlight cone/light, Turbo Boost
/// exhaust flame, parked staging visibility, continuous snow-spray roostertail particles, and
/// crisp white alpine snow-kick puffs whenever Levy dashes/slides on Stage 2 snow!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_snowmobile_and_alpine_visuals(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    vfx: Res<VfxArtAssets>,
    mut spray: ResMut<SnowSprayTimer>,
    players: Query<(&KinematicBody, &SnowmobileRider), With<Player>>,
    spawns: Query<&SnowmobileSpawn>,
    mut spawn_vis: Query<
        (&SnowmobileSpawnVisual, &mut Visibility),
        (
            Without<SnowmobileRiderVisual>,
            Without<SnowmobileHeadlightCone>,
            Without<SnowmobileTurboFlame>,
        ),
    >,
    mut sled_vis: Query<
        &mut Visibility,
        (
            With<SnowmobileRiderVisual>,
            Without<SnowmobileSpawnVisual>,
            Without<SnowmobileHeadlightCone>,
            Without<SnowmobileTurboFlame>,
        ),
    >,
    mut cone_vis: Query<
        (&mut Visibility, &MeshMaterial2d<VfxEnergyMaterial>),
        (
            With<SnowmobileHeadlightCone>,
            Without<SnowmobileSpawnVisual>,
            Without<SnowmobileRiderVisual>,
            Without<SnowmobileTurboFlame>,
        ),
    >,
    mut headlight_lights: Query<&mut PointLight2d, With<SnowmobileHeadlightLight>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut flame_vis: Query<
        (&mut Visibility, &mut Sprite, &mut Transform),
        (
            With<SnowmobileTurboFlame>,
            Without<SnowmobileSpawnVisual>,
            Without<SnowmobileRiderVisual>,
            Without<SnowmobileHeadlightCone>,
        ),
    >,
) {
    if *state.get() == AppState::Paused {
        return;
    }

    // Hide parked SnowmobileSpawn sprite once Levy has mounted it
    for (marker, mut vis) in &mut spawn_vis {
        if let Ok(sp) = spawns.get(marker.owner) {
            *vis = if sp.mounted {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
        }
    }

    let Ok((body, rider)) = players.single() else {
        return;
    };

    let t = time.elapsed_secs();
    let mounted = rider.mounted;
    let boosting = rider.is_boosting();

    for mut vis in &mut sled_vis {
        *vis = if mounted {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (mut vis, mat_handle) in &mut cone_vis {
        *vis = if mounted {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if mounted && let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) {
            let flicker = 0.94 + 0.06 * (t * 28.0).sin();
            let lit = headlight_cone_material(boosting);
            mat.data.color_a = lit.data.color_a;
            mat.data.params0.w = lit.data.params0.w * flicker;
        }
    }
    for mut light in &mut headlight_lights {
        light.intensity = if mounted {
            if boosting { 2.85 } else { 2.35 }
        } else {
            0.0
        };
    }
    for (mut vis, mut sp, mut tf) in &mut flame_vis {
        if mounted {
            *vis = Visibility::Visible;
            let pulse = 0.78 + 0.22 * (t * 42.0).sin();
            if boosting {
                sp.color = if ((t * 32.0) as u32).is_multiple_of(2) {
                    Color::linear_rgba(5.6, 2.6, 0.45, 0.96)
                } else {
                    Color::linear_rgba(0.48, 4.4, 5.8, 0.96)
                };
                sp.custom_size = Some(Vec2::new(34.0 * pulse, 11.0));
                tf.translation.x = -48.0;
            } else {
                sp.color = Color::linear_rgba(0.45, 3.4, 5.2, 0.72);
                sp.custom_size = Some(Vec2::new(14.0 * pulse, 6.0));
                tf.translation.x = -39.0;
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }

    if *state.get() != AppState::Playing {
        return;
    }

    spray.timer -= time.delta_secs();
    if spray.timer > 0.0 {
        return;
    }

    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let speed = body.speed();
    let is_alpine = campaign.active_stage.art_stage() == StageId::Stage2Cryo;

    if mounted && body.state == MovementState::Grounded && speed >= 110.0 {
        // Continuous Snowmobile rear snow-spray roostertail + turbo exhaust sparks!
        spray.timer = if boosting { 0.028 } else { 0.042 };
        spray.seed = spray.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let jitter_y = ((spray.seed & 0xFF) as f32 / 255.0) * 60.0;
        let rear_pos = Vec2::new(body.position.x - 24.0, body.feet_y() + 4.0);
        for i in 0..2 {
            let puff_sz = if i == 0 { 11.0 } else { 7.0 };
            let sp = if let Some(ref img) = vfx.smoke_puff {
                Sprite {
                    image: img.clone(),
                    color: Color::srgba(0.96, 0.99, 1.0, 0.90),
                    custom_size: Some(Vec2::new(puff_sz, puff_sz)),
                    ..default()
                }
            } else {
                Sprite {
                    color: Color::srgba(0.96, 0.99, 1.0, 0.90),
                    custom_size: Some(Vec2::new(5.0, 5.0)),
                    ..default()
                }
            };
            commands.spawn((
                HitSpark {
                    velocity: Vec2::new(
                        -120.0 - speed * 0.25 - i as f32 * 45.0,
                        75.0 + jitter_y + i as f32 * 28.0,
                    ),
                    lifetime: 0.30,
                    max_lifetime: 0.30,
                },
                sp,
                Transform::from_xyz(rear_pos.x, rear_pos.y, 6.8),
                world_layer.clone(),
            ));
        }
        if boosting {
            commands.spawn((
                HitSpark {
                    velocity: Vec2::new(-240.0, 22.0 + (jitter_y - 30.0)),
                    lifetime: 0.18,
                    max_lifetime: 0.18,
                },
                Sprite {
                    color: Color::linear_rgb(5.2, 2.4, 0.4),
                    custom_size: Some(Vec2::new(7.0, 2.5)),
                    ..default()
                },
                Transform::from_xyz(body.position.x - 30.0, body.position.y - 2.0, 6.9),
                world_layer.clone(),
            ));
        }
    } else if !mounted && is_alpine && body.state == MovementState::Grounded && speed >= 155.0 {
        // Crisp white alpine snow-kick puffs whenever Levy dashes or slides across Stage 2 snow!
        spray.timer = 0.075;
        spray.seed = spray.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let back_dir = -body.facing;
        let kick_pos = Vec2::new(body.position.x + back_dir * 8.0, body.feet_y() + 3.0);
        let sp = if let Some(ref img) = vfx.smoke_puff {
            Sprite {
                image: img.clone(),
                color: Color::srgba(0.96, 0.99, 1.0, 0.88),
                custom_size: Some(Vec2::new(9.0, 9.0)),
                ..default()
            }
        } else {
            Sprite {
                color: Color::srgba(0.96, 0.99, 1.0, 0.88),
                custom_size: Some(Vec2::new(4.0, 4.0)),
                ..default()
            }
        };
        commands.spawn((
            HitSpark {
                velocity: Vec2::new(
                    back_dir * (65.0 + (spray.seed % 40) as f32),
                    38.0 + ((spray.seed >> 8) % 30) as f32,
                ),
                lifetime: 0.24,
                max_lifetime: 0.24,
            },
            sp,
            Transform::from_xyz(kick_pos.x, kick_pos.y, 6.5),
            world_layer,
        ));
    }
}

/// Decorates Stage 3 live platform [`LightningStrikeHazard`] columns with crackling electric-violet
/// telegraph sightlines, ground scorch spark rings, jagged sky-to-platform bolt segments, and HDR
/// flash lighting!
fn decorate_added_lightning_strikes(
    mut commands: Commands,
    added: Query<(Entity, &LightningStrikeHazard), Added<LightningStrikeHazard>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, hazard) in &added {
        commands
            .entity(entity)
            .insert((
                Transform::from_xyz(hazard.strike_pos.x, hazard.strike_pos.y, 6.2),
                Visibility::default(),
                PointLight2d {
                    color: LinearRgba::new(0.78, 0.56, 1.0, 1.0),
                    intensity: 0.0,
                    radius: 210.0,
                    height: 36.0,
                    falloff: 1.35,
                },
            ))
            .with_children(|parent| {
                // 1. Vertical crackling electric-violet/white telegraph sightline
                parent.spawn((
                    LightningStrikeVisual {
                        owner: entity,
                        role: LightningVisualRole::Sightline,
                    },
                    Sprite {
                        color: Color::linear_rgba(3.2, 1.8, 5.8, 0.0),
                        custom_size: Some(Vec2::new(6.0, hazard.column_height)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, hazard.column_height * 0.5, 0.1),
                    world_layer.clone(),
                ));
                // 2. Ground scorch spark ring right on the platform deck
                parent.spawn((
                    LightningStrikeVisual {
                        owner: entity,
                        role: LightningVisualRole::GroundRing,
                    },
                    Sprite {
                        color: Color::linear_rgba(4.4, 2.2, 6.0, 0.0),
                        custom_size: Some(Vec2::new(hazard.column_half_width * 2.0, 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 3.0, 0.2),
                    world_layer.clone(),
                ));
                // 3. 8 jagged sky-to-platform lightning bolt segments active during 0.18s strike!
                let seg_h = hazard.column_height / 8.0;
                for seg in 0..8u32 {
                    parent.spawn((
                        LightningStrikeVisual {
                            owner: entity,
                            role: LightningVisualRole::BoltSegment(seg),
                        },
                        Sprite {
                            color: Color::linear_rgba(5.6, 4.8, 6.4, 0.0),
                            custom_size: Some(Vec2::new(7.5, seg_h + 6.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, (seg as f32 + 0.5) * seg_h, 0.35),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

/// Animates Stage 3 live platform [`LightningStrikeHazard`] telegraphs (`0.65s`) and jagged bolts (`0.18s`).
#[allow(clippy::type_complexity)]
fn update_lightning_strike_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut hazards: Query<
        (&LightningStrikeHazard, Option<&mut PointLight2d>),
        Without<LightningStrikeVisual>,
    >,
    mut visuals: Query<
        (&LightningStrikeVisual, &mut Transform, &mut Sprite),
        Without<LightningStrikeHazard>,
    >,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();

    for (hazard, light_opt) in &mut hazards {
        if let Some(mut light) = light_opt {
            match hazard.phase() {
                LightningStrikePhase::Idle => {
                    light.intensity = 0.0;
                }
                LightningStrikePhase::Telegraph => {
                    let p = hazard.telegraph_progress();
                    let flicker = 0.55 + 0.45 * (t * 44.0).sin().abs();
                    light.color = LinearRgba::new(0.76, 0.44, 1.0, 1.0);
                    light.intensity = (0.7 + 1.8 * p) * flicker;
                }
                LightningStrikePhase::Striking => {
                    light.color = LinearRgba::new(0.95, 0.88, 1.0, 1.0);
                    light.intensity = 5.4;
                }
            }
        }
    }

    for (vis, mut tf, mut sp) in &mut visuals {
        let Ok((hazard, _)) = hazards.get(vis.owner) else {
            continue;
        };
        match (hazard.phase(), vis.role) {
            (LightningStrikePhase::Idle, _) => {
                sp.color.set_alpha(0.0);
            }
            (LightningStrikePhase::Telegraph, LightningVisualRole::Sightline) => {
                let p = hazard.telegraph_progress();
                let blink = 0.45 + 0.55 * (0.5 + 0.5 * (t * (26.0 + p * 36.0)).sin());
                let width = (14.0 - 10.5 * p).max(2.5);
                sp.custom_size = Some(Vec2::new(width, hazard.column_height));
                sp.color = if p > 0.72 {
                    Color::linear_rgba(5.2, 4.4, 6.2, (0.35 + 0.55 * p) * blink)
                } else {
                    Color::linear_rgba(3.4, 1.6, 5.8, (0.24 + 0.46 * p) * blink)
                };
                tf.translation.x = ((t * 58.0).sin() * (2.5 * (1.0 - p * 0.5))).round();
            }
            (LightningStrikePhase::Telegraph, LightningVisualRole::GroundRing) => {
                let p = hazard.telegraph_progress();
                let pulse = 0.75 + 0.25 * (t * 36.0).sin();
                let ring_w = hazard.column_half_width * (2.1 - 0.65 * p) * pulse;
                sp.custom_size = Some(Vec2::new(ring_w, 5.0 + 3.0 * p));
                sp.color = Color::linear_rgba(4.8, 2.6 + 2.2 * p, 6.2, 0.55 + 0.40 * p);
            }
            (LightningStrikePhase::Telegraph, LightningVisualRole::BoltSegment(_)) => {
                sp.color.set_alpha(0.0);
            }
            (LightningStrikePhase::Striking, LightningVisualRole::Sightline) => {
                sp.custom_size = Some(Vec2::new(hazard.column_half_width * 1.45, hazard.column_height));
                sp.color = Color::linear_rgba(4.2, 2.8, 6.0, 0.36);
                tf.translation.x = 0.0;
            }
            (LightningStrikePhase::Striking, LightningVisualRole::GroundRing) => {
                sp.custom_size = Some(Vec2::new(hazard.column_half_width * 2.5, 11.0));
                sp.color = Color::linear_rgba(6.0, 5.4, 6.4, 0.96);
            }
            (LightningStrikePhase::Striking, LightningVisualRole::BoltSegment(seg)) => {
                let seg_h = hazard.column_height / 8.0;
                let frame_seed = (t * 60.0).floor() + seg as f32 * 3.7 + hazard.strike_pos.x * 0.03;
                let jag_x = (frame_seed * 4.3).sin() * 11.0;
                let tilt = (frame_seed * 6.1).cos() * 0.28;
                tf.translation.x = jag_x.round();
                tf.translation.y = ((seg as f32 + 0.5) * seg_h).round();
                tf.rotation = Quat::from_rotation_z(tilt);
                let width = if seg % 2 == 0 { 8.5 } else { 6.0 };
                sp.custom_size = Some(Vec2::new(width, seg_h + 7.0));
                sp.color = if seg % 2 == 0 {
                    Color::linear_rgba(6.2, 5.8, 6.6, 0.98)
                } else {
                    Color::linear_rgba(3.8, 2.0, 6.4, 0.94)
                };
            }
        }
    }
}

/// Tracks Stage 3 distant forked sky-lightning silhouettes in deep parallax (`z = -18.5`, dimmed
/// behind foreground platforms) and flickers Stage 4's 1700s colonial opening streetlamp flame!
#[allow(clippy::type_complexity)]
fn update_stage3_sky_lightning_and_stage4_lamp(
    time: Res<Time>,
    state: Res<State<AppState>>,
    cameras: Query<&Transform, With<PixelWorldCamera>>,
    mut sky_bolts: Query<
        (&Stage3SkyLightningBolt, &mut Transform, &mut Sprite),
        (Without<PixelWorldCamera>, Without<Stage4OpeningLampFlame>),
    >,
    mut lamp_flames: Query<
        (&mut Sprite, &mut PointLight2d),
        (With<Stage4OpeningLampFlame>, Without<Stage3SkyLightningBolt>),
    >,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();

    if let Ok(cam_tf) = cameras.single() {
        let cam_x = cam_tf.translation.x;
        let cam_y = cam_tf.translation.y;
        for (bolt, mut tf, mut sp) in &mut sky_bolts {
            // Slight 0.08x parallax drift wrapped cleanly around camera view
            let parallax_x = (bolt.screen_offset_x - cam_x * 0.08 + 320.0).rem_euclid(640.0) - 320.0;
            tf.translation.x = (cam_x + parallax_x).round();
            tf.translation.y = (cam_y + bolt.y_offset).round();

            let cycle_t = (t + bolt.phase).rem_euclid(bolt.period);
            // Crisp double-flicker distant sky-lightning silhouette (dimmed max alpha <= 0.42)
            let flash = if cycle_t < 0.09 {
                1.0 - (cycle_t / 0.09)
            } else if (0.14..0.24).contains(&cycle_t) {
                (1.0 - (cycle_t - 0.14) / 0.10) * 0.85
            } else {
                0.0
            };
            let max_alpha = if bolt.is_branch { 0.28 } else { 0.42 };
            sp.color = Color::srgba(0.84, 0.76, 1.0, flash * max_alpha);
        }
    }

    for (mut sp, mut light) in &mut lamp_flames {
        let flicker = 0.84 + 0.16 * (t * 17.5).sin() * (t * 7.3).cos();
        sp.color = Color::linear_rgb(5.2 * flicker, 3.2 * flicker, 0.85 * flicker);
        light.intensity = 2.85 * flicker;
    }
}

/// Drives Stage 3 Lockdown Arena #2 (*High-Voltage Sky-Barge*, `x = 7340..8100`):
/// whips storm clouds, towering steel spire pylons, and electric speed-lines right-to-left across
/// the entire backdrop, roars rear afterburner jet thrusters, applies subtle engine deck vibration,
/// and streams wind/exhaust particles off the moving hull!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_stage3_sky_barge_fx(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<AppState>>,
    campaign: Res<CampaignState>,
    enc_status: Res<EncounterStatus>,
    mut exhaust_timer: ResMut<SkyBargeExhaustTimer>,
    mut shake: ResMut<CameraShake>,
    cameras: Query<&Transform, With<PixelWorldCamera>>,
    players: Query<&KinematicBody, With<Player>>,
    mut bg_items: Query<
        (&Stage3SkyBargeBackdrop, &mut Transform, &mut Sprite, &mut Visibility),
        (Without<PixelWorldCamera>, Without<Stage3SkyBargeThruster>),
    >,
    mut thrusters: Query<
        (&Stage3SkyBargeThruster, &mut Sprite, &mut PointLight2d),
        (Without<PixelWorldCamera>, Without<Stage3SkyBargeBackdrop>),
    >,
) {
    if *state.get() == AppState::Paused || campaign.active_stage.art_stage() != StageId::Stage3OrbitalSpire {
        return;
    }
    let Ok(cam_tf) = cameras.single() else {
        return;
    };
    let cam_x = cam_tf.translation.x;
    let cam_y = cam_tf.translation.y;
    let player_x = players.single().map_or(cam_x, |b| b.position.x);
    let on_barge = (7160.0..=8240.0).contains(&cam_x) || (7260.0..=8160.0).contains(&player_x);
    let lockdown_burn = on_barge && enc_status.active_title.is_some();
    let speed_mult = if lockdown_burn { 1.75 } else { 1.0 };
    let t = time.elapsed_secs();

    for (item, mut tf, mut sp, mut vis) in &mut bg_items {
        if on_barge {
            *vis = Visibility::Visible;
            let span = 820.0_f32 + item.width;
            let dx = ((item.phase - t * item.speed * speed_mult).rem_euclid(span)) - span * 0.5;
            tf.translation.x = (cam_x + dx).round();
            tf.translation.y = (cam_y + item.lane_y).round();
            match item.kind {
                SkyBargeLayerKind::SpeedStreak => {
                    if let Some(ref mut sz) = sp.custom_size {
                        sz.x = item.width * speed_mult;
                    }
                }
                SkyBargeLayerKind::StormCloud => {
                    let drift_y = (t * 1.8 + item.phase).sin() * 4.0;
                    tf.translation.y = (cam_y + item.lane_y + drift_y).round();
                }
                SkyBargeLayerKind::SpirePylon => {}
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }

    for (thruster, mut sp, mut light) in &mut thrusters {
        let flicker = 0.82 + 0.18 * (t * 42.0 + thruster.phase).sin().abs();
        let burn = if lockdown_burn { 1.38 } else { 1.0 };
        let len = thruster.base_len * burn * flicker;
        if thruster.horizontal {
            sp.custom_size = Some(Vec2::new(len, if lockdown_burn { 14.0 } else { 11.0 }));
            light.intensity = (if lockdown_burn { 4.8 } else { 3.1 }) * flicker;
        } else {
            sp.custom_size = Some(Vec2::new(22.0, len));
            light.intensity = (if lockdown_burn { 3.2 } else { 2.0 }) * flicker;
        }
    }

    if !on_barge || *state.get() != AppState::Playing {
        return;
    }

    // Subtle continuous jet-engine deck vibration while fighting aboard the speeding Sky-Barge!
    if (7320.0..=8120.0).contains(&player_x) {
        let min_tremor = if lockdown_burn { 0.085 } else { 0.042 };
        if shake.trauma < min_tremor {
            shake.trauma = min_tremor;
            shake.direction = Vec2::Y;
        }
    }

    // Stream glowing thruster exhaust & storm wind-trail particles leftward off the barge!
    exhaust_timer.0 -= time.delta_secs();
    if exhaust_timer.0 <= 0.0 {
        exhaust_timer.0 = if lockdown_burn { 0.045 } else { 0.08 };
        let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
        let jitter = (t * 31.0).sin() * 10.0;
        commands.spawn((
            HitSpark {
                velocity: Vec2::new(-460.0 * speed_mult, jitter * 2.5),
                lifetime: 0.24,
                max_lifetime: 0.24,
            },
            Sprite {
                color: if ((t * 20.0) as u32).is_multiple_of(2) {
                    Color::linear_rgba(0.65, 4.4, 6.0, 0.90)
                } else {
                    Color::linear_rgba(5.6, 2.8, 0.55, 0.88)
                },
                custom_size: Some(Vec2::new(16.0 * speed_mult, 3.0)),
                ..default()
            },
            Transform::from_xyz(7290.0, 314.0 + jitter, 2.2),
            world_layer.clone(),
        ));
        // Whipping storm-wind streak across the fighting deck
        let deck_y = 352.0 + ((t * 17.0).sin() * 0.5 + 0.5) * 165.0;
        commands.spawn((
            HitSpark {
                velocity: Vec2::new(-640.0 * speed_mult, -12.0),
                lifetime: 0.28,
                max_lifetime: 0.28,
            },
            Sprite {
                color: Color::srgba(0.84, 0.92, 1.0, 0.34),
                custom_size: Some(Vec2::new(28.0, 1.5)),
                ..default()
            },
            Transform::from_xyz(cam_x + 330.0, deck_y, 5.2),
            world_layer,
        ));
    }
}
