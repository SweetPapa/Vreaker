//! LDtk multi-stage level loading (`assets/levels/demo_gym.ldtk` & `assets/levels/cryo_conduit.ldtk`)
//! via `bevy_ecs_ldtk` with full entity hydration (solids, low-friction Mirror-Ice decks & slopes,
//! boost pads, spring launchers, drop-throughs, moving platforms, spike hazards, timed magma/cryo
//! vents, checkpoint beacons, collectibles, breakable bulkheads, wall turrets, progression enemies,
//! Lockdown Ambush Arenas, End Bosses Vulcanus & Borealis, and Blast Zones) plus clean stage
//! restart and Stage 1 <-> Stage 2 hot-swapping!

use bevy::prelude::*;
use bevy_ecs_ldtk::prelude::*;

use crate::combat::{
    BreakerWaveProjectile, BusterProjectile, DamagePercent, Hitbox, LastHitTelemetry,
    SingularityNovaOrb,
};
use crate::enemies::{
    ArenaScore, BlastZone, BlastZoneKoEvent, BossHologramEcho, BreakableIceWall, EncounterPhase,
    EnemyArchetype, EnemyFighter, FallingIcicle, FreezingFloorZone, LiftAmbushPlan, LiftAmbusher,
    LockdownEncounter, LockdownGate, PendingArcanePillar, PendingEnemyRespawn, TurretProjectile,
    Vex9DecoyClone, WallTurret, spawn_breakable_wall, spawn_stage_enemy_with_gravity,
    spawn_wall_turret,
};
use crate::physics::{
    ArenaTransitHazard, BoostPad, BreakableWall, CeilingSlab, CheckpointBeacon, ChronoBell,
    CollapsingPlatform, CollectibleItem, CollectibleKind, DynamicBossPlatform, ElevatorDeckChild,
    ElevatorShaft, GravityFlipGate, IceSurface, JumpPad, KinematicBody, LIFT_SHELF_WIDTH,
    LightningStrikeHazard, LoopSpline, LowGZone, MagRail, MovingPlatform, OneWayPlatform, PhaseEra,
    RiftGate, RunawaySnowmobile, SingularityWell, SlopeSegment, SnowmobileDismountZone,
    SnowmobileSpawn, SolidRect, SpikeHazard, TemporalPulseZone, TimedHazardBeam, WindZone,
};
use crate::player::{Player, PlayerSpawnPoint};
use crate::state::{
    ActMeta, AppState, CampaignState, CheckpointRetryEvent, StageId, StageRestartEvent,
    StageSwitchEvent, StageWorldEntity,
};

/// LDtk level pixel height & world-origin alignment matching both `demo_gym.ldtk` and `cryo_conduit.ldtk`.
pub const LDTK_LEVEL_HEIGHT: f32 = 1240.0;
pub const LDTK_ORIGIN_X: f32 = -360.0;
pub const LDTK_ORIGIN_Y: f32 = -260.0;

/// Marker identifying the active root [`LdtkWorldBundle`] entity so stage switching replaces it cleanly.
#[derive(Component, Debug, Default)]
pub struct ActiveLdtkWorldRoot;

/// Authoritative list of respawnable dynamic spawns parsed from the active LDtk level.
#[derive(Resource, Debug, Default, Clone)]
pub struct StageDynamicSpawns {
    pub enemies: Vec<(EnemyArchetype, Vec2, f32)>,
    pub turrets: Vec<(Vec2, f32)>,
    pub encounters: Vec<LockdownEncounter>,
    pub collectibles: Vec<(CollectibleKind, Vec2)>,
    pub breakable_walls: Vec<(Vec2, Vec2, f32)>,
}

/// Tracks which [`StageId`] is currently spawned into the ECS world.
#[derive(Resource, Debug, Default)]
struct LoadedLdtkStage(Option<(StageId, usize)>);

/// Ensures the player snaps cleanly onto the newly loaded stage's `PlayerSpawn` once its LDtk
/// tiles finish hydrating, preventing gravity drift during async asset load frames.
#[derive(Resource, Debug, Default)]
struct PendingStageSpawnSnap(bool);

/// Plugin wiring `bevy_ecs_ldtk` multi-stage level loading, hot-reload entity hydration,
/// stage switching (`Stage 1 <-> Stage 2`), and clean stage restart.
pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LevelSelection::index(0))
            .insert_resource(LdtkSettings {
                level_background: LevelBackground::Nonexistent,
                set_clear_color: SetClearColor::No,
                ..default()
            })
            .init_resource::<StageDynamicSpawns>()
            .init_resource::<LoadedLdtkStage>()
            .init_resource::<PendingStageSpawnSnap>()
            .add_systems(Startup, spawn_initial_ldtk_world)
            .add_systems(
                Update,
                (
                    handle_stage_switch,
                    hydrate_ldtk_entities,
                    handle_stage_restart,
                    handle_checkpoint_retry,
                    reset_lightning_and_singularities,
                    reset_lift_on_player_ko,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                return_lift_for_a_stranded_rider
                    .after(crate::physics::PhysicsSystems)
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Environment variable naming a compiled `.ldtk` (relative to `assets/`) to load in place of a
/// stage's own level, for playtesting levels from `tools/level_designer`.
pub const LEVEL_OVERRIDE_ENV: &str = "VB_LEVEL_OVERRIDE";
/// Stage number the override replaces (0 = the Prologue, 1-4); defaults to 1.
pub const LEVEL_OVERRIDE_STAGE_ENV: &str = "VB_LEVEL_OVERRIDE_STAGE";

/// The `.ldtk` asset path to load for `stage`, honoring a designer override.
pub fn stage_ldtk_path(
    stage: StageId,
    override_path: Option<&str>,
    override_stage: Option<&str>,
) -> String {
    let target_stage = override_stage
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(1);
    match override_path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(path) if stage.meta().number == target_stage => path.to_string(),
        _ => stage.ldtk_asset_path().to_string(),
    }
}

/// The `.ldtk` asset path for act `act` of `stage`. A designer override replaces the target
/// stage's first act.
pub fn act_ldtk_path(
    stage: StageId,
    act: usize,
    override_path: Option<&str>,
    override_stage: Option<&str>,
) -> String {
    if act == 0 {
        let path = stage_ldtk_path(stage, override_path, override_stage);
        if path != stage.ldtk_asset_path() {
            return path;
        }
    }
    stage.act(act).ldtk_path.to_string()
}

fn spawn_stage_ldtk_world(
    commands: &mut Commands,
    asset_server: &AssetServer,
    stage: StageId,
    act: usize,
) {
    let override_path = std::env::var(LEVEL_OVERRIDE_ENV).ok();
    let override_stage = std::env::var(LEVEL_OVERRIDE_STAGE_ENV).ok();
    let path = act_ldtk_path(stage, act, override_path.as_deref(), override_stage.as_deref());
    if path != stage.act(act).ldtk_path {
        info!("Level override: loading '{path}' for {stage:?}");
    }
    let ldtk_handle = asset_server.load(path).into();
    commands.spawn((
        Name::new(format!("LdtkWorld_{stage:?}")),
        ActiveLdtkWorldRoot,
        LdtkWorldBundle {
            ldtk_handle,
            ..default()
        },
    ));
}

fn spawn_initial_ldtk_world(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    mut spawn_point: ResMut<PlayerSpawnPoint>,
    mut loaded: ResMut<LoadedLdtkStage>,
    mut pending_snap: ResMut<PendingStageSpawnSnap>,
) {
    spawn_point.0 = campaign.active_default_spawn();
    spawn_stage_ldtk_world(
        &mut commands,
        &asset_server,
        campaign.active_stage,
        campaign.active_act(),
    );
    loaded.0 = Some((campaign.active_stage, campaign.active_act()));
    pending_snap.0 = true;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_stage_switch(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    mut switches: MessageReader<StageSwitchEvent>,
    mut loaded: ResMut<LoadedLdtkStage>,
    mut pending_snap: ResMut<PendingStageSpawnSnap>,
    mut dynamic_spawns: ResMut<StageDynamicSpawns>,
    mut telemetry: ResMut<LastHitTelemetry>,
    mut score: ResMut<ArenaScore>,
    mut spawn_point: ResMut<PlayerSpawnPoint>,
    ldtk_roots: Query<Entity, With<ActiveLdtkWorldRoot>>,
    cleanup_q: Query<
        Entity,
        Or<(
            Or<(
                With<StageWorldEntity>,
                With<SolidRect>,
                With<SlopeSegment>,
                With<OneWayPlatform>,
                With<MovingPlatform>,
                With<BoostPad>,
                With<JumpPad>,
                With<CheckpointBeacon>,
                With<LoopSpline>,
                With<SpikeHazard>,
                With<TimedHazardBeam>,
                With<BlastZone>,
            )>,
            Or<(
                With<EnemyFighter>,
                With<PendingEnemyRespawn>,
                With<PendingArcanePillar>,
                With<WallTurret>,
                With<TurretProjectile>,
                With<BusterProjectile>,
                With<BreakerWaveProjectile>,
                With<SingularityNovaOrb>,
                With<BossHologramEcho>,
                With<Hitbox>,
                With<LockdownGate>,
                With<LockdownEncounter>,
                With<CollectibleItem>,
                With<BreakableWall>,
            )>,
            Or<(
                With<BreakableIceWall>,
                With<FreezingFloorZone>,
                With<FallingIcicle>,
                With<Vex9DecoyClone>,
                With<SnowmobileSpawn>,
                With<SnowmobileDismountZone>,
                With<RunawaySnowmobile>,
                With<LightningStrikeHazard>,
            )>,
        )>,
    >,
) {
    let Some(target_stage) = switches.read().last().map(|ev| ev.0) else {
        return;
    };
    // The event names the zone; the campaign says which of its acts to load (a zone it has
    // not selected loads its original level, its last act).
    let target_act = if campaign.active_stage == target_stage {
        campaign.active_act()
    } else {
        target_stage.acts().len() - 1
    };
    if loaded.0 == Some((target_stage, target_act)) {
        return;
    }

    for root in &ldtk_roots {
        commands.entity(root).despawn();
    }
    for e in &cleanup_q {
        commands.entity(e).despawn();
    }

    *dynamic_spawns = StageDynamicSpawns::default();
    *telemetry = LastHitTelemetry::default();
    *score = ArenaScore::default();
    spawn_point.0 = target_stage.act(target_act).spawn;
    pending_snap.0 = true;

    spawn_stage_ldtk_world(&mut commands, &asset_server, target_stage, target_act);
    loaded.0 = Some((target_stage, target_act));
}

/// Converts an LDtk top-left rectangle `(px, width, height)` to Bevy world `(min, max)`.
pub fn ldtk_rect_to_bevy_min_max(entity: &EntityInstance) -> (Vec2, Vec2) {
    let min_x = entity.px.x as f32 + LDTK_ORIGIN_X;
    let max_x = (entity.px.x + entity.width) as f32 + LDTK_ORIGIN_X;
    let max_y = (LDTK_LEVEL_HEIGHT - entity.px.y as f32) + LDTK_ORIGIN_Y;
    let min_y = (LDTK_LEVEL_HEIGHT - (entity.px.y + entity.height) as f32) + LDTK_ORIGIN_Y;
    (Vec2::new(min_x, min_y), Vec2::new(max_x, max_y))
}

/// Converts an LDtk entity instance center into Bevy world coordinates.
pub fn ldtk_entity_center(entity: &EntityInstance) -> Vec2 {
    let (min, max) = ldtk_rect_to_bevy_min_max(entity);
    (min + max) * 0.5
}

fn float_field(entity: &EntityInstance, name: &str, default: f32) -> f32 {
    entity
        .get_float_field(name)
        .copied()
        .unwrap_or(default)
}

fn int_field(entity: &EntityInstance, name: &str, default: i32) -> i32 {
    entity.get_int_field(name).copied().unwrap_or(default)
}

fn bool_field(entity: &EntityInstance, name: &str, default: bool) -> bool {
    entity.get_bool_field(name).copied().unwrap_or(default)
}

fn string_field<'a>(entity: &'a EntityInstance, name: &'a str, default: &'a str) -> &'a str {
    entity
        .get_string_field(name)
        .map(String::as_str)
        .unwrap_or(default)
}

/// A lift's ambush roster from its LDtk fields: `wave1` / `wave2` list archetypes separated by
/// commas (`light,heavy`). `None` when both waves are empty, so the shaft keeps its stage's
/// original ambush.
pub fn lift_ambush_plan(title: &str, wave1: &str, wave2: &str) -> Option<LiftAmbushPlan> {
    let parse = |text: &str| -> Vec<EnemyArchetype> {
        text.split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(parse_archetype)
            .collect()
    };
    let waves = [parse(wave1), parse(wave2)];
    if waves.iter().all(Vec::is_empty) {
        return None;
    }
    let title = match title.trim() {
        "" => "ASCENT".to_string(),
        t => t.to_uppercase(),
    };
    Some(LiftAmbushPlan { title, waves })
}

fn parse_archetype(s: &str) -> EnemyArchetype {
    if s.eq_ignore_ascii_case("heavy") || s.eq_ignore_ascii_case("brawler") {
        EnemyArchetype::HeavyBrawler
    } else if s.eq_ignore_ascii_case("mage")
        || s.eq_ignore_ascii_case("arcanist")
        || s.eq_ignore_ascii_case("arcane")
    {
        EnemyArchetype::ArcaneZoner
    } else if s.eq_ignore_ascii_case("assassin") || s.eq_ignore_ascii_case("shadow") {
        EnemyArchetype::ShadowAssassin
    } else if s.eq_ignore_ascii_case("borealis") || s.eq_ignore_ascii_case("cryo_boss") {
        EnemyArchetype::CryoBoss
    } else if s.eq_ignore_ascii_case("vex9") || s.eq_ignore_ascii_case("volt_boss") {
        EnemyArchetype::VoltBoss
    } else if s.eq_ignore_ascii_case("architect") || s.eq_ignore_ascii_case("architect_boss") {
        EnemyArchetype::ArchitectBoss
    } else if s.eq_ignore_ascii_case("boss") || s.eq_ignore_ascii_case("vulcanus") {
        EnemyArchetype::FoundryBoss
    } else {
        EnemyArchetype::LightStriker
    }
}

/// Parses designer-authored encounter waves: waves separated by `|`, spawns by `;`, each spawn
/// `archetype@x,y` in world coordinates (e.g. `light@120,24;mage@400,90|heavy@260,24`).
/// Returns `None` if the text is empty or any spawn is malformed.
pub fn parse_encounter_waves(spec: &str) -> Option<Vec<Vec<(EnemyArchetype, Vec2)>>> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    let mut waves = Vec::new();
    for wave_text in spec.split('|') {
        let mut wave = Vec::new();
        for spawn_text in wave_text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (kind, pos) = spawn_text.split_once('@')?;
            let (x, y) = pos.split_once(',')?;
            let x: f32 = x.trim().parse().ok()?;
            let y: f32 = y.trim().parse().ok()?;
            wave.push((parse_archetype(kind.trim()), Vec2::new(x, y)));
        }
        if wave.is_empty() {
            return None;
        }
        waves.push(wave);
    }
    Some(waves)
}

fn parse_collectible_kind(s: &str) -> CollectibleKind {
    if s.eq_ignore_ascii_case("relic") || s.eq_ignore_ascii_case("secret_relic") {
        CollectibleKind::SecretRelic
    } else if s.eq_ignore_ascii_case("heal") || s.eq_ignore_ascii_case("canister") {
        CollectibleKind::HealCanister
    } else {
        CollectibleKind::EnergyCore
    }
}

/// Builds the scripted multi-wave enemy formations for each Lockdown Ambush / Boss Chamber.
fn build_encounter_waves(
    preset: &str,
    min_x: f32,
    max_x: f32,
    floor_y: f32,
) -> (bool, bool, Vec<Vec<(EnemyArchetype, Vec2)>>) {
    let cx = (min_x + max_x) * 0.5;
    match preset {
        "smelter_cage" => (
            false,
            true,
            vec![
                // Wave 1: Surround from left, right, and top Smash platforms!
                vec![
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 120.0, floor_y + 84.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 120.0, floor_y + 84.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 150.0)),
                ],
                // Wave 2: Heavy Brawler center drop + flanking Rogue & Arcanist!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 120.0, floor_y + 84.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 120.0, floor_y + 84.0)),
                ],
            ],
        ),
        "reactor_crucible" | "forge_gauntlet" => (
            false,
            true,
            vec![
                // Wave 1: High-intensity elite vanguard with corner spring-pad aerial play!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 125.0, floor_y + 92.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 125.0, floor_y + 152.0)),
                ],
                // Wave 2: Twin Assassins + Iron Brawler + Arcanist climax before the Citadel Approach!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx - 40.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 125.0, floor_y + 152.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 125.0, floor_y + 92.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx + 60.0, floor_y + 152.0)),
                ],
            ],
        ),
        "vulcanus_boss" => (
            true,
            false, // Right side is the solid Foundry Citadel fortress wall
            vec![vec![(
                EnemyArchetype::FoundryBoss,
                Vec2::new(max_x - 150.0, floor_y + 34.0),
            )]],
        ),
        "cryo_server_farm" => (
            false,
            true,
            vec![
                // Wave 1: High-mobility Cryo Server Ambush flanking the central icicle pit!
                vec![
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 115.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 115.0, floor_y + 24.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(min_x + 140.0, floor_y + 110.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(max_x - 140.0, floor_y + 110.0)),
                ],
                // Wave 2: Slag Enforcer + flanking Twin Phantoms + Apex Arc Weaver!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(min_x + 150.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 125.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 140.0, floor_y + 110.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 184.0)),
                ],
            ],
        ),
        "cryo_coolant_bridge" => (
            false,
            true,
            vec![
                // Wave 1: Elevated Coolant Bridge siege weaving around twin live Cryo-Vents!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(min_x + 120.0, floor_y + 116.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 120.0, floor_y + 116.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(cx, floor_y + 108.0)),
                ],
                // Wave 2: Twin Phantoms + Heavy Enforcer + High Apex Arc Weaver!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx - 50.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 120.0, floor_y + 116.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 120.0, floor_y + 116.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 190.0)),
                ],
            ],
        ),
        "cryo_vault" => (
            false,
            true,
            vec![
                // Wave 1: 4-unit crossfire perimeter across the 5-platform Absolute Zero Vault!
                vec![
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 135.0, floor_y + 24.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(max_x - 135.0, floor_y + 24.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(min_x + 195.0, floor_y + 206.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 195.0, floor_y + 206.0)),
                ],
                // Wave 2: Twin Heavy Slag Enforcers + Phantom Interceptor vanguard!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx - 110.0, floor_y + 24.0)),
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx + 110.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(cx, floor_y + 144.0)),
                ],
                // Wave 3: Full 5-unit Elite Coolant Surge climax before Borealis's Sanctum!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 135.0, floor_y + 102.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 135.0, floor_y + 102.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(min_x + 195.0, floor_y + 206.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 195.0, floor_y + 206.0)),
                ],
            ],
        ),
        "borealis_boss" => (
            true,
            false, // Right side is the solid Cryo Sanctum containment wall
            vec![vec![(
                EnemyArchetype::CryoBoss,
                Vec2::new(max_x - 165.0, floor_y + 34.0),
            )]],
        ),
        "spire_capacitor" => (
            false,
            true,
            vec![
                // Wave 1: High-mobility Capacitor Deck ambush using twin side Updraft WindZones!
                vec![
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 150.0, floor_y + 108.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 150.0, floor_y + 108.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 180.0)),
                ],
                // Wave 2: Slag Enforcer anchor + Twin Phantoms + Apex Arc Weaver!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 150.0, floor_y + 108.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 150.0, floor_y + 108.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(cx, floor_y + 180.0)),
                ],
            ],
        ),
        "spire_concourse" => (
            false,
            true,
            vec![
                // Wave 1: High-Voltage Concourse twin MagRail slingshot brawl!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 145.0, floor_y + 108.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 145.0, floor_y + 108.0)),
                ],
                // Wave 2: Elite Directorate Interceptor vanguard before the Spire Summit!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx - 55.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 145.0, floor_y + 108.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 145.0, floor_y + 108.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 188.0)),
                ],
            ],
        ),
        "vex9_boss" => (
            true,
            false, // Open-air Spire Summit with open-sky right Smash blast zone!
            vec![vec![(
                EnemyArchetype::VoltBoss,
                Vec2::new(max_x - 195.0, floor_y + 24.0),
            )]],
        ),
        "paradox_chamber" => (
            false,
            true,
            vec![
                // Wave 1: Paradox Chamber dual-era arena (ChronoBell + center SingularityWell!)
                vec![
                    (EnemyArchetype::LightStriker, Vec2::new(min_x + 125.0, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 125.0, floor_y + 24.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx, floor_y + 186.0)),
                ],
                // Wave 2: Slag Enforcer anchor + Twin Phantoms + Arc Weaver!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 135.0, floor_y + 114.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 135.0, floor_y + 114.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(cx, floor_y + 186.0)),
                ],
            ],
        ),
        "singularity_vault" => (
            false,
            true,
            vec![
                // Intense 1-wave All-Star Low-G Vault brawl with twin corner Singularity Wells!
                vec![
                    (EnemyArchetype::HeavyBrawler, Vec2::new(cx, floor_y + 24.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(min_x + 165.0, floor_y + 110.0)),
                    (EnemyArchetype::ShadowAssassin, Vec2::new(max_x - 165.0, floor_y + 110.0)),
                    (EnemyArchetype::ArcaneZoner, Vec2::new(cx - 45.0, floor_y + 190.0)),
                    (EnemyArchetype::LightStriker, Vec2::new(cx + 95.0, floor_y + 24.0)),
                ],
            ],
        ),
        "architect_boss" => (
            true,
            false, // Open Temporal Gate singularity blast zone to the right!
            vec![vec![(
                EnemyArchetype::ArchitectBoss,
                Vec2::new(max_x - 175.0, floor_y + 38.0),
            )]],
        ),
        _ => (
            false,
            true,
            vec![vec![
                (EnemyArchetype::LightStriker, Vec2::new(min_x + 110.0, floor_y + 24.0)),
                (EnemyArchetype::ArcaneZoner, Vec2::new(max_x - 110.0, floor_y + 84.0)),
            ]],
        ),
    }
}

/// Identifies the final pre-boss staging Heal Canister of a hand-built level (keeps full `0%`
/// repair right before the Boss Chamber while mid-stage Heal Canisters restore `-40%`!).
/// Designed levels mark theirs with `full_reset` instead.
fn is_final_pre_boss_heal(act: &ActMeta, x: f32) -> bool {
    act.final_heal_x.is_some_and(|heal_x| x >= heal_x)
}

/// A named stretch of a level (LDtk `ZoneLabel`, one per designer room). The HUD shows the
/// title of the zone Levy is in.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ZoneLabel {
    pub min_x: f32,
    pub max_x: f32,
    pub title: String,
}

/// Hydrates every newly loaded (or hot-reloaded) LDtk [`EntityInstance`] into
/// deterministic physics, combat, enemy, encounter, collectible, and blast-zone ECS components.
#[allow(clippy::too_many_arguments)]
fn hydrate_ldtk_entities(
    mut commands: Commands,
    campaign: Res<CampaignState>,
    mut spawn_point: ResMut<PlayerSpawnPoint>,
    mut pending_snap: ResMut<PendingStageSpawnSnap>,
    mut dynamic_spawns: ResMut<StageDynamicSpawns>,
    mut score: ResMut<ArenaScore>,
    mut players: Query<(&mut KinematicBody, &mut Transform), With<Player>>,
    added: Query<(Entity, &EntityInstance), Added<EntityInstance>>,
) {
    for (ldtk_entity, inst) in &added {
        let (min, max) = ldtk_rect_to_bevy_min_max(inst);
        let center = (min + max) * 0.5;
        let size = max - min;

        match inst.identifier.as_str() {
            "PlayerSpawn" => {
                spawn_point.0 = center;
                if pending_snap.0 {
                    pending_snap.0 = false;
                    for (mut body, mut tf) in &mut players {
                        body.position = center;
                        body.velocity = Vec2::ZERO;
                        body.ground_speed = 0.0;
                        tf.translation.x = center.x;
                        tf.translation.y = center.y;
                    }
                }
            }
            "SolidBlock" => {
                let phase_era = PhaseEra::parse_ldtk(string_field(inst, "era", "both"));
                let mut ec = commands.spawn((
                    Name::new(format!("LdtkSolid_{}", inst.iid)),
                    StageWorldEntity,
                    SolidRect::from_min_max(min, max),
                    phase_era,
                ));
                if bool_field(inst, "icy", false) {
                    ec.insert(IceSurface);
                }
                if bool_field(inst, "is_ceiling", false) {
                    ec.insert(CeilingSlab);
                }
            }
            "Slope" => {
                let start = Vec2::new(
                    float_field(inst, "start_x", min.x),
                    float_field(inst, "start_y", min.y),
                );
                let end = Vec2::new(
                    float_field(inst, "end_x", max.x),
                    float_field(inst, "end_y", max.y),
                );
                let phase_era = PhaseEra::parse_ldtk(string_field(inst, "era", "both"));
                let mut ec = commands.spawn((
                    Name::new(format!("LdtkSlope_{}", inst.iid)),
                    StageWorldEntity,
                    SlopeSegment::new(start, end),
                    phase_era,
                ));
                if bool_field(inst, "icy", false) {
                    ec.insert(IceSurface);
                }
            }
            "BoostPad" => {
                let target_speed = float_field(inst, "target_speed", 500.0);
                let dir_x = float_field(inst, "dir_x", 1.0);
                commands.spawn((
                    Name::new(format!("LdtkBoostPad_{}", inst.iid)),
                    BoostPad::new(center, size, Vec2::new(dir_x, 0.0), target_speed),
                ));
            }
            "JumpPad" => {
                let launch_vy = float_field(inst, "launch_vy", 580.0);
                commands.spawn((
                    Name::new(format!("LdtkJumpPad_{}", inst.iid)),
                    JumpPad::new(center, size, launch_vy),
                ));
            }
            "WindZone" => {
                let dir_x = float_field(inst, "dir_x", 0.0);
                let dir_y = float_field(inst, "dir_y", 1.0);
                let force = float_field(inst, "force", 1500.0);
                let on_secs = float_field(inst, "on_secs", 0.0);
                let off_secs = float_field(inst, "off_secs", 0.0);
                let phase = float_field(inst, "phase", 0.0);
                commands.spawn((
                    Name::new(format!("LdtkWindZone_{}", inst.iid)),
                    StageWorldEntity,
                    WindZone::new(
                        center,
                        size,
                        Vec2::new(dir_x, dir_y),
                        force,
                        on_secs,
                        off_secs,
                        phase,
                    ),
                    Transform::from_xyz(center.x, center.y, -1.5),
                    Visibility::default(),
                ));
            }
            "MagRail" => {
                let dir_x = float_field(inst, "dir_x", 1.0);
                let target_speed = float_field(inst, "target_speed", 783.0);
                commands.spawn((
                    Name::new(format!("LdtkMagRail_{}", inst.iid)),
                    StageWorldEntity,
                    MagRail::new(center, size, dir_x, target_speed),
                    Transform::from_xyz(center.x, center.y, -1.0),
                    Visibility::default(),
                ));
            }
            "ChronoBell" => {
                commands.spawn((
                    Name::new(format!("LdtkChronoBell_{}", inst.iid)),
                    StageWorldEntity,
                    ChronoBell::new(center),
                    Transform::from_xyz(center.x, center.y, 1.5),
                    Visibility::default(),
                ));
            }
            "TemporalPulseZone" => {
                let period = float_field(inst, "period_secs", 3.0);
                let telegraph = float_field(inst, "telegraph_secs", 0.8);
                commands.spawn((
                    Name::new(format!("LdtkTemporalPulse_{}", inst.iid)),
                    StageWorldEntity,
                    TemporalPulseZone::new(center, size, period, telegraph),
                    Transform::from_xyz(center.x, center.y, -2.5),
                    Visibility::default(),
                ));
            }
            "GravityFlipGate" => {
                let target_sign = float_field(inst, "target_sign", -1.0);
                commands.spawn((
                    Name::new(format!("LdtkGravityGate_{}", inst.iid)),
                    StageWorldEntity,
                    GravityFlipGate::new(center, size, target_sign),
                    Transform::from_xyz(center.x, center.y, -1.2),
                    Visibility::default(),
                ));
            }
            "LowGZone" => {
                let gravity_scale = float_field(inst, "gravity_scale", 0.48);
                commands.spawn((
                    Name::new(format!("LdtkLowGZone_{}", inst.iid)),
                    StageWorldEntity,
                    LowGZone::new(center, size, gravity_scale),
                    Transform::from_xyz(center.x, center.y, -2.2),
                    Visibility::default(),
                ));
            }
            "SingularityWell" => {
                let radius = float_field(inst, "radius", 165.0);
                let strength = float_field(inst, "strength", 380.0);
                commands.spawn((
                    Name::new(format!("LdtkSingularity_{}", inst.iid)),
                    StageWorldEntity,
                    SingularityWell::new(center, radius, strength),
                    Transform::from_xyz(center.x, center.y, -0.8),
                    Visibility::default(),
                ));
            }
            "RiftGate" => {
                // A paired portal: gates sharing `link_id` send Levy to each other. Each gate's
                // `exit_angle_deg` (CCW from +X) and `exit_speed` apply when he comes out of it.
                // `exit_only` marks the arrival ring of a one-way pair: it never sends him back.
                let link_id = int_field(inst, "link_id", 0).max(0) as u32;
                let exit_angle_deg = float_field(inst, "exit_angle_deg", 90.0);
                let exit_speed = float_field(inst, "exit_speed", 520.0);
                let radius = float_field(inst, "radius", RiftGate::DEFAULT_RADIUS);
                let mut gate = RiftGate::new(link_id, center, radius, exit_angle_deg, exit_speed);
                gate.exit_only = bool_field(inst, "exit_only", false);
                commands.spawn((
                    Name::new(format!("LdtkRiftGate_{link_id}_{}", inst.iid)),
                    StageWorldEntity,
                    gate,
                    Transform::from_xyz(center.x, center.y, -1.4),
                    Visibility::default(),
                ));
            }
            "ElevatorShaft" => {
                let shaft_id = int_field(inst, "shaft_id", 1).max(1) as u32;
                let start_y = max.y;
                let end_y = float_field(inst, "end_y", start_y + 340.0);
                let speed = float_field(inst, "speed", 38.0);
                let deck_w = size.x.max(220.0);
                let deck_thick = size.y.max(16.0);
                let deck_center = Vec2::new(center.x, start_y - deck_thick * 0.5);
                // Main elevator floor is a solid non-drop-through SolidRect so downward inputs
                // during intense lift combat can NEVER drop Levy through the floor!
                let shaft = ElevatorShaft::new(shaft_id, center.x, deck_w, start_y, end_y, speed);
                let shelf_ox = shaft.shelf_offset();
                let shaft_entity = commands
                    .spawn((
                        Name::new(format!("LdtkElevatorShaft_{shaft_id}")),
                        StageWorldEntity,
                        shaft,
                        SolidRect::new(deck_center, Vec2::new(deck_w, deck_thick)),
                        Transform::from_xyz(deck_center.x, deck_center.y, -1.2),
                        Visibility::default(),
                    ))
                    .id();
                // A level can give the ride its own name and riders (see `LiftAmbushPlan`).
                if let Some(plan) = lift_ambush_plan(
                    string_field(inst, "title", ""),
                    string_field(inst, "wave1", ""),
                    string_field(inst, "wave2", ""),
                ) {
                    commands.entity(shaft_entity).insert(plan);
                }
                // Spawn twin upper Smash catwalk shelves riding cleanly with the ElevatorShaft!
                for (tag, ox) in [("L", -shelf_ox), ("R", shelf_ox)] {
                    let shelf_y = start_y + 76.0 - 3.0;
                    commands.spawn((
                        Name::new(format!("ElevatorDeckShelf_{shaft_id}_{tag}")),
                        StageWorldEntity,
                        ElevatorDeckChild {
                            shaft_entity,
                            local_offset: Vec2::new(ox, 76.0),
                        },
                        OneWayPlatform::new(
                            Vec2::new(center.x + ox, shelf_y),
                            LIFT_SHELF_WIDTH,
                            6.0,
                        ),
                        Transform::from_xyz(center.x + ox, shelf_y, -1.0),
                        Visibility::default(),
                    ));
                }
            }
            "CheckpointBeacon" => {
                let id = int_field(inst, "checkpoint_id", 1).max(1) as u32;
                let base_pos = Vec2::new(center.x, min.y);
                let is_snowmobile = bool_field(inst, "snowmobile_checkpoint", false);
                let beacon = if is_snowmobile {
                    CheckpointBeacon::new_snowmobile(id, base_pos)
                } else {
                    CheckpointBeacon::new(id, base_pos)
                };
                commands.spawn((
                    Name::new(format!("CheckpointBeacon_{id}")),
                    beacon,
                    Transform::from_xyz(base_pos.x, base_pos.y, -2.0),
                    Visibility::default(),
                ));
            }
            "SnowmobileSpawn" => {
                let pad_pos = Vec2::new(center.x, min.y);
                commands.spawn((
                    Name::new(format!("LdtkSnowmobileSpawn_{}", inst.iid)),
                    StageWorldEntity,
                    SnowmobileSpawn::new(pad_pos),
                    Transform::from_xyz(pad_pos.x, pad_pos.y + 16.0, 1.2),
                    Visibility::default(),
                ));
            }
            "SnowmobileDismountZone" => {
                let eject_vx = float_field(inst, "eject_vx", 245.0);
                let eject_vy = float_field(inst, "eject_vy", 470.0);
                commands.spawn((
                    Name::new(format!("LdtkSnowmobileDismount_{}", inst.iid)),
                    StageWorldEntity,
                    SnowmobileDismountZone::new(center, size, Vec2::new(eject_vx, eject_vy)),
                    Transform::from_xyz(center.x, center.y, 0.4),
                    Visibility::default(),
                ));
            }
            "Collectible" => {
                let kind = parse_collectible_kind(string_field(inst, "kind", "core"));
                let pre_boss_full = kind == CollectibleKind::HealCanister
                    && (bool_field(inst, "full_reset", false)
                        || is_final_pre_boss_heal(campaign.active_act_meta(), center.x));
                match kind {
                    CollectibleKind::EnergyCore => score.cores_total += 1,
                    CollectibleKind::SecretRelic => score.relics_total += 1,
                    CollectibleKind::HealCanister => {}
                }
                dynamic_spawns.collectibles.push((kind, center));
                let item = if pre_boss_full {
                    CollectibleItem::pre_boss_full_heal(center)
                } else {
                    CollectibleItem::new(kind, center)
                };
                commands.spawn((
                    Name::new(format!("Collectible_{:?}", kind)),
                    item,
                    Transform::from_xyz(center.x, center.y, 1.0),
                    Visibility::default(),
                ));
            }
            "BreakableWall" => {
                let hp = float_field(inst, "hp", 24.0);
                dynamic_spawns.breakable_walls.push((center, size, hp));
                spawn_breakable_wall(&mut commands, center, size, hp);
            }
            "TimedHazardBeam" => {
                let phase = float_field(inst, "phase", 0.0);
                let phase_era = PhaseEra::parse_ldtk(string_field(inst, "era", "both"));
                commands.spawn((
                    Name::new(format!("LdtkTimedBeam_{}", inst.iid)),
                    StageWorldEntity,
                    TimedHazardBeam::new(center, size, phase),
                    phase_era,
                    Transform::from_xyz(center.x, center.y, 0.5),
                    Visibility::default(),
                ));
            }
            "LightningStrikeHazard" => {
                let phase = float_field(inst, "phase", 0.0);
                let idle_secs = float_field(inst, "idle_secs", 3.2);
                let zone_triggered = bool_field(inst, "zone_triggered", false);
                let strike_pos = Vec2::new(center.x, min.y);
                commands.spawn((
                    Name::new(format!("LdtkLightningStrike_{}", inst.iid)),
                    StageWorldEntity,
                    LightningStrikeHazard::new(strike_pos, phase, idle_secs, zone_triggered),
                    Transform::from_xyz(strike_pos.x, strike_pos.y, 2.5),
                    Visibility::default(),
                ));
            }
            "LoopSpline" => {
                let id = int_field(inst, "loop_id", 1).max(1) as u32;
                let cx = float_field(inst, "center_x", center.x);
                let cy = float_field(inst, "center_y", center.y);
                let radius = float_field(inst, "radius", 76.0);
                let lead = float_field(inst, "approach_lead", 48.0);
                let min_speed = float_field(inst, "min_speed", 420.0);
                commands.spawn((
                    Name::new(format!("LdtkLoopSpline_{}", id)),
                    LoopSpline::circular_loop(id, Vec2::new(cx, cy), radius, lead, min_speed),
                ));
            }
            "OneWayPlatform" => {
                let phase_era = PhaseEra::parse_ldtk(string_field(inst, "era", "both"));
                commands.spawn((
                    Name::new(format!("LdtkOneWay_{}", inst.iid)),
                    StageWorldEntity,
                    OneWayPlatform::new(center, size.x.max(16.0), size.y.max(6.0)),
                    phase_era,
                ));
            }
            "CollapsingPlatform" => {
                commands.spawn((
                    Name::new(format!("LdtkCollapsingIce_{}", inst.iid)),
                    StageWorldEntity,
                    OneWayPlatform::new(center, size.x.max(24.0), size.y.max(8.0)),
                    CollapsingPlatform::new(center),
                    IceSurface,
                ));
            }
            "ArenaTransitHazard" => {
                let speed = float_field(inst, "speed", 520.0);
                let initial_delay = float_field(inst, "initial_delay", 2.2);
                let hazard = ArenaTransitHazard::new(min.x, max.x, center.y, speed, initial_delay);
                commands.spawn((
                    Name::new(format!("LdtkTransitHazard_{}", inst.iid)),
                    StageWorldEntity,
                    hazard,
                    OneWayPlatform::new(
                        Vec2::new(min.x - 140.0, hazard.roof_top_y() - 3.0),
                        hazard.shuttle_half_size.x * 2.0,
                        6.0,
                    ),
                    Transform::from_xyz(min.x - 140.0, center.y, 1.0),
                    Visibility::default(),
                ));
            }
            "DynamicBossPlatform" => {
                let slot = int_field(inst, "slot", 0).max(0) as u8;
                let p1 = Vec2::new(
                    float_field(inst, "p1_x", center.x),
                    float_field(inst, "p1_y", center.y),
                );
                let p2 = Vec2::new(
                    float_field(inst, "p2_x", p1.x),
                    float_field(inst, "p2_y", p1.y),
                );
                let p3 = Vec2::new(
                    float_field(inst, "p3_x", p1.x),
                    float_field(inst, "p3_y", p1.y),
                );
                commands.spawn((
                    Name::new(format!("LdtkDynamicBossPlat_{slot}")),
                    StageWorldEntity,
                    OneWayPlatform::new(p1, size.x.max(96.0), size.y.max(8.0)),
                    DynamicBossPlatform::new(slot, p1, p2, p3),
                ));
            }
            "MovingPlatform" => {
                let travel = Vec2::new(
                    float_field(inst, "travel_x", 0.0),
                    float_field(inst, "travel_y", 48.0),
                );
                let speed = float_field(inst, "speed", 1.8);
                commands.spawn((
                    Name::new(format!("LdtkMovingPlatform_{}", inst.iid)),
                    OneWayPlatform::new(center, size.x.max(32.0), size.y.max(6.0)),
                    MovingPlatform::new(center, travel, speed),
                ));
            }
            "SpikeHazard" => {
                let phase_era = PhaseEra::parse_ldtk(string_field(inst, "era", "both"));
                commands.spawn((
                    Name::new(format!("LdtkSpike_{}", inst.iid)),
                    StageWorldEntity,
                    SpikeHazard::new(center, size),
                    phase_era,
                ));
            }
            "WallTurret" => {
                let facing = float_field(inst, "facing", 1.0);
                dynamic_spawns.turrets.push((center, facing));
                spawn_wall_turret(&mut commands, center, facing);
            }
            "EnemySpawn" => {
                let kind_str = string_field(inst, "archetype", "light");
                let archetype = parse_archetype(kind_str);
                let gravity_sign = if bool_field(inst, "inverted", false) {
                    -1.0
                } else {
                    1.0
                };
                dynamic_spawns.enemies.push((archetype, center, gravity_sign));
                spawn_stage_enemy_with_gravity(
                    &mut commands,
                    archetype,
                    center,
                    false,
                    None,
                    gravity_sign,
                );
            }
            "EncounterZone" => {
                let id = int_field(inst, "encounter_id", 1).max(1) as u32;
                let title = string_field(inst, "title", "AMBUSH LOCKDOWN").to_string();
                let preset = string_field(inst, "preset", "smelter_cage");
                let trigger_x = float_field(inst, "trigger_x", min.x + 85.0);
                let floor_y = float_field(inst, "floor_y", min.y);
                let (preset_boss, preset_right_gate, preset_waves) =
                    build_encounter_waves(preset, min.x, max.x, floor_y);
                // Designer-authored waves (`tools/level_designer`) override the preset table.
                let custom_waves = parse_encounter_waves(string_field(inst, "waves", ""));
                if custom_waves.is_none() && !string_field(inst, "waves", "").trim().is_empty() {
                    warn!("EncounterZone {id}: malformed `waves` field; using preset '{preset}'");
                }
                let waves = custom_waves.unwrap_or(preset_waves);
                let is_boss = bool_field(inst, "boss", preset_boss);
                let spawn_right_gate = bool_field(inst, "right_gate", preset_right_gate);
                let encounter = LockdownEncounter {
                    id,
                    title,
                    is_boss,
                    trigger_x,
                    min_x: min.x,
                    max_x: max.x,
                    floor_y,
                    arena_center: Vec2::new((min.x + max.x) * 0.5, floor_y + 92.0),
                    spawn_right_gate,
                    waves,
                    current_wave: 0,
                    phase: EncounterPhase::Idle,
                    active_enemies: Vec::new(),
                    gate_entities: Vec::new(),
                };
                dynamic_spawns.encounters.push(encounter.clone());
                commands.spawn((Name::new(format!("EncounterZone_{id}")), encounter));
            }
            "StoryTrigger" => {
                let id = string_field(inst, "beat", "");
                if let Some(beat) = crate::story::StoryBeat::from_trigger_id(id) {
                    commands.spawn((
                        Name::new(format!("StoryTrigger_{id}")),
                        StageWorldEntity,
                        crate::story::StoryTriggerZone { min, max, beat },
                    ));
                } else {
                    warn!("StoryTrigger: unknown beat id '{id}'; ignoring it");
                }
            }
            "ZoneLabel" => {
                commands.spawn((
                    Name::new(format!("ZoneLabel_{}", inst.iid)),
                    StageWorldEntity,
                    ZoneLabel {
                        min_x: min.x,
                        max_x: max.x,
                        title: string_field(inst, "title", "").to_string(),
                    },
                ));
            }
            "BossSpawn" => {
                // Visual marker / schema confirmation; actual Boss spawns on Vulcanus Sanctum lockdown!
            }
            "BlastZone" => {
                let arena_center = Vec2::new(
                    float_field(inst, "arena_center_x", center.x),
                    float_field(inst, "arena_center_y", center.y),
                );
                commands.spawn((
                    Name::new("StageBlastZone"),
                    BlastZone {
                        min,
                        max,
                        arena_center,
                    },
                ));
            }
            other => {
                warn!("Unhandled LDtk entity identifier '{}'; skipping.", other);
            }
        }

        // Hide the raw LDtk entity marker node (our game entities render on WORLD_RENDER_LAYER)
        commands.entity(ldtk_entity).insert(Visibility::Hidden);
    }
}

/// Test hook: registers LDtk entity hydration, and the resources it writes, on a headless app so
/// tests can feed it `EntityInstance`s read straight from a compiled `.ldtk` file.
#[cfg(test)]
pub(crate) fn add_ldtk_hydration_for_tests(app: &mut App) {
    app.init_resource::<CampaignState>()
        .init_resource::<PlayerSpawnPoint>()
        .init_resource::<PendingStageSpawnSnap>()
        .init_resource::<StageDynamicSpawns>()
        .init_resource::<ArenaScore>()
        .add_systems(Update, hydrate_ldtk_entities);
}

/// Test hook: also runs the lift resets (on a player KO, [`reset_lift_on_player_ko`], and for a
/// rider left behind, [`return_lift_for_a_stranded_rider`]), for headless games that hydrate a
/// level through [`add_ldtk_hydration_for_tests`].
#[cfg(test)]
pub(crate) fn add_lift_reset_for_tests(app: &mut App) {
    app.add_systems(Update, reset_lift_on_player_ko.after(hydrate_ldtk_entities))
        .add_systems(
            FixedUpdate,
            return_lift_for_a_stranded_rider.after(crate::physics::PhysicsSystems),
        );
}

/// Resets dynamic fighters, turrets, collectibles, breakable walls, checkpoints, encounters,
/// gates, projectiles, moving platforms, and telemetry cleanly on Stage Restart.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_stage_restart(
    mut commands: Commands,
    mut restarts: MessageReader<StageRestartEvent>,
    campaign: Res<CampaignState>,
    dynamic_spawns: Res<StageDynamicSpawns>,
    mut telemetry: ResMut<LastHitTelemetry>,
    cleanup_q: Query<
        Entity,
        Or<(
            With<EnemyFighter>,
            With<PendingEnemyRespawn>,
            With<PendingArcanePillar>,
            With<WallTurret>,
            With<TurretProjectile>,
            With<BusterProjectile>,
            With<BreakerWaveProjectile>,
            With<SingularityNovaOrb>,
            With<BossHologramEcho>,
            With<Hitbox>,
            Or<(
                With<LockdownGate>,
                With<LockdownEncounter>,
                With<CollectibleItem>,
                With<BreakableWall>,
                With<BreakableIceWall>,
                With<FreezingFloorZone>,
                With<FallingIcicle>,
                With<Vex9DecoyClone>,
                With<RunawaySnowmobile>,
            )>,
        )>,
    >,
    mut beacons_q: Query<&mut CheckpointBeacon>,
    mut snowmobile_spawns_q: Query<&mut SnowmobileSpawn>,
    mut snowmobile_dismounts_q: Query<&mut SnowmobileDismountZone>,
    mut collapsing_q: Query<&mut CollapsingPlatform>,
    mut transit_q: Query<&mut ArenaTransitHazard>,
    mut dynamic_boss_q: Query<
        (&mut DynamicBossPlatform, &mut OneWayPlatform, Option<&mut Transform>),
        (
            Without<MovingPlatform>,
            Without<ElevatorShaft>,
            Without<ElevatorDeckChild>,
        ),
    >,
    mut moving_q: Query<
        (&mut MovingPlatform, &mut OneWayPlatform, Option<&mut Transform>),
        (
            Without<ElevatorShaft>,
            Without<ElevatorDeckChild>,
            Without<DynamicBossPlatform>,
        ),
    >,
    mut shafts_q: Query<
        (
            Entity,
            &mut ElevatorShaft,
            Option<&mut SolidRect>,
            Option<&mut OneWayPlatform>,
            Option<&mut Transform>,
        ),
        (
            Without<ElevatorDeckChild>,
            Without<MovingPlatform>,
            Without<DynamicBossPlatform>,
        ),
    >,
    mut shaft_children_q: Query<
        (&ElevatorDeckChild, &mut OneWayPlatform, Option<&mut Transform>),
        (
            Without<ElevatorShaft>,
            Without<MovingPlatform>,
            Without<DynamicBossPlatform>,
        ),
    >,
) {
    if restarts.read().next().is_none() {
        return;
    }

    *telemetry = LastHitTelemetry::default();

    for e in &cleanup_q {
        commands.entity(e).despawn();
    }

    for mut beacon in &mut beacons_q {
        beacon.activated = false;
    }
    for mut spawn in &mut snowmobile_spawns_q {
        spawn.reset();
    }
    for mut dismount in &mut snowmobile_dismounts_q {
        dismount.reset();
    }
    for mut ledge in &mut collapsing_q {
        ledge.reset();
    }
    for mut transit in &mut transit_q {
        transit.reset();
    }
    for (mut dyn_plat, mut plat, maybe_tf) in &mut dynamic_boss_q {
        dyn_plat.reset();
        plat.center = dyn_plat.pos_phase1;
        if let Some(mut tf) = maybe_tf {
            tf.translation.x = dyn_plat.pos_phase1.x;
            tf.translation.y = dyn_plat.pos_phase1.y;
        }
    }

    for (mut mp, mut plat, maybe_tf) in &mut moving_q {
        mp.phase = 0.0;
        mp.last_delta = Vec2::ZERO;
        plat.center = mp.origin;
        if let Some(mut tf) = maybe_tf {
            tf.translation.x = mp.origin.x;
            tf.translation.y = mp.origin.y;
        }
    }

    let mut shaft_starts: Vec<(Entity, f32, f32)> = Vec::new();
    for (shaft_e, mut shaft, mut maybe_solid, mut maybe_plat, maybe_tf) in &mut shafts_q {
        shaft.reset();
        shaft_starts.push((shaft_e, shaft.center_x, shaft.start_y));
        let next_cy = if let Some(ref mut rect) = maybe_solid {
            rect.center.y = shaft.start_y - rect.half_extents.y;
            rect.center.y
        } else if let Some(ref mut plat) = maybe_plat {
            plat.center.y = shaft.start_y - plat.thickness * 0.5;
            plat.center.y
        } else {
            shaft.start_y - 8.0
        };
        if let Some(mut tf) = maybe_tf {
            tf.translation.y = next_cy;
        }
    }
    for (child, mut plat, maybe_tf) in &mut shaft_children_q {
        if let Some(&(_, cx, sy)) = shaft_starts
            .iter()
            .find(|&&(e, _, _)| e == child.shaft_entity)
        {
            plat.center.x = cx + child.local_offset.x;
            plat.center.y = sy + child.local_offset.y - plat.thickness * 0.5;
            if let Some(mut tf) = maybe_tf {
                tf.translation.x = plat.center.x;
                tf.translation.y = plat.center.y;
            }
        }
    }

    for &(archetype, pos, gravity_sign) in &dynamic_spawns.enemies {
        spawn_stage_enemy_with_gravity(&mut commands, archetype, pos, false, None, gravity_sign);
    }
    for &(pos, facing) in &dynamic_spawns.turrets {
        let e = spawn_wall_turret(&mut commands, pos, facing);
        commands.entity(e).insert(DamagePercent(0.0));
    }
    for &(kind, pos) in &dynamic_spawns.collectibles {
        let item = if kind == CollectibleKind::HealCanister
            && is_final_pre_boss_heal(campaign.active_act_meta(), pos.x)
        {
            CollectibleItem::pre_boss_full_heal(pos)
        } else {
            CollectibleItem::new(kind, pos)
        };
        commands.spawn((
            Name::new(format!("Collectible_{:?}", kind)),
            item,
            Transform::from_xyz(pos.x, pos.y, 1.0),
            Visibility::default(),
        ));
    }
    for &(center, size, hp) in &dynamic_spawns.breakable_walls {
        spawn_breakable_wall(&mut commands, center, size, hp);
    }
    for enc in &dynamic_spawns.encounters {
        commands.spawn((Name::new(format!("EncounterZone_{}", enc.id)), enc.clone()));
    }
}

/// Resets only the currently active (unfinished) lockdown/boss encounter and stray projectiles
/// when the player chooses `RETRY CHECKPOINT` from the Game Over screen, keeping cleared
/// encounters, collectibles, and activated checkpoints intact.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn handle_checkpoint_retry(
    mut commands: Commands,
    mut retries: MessageReader<CheckpointRetryEvent>,
    mut telemetry: ResMut<LastHitTelemetry>,
    mut encounters: Query<&mut LockdownEncounter>,
    mut shafts_q: Query<ShaftParts, Without<ElevatorDeckChild>>,
    mut shaft_children_q: Query<ShaftChildParts, Without<ElevatorShaft>>,
    cleanup_q: Query<
        Entity,
        Or<(
            With<LockdownGate>,
            With<PendingArcanePillar>,
            With<TurretProjectile>,
            With<BusterProjectile>,
            With<BreakerWaveProjectile>,
            With<Hitbox>,
            With<BreakableIceWall>,
            With<FreezingFloorZone>,
            With<FallingIcicle>,
            With<Vex9DecoyClone>,
            With<BossHologramEcho>,
            With<RunawaySnowmobile>,
        )>,
    >,
    mut snowmobile_dismounts_q: Query<&mut SnowmobileDismountZone>,
) {
    if retries.read().next().is_none() {
        return;
    }

    *telemetry = LastHitTelemetry::default();
    for e in &cleanup_q {
        commands.entity(e).despawn();
    }
    for mut dismount in &mut snowmobile_dismounts_q {
        dismount.reset();
    }

    // Reset unfinished rising elevators so respawning at the boarding dock finds the lift ready!
    reset_unfinished_lifts(&mut shafts_q, &mut shaft_children_q, |_| true);

    for mut enc in &mut encounters {
        if enc.phase == EncounterPhase::Active {
            for enemy in enc.active_enemies.drain(..) {
                if let Ok(mut ec) = commands.get_entity(enemy) {
                    ec.despawn();
                }
            }
            for gate in enc.gate_entities.drain(..) {
                if let Ok(mut ec) = commands.get_entity(gate) {
                    ec.despawn();
                }
            }
            enc.current_wave = 0;
            enc.phase = EncounterPhase::Idle;
        }
    }
}

type ShaftParts = (
    Entity,
    &'static mut ElevatorShaft,
    Option<&'static mut SolidRect>,
    Option<&'static mut OneWayPlatform>,
    Option<&'static mut Transform>,
);
type ShaftChildParts = (
    &'static ElevatorDeckChild,
    &'static mut OneWayPlatform,
    Option<&'static mut Transform>,
);

/// Sends every unfinished [`ElevatorShaft`] that `pick` selects back to its boarding dock, with
/// its shelves, ready to ride again. Returns the shafts it reset.
fn reset_unfinished_lifts(
    shafts_q: &mut Query<ShaftParts, Without<ElevatorDeckChild>>,
    shaft_children_q: &mut Query<ShaftChildParts, Without<ElevatorShaft>>,
    pick: impl Fn(&ElevatorShaft) -> bool,
) -> Vec<Entity> {
    let mut shaft_starts: Vec<(Entity, f32, f32)> = Vec::new();
    for (shaft_e, mut shaft, mut maybe_solid, mut maybe_plat, maybe_tf) in shafts_q.iter_mut() {
        if shaft.completed || !pick(&shaft) {
            continue;
        }
        shaft.reset();
        shaft_starts.push((shaft_e, shaft.center_x, shaft.start_y));
        let next_cy = if let Some(ref mut rect) = maybe_solid {
            rect.center.y = shaft.start_y - rect.half_extents.y;
            rect.center.y
        } else if let Some(ref mut plat) = maybe_plat {
            plat.center.y = shaft.start_y - plat.thickness * 0.5;
            plat.center.y
        } else {
            shaft.start_y - 8.0
        };
        if let Some(mut tf) = maybe_tf {
            tf.translation.y = next_cy;
        }
    }
    for (child, mut plat, maybe_tf) in shaft_children_q.iter_mut() {
        if let Some(&(_, cx, sy)) = shaft_starts
            .iter()
            .find(|&&(e, _, _)| e == child.shaft_entity)
        {
            plat.center.x = cx + child.local_offset.x;
            plat.center.y = sy + child.local_offset.y - plat.thickness * 0.5;
            if let Some(mut tf) = maybe_tf {
                tf.translation.x = plat.center.x;
                tf.translation.y = plat.center.y;
            }
        }
    }
    shaft_starts.into_iter().map(|(e, _, _)| e).collect()
}

/// Levy lost a stock while riding a lift: he respawns at the checkpoint below it, so send the
/// lift back down to its dock (and clear the riders it brought) instead of leaving him
/// stranded under a shaft he can no longer climb.
fn reset_lift_on_player_ko(
    mut commands: Commands,
    mut kos: MessageReader<BlastZoneKoEvent>,
    mut shafts_q: Query<ShaftParts, Without<ElevatorDeckChild>>,
    mut shaft_children_q: Query<ShaftChildParts, Without<ElevatorShaft>>,
    ambushers: Query<(Entity, &LiftAmbusher)>,
) {
    if !kos.read().any(|ko| ko.is_player) {
        return;
    }
    let reset = reset_unfinished_lifts(&mut shafts_q, &mut shaft_children_q, |s| s.active);
    for (enemy, rider) in &ambushers {
        if reset.contains(&rider.shaft) {
            commands.entity(enemy).despawn();
        }
    }
}

/// How long (`s`) Levy can stand on ground below a climbing lift before it comes back for him.
pub const LIFT_LEFT_BEHIND_SECS: f32 = 1.0;
/// How far (`px`) below the deck's top Levy's feet must be for him to count as left behind.
const LIFT_LEFT_BEHIND_DROP: f32 = 24.0;
/// How far (`px`) beyond the deck's edges the lift still looks for its rider.
const LIFT_LEFT_BEHIND_REACH: f32 = 480.0;

/// A rider knocked off a climbing lift onto solid ground below it (its dock) would watch it carry
/// on without him and finish out of reach, stranding him. Once he has stood below it for
/// [`LIFT_LEFT_BEHIND_SECS`] (long enough to jump back on if it has barely left), it drops back
/// to its dock and its riders leave, as after a fall, without costing him a stock.
fn return_lift_for_a_stranded_rider(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    players: Query<&KinematicBody, With<Player>>,
    mut shafts_q: Query<ShaftParts, Without<ElevatorDeckChild>>,
    mut shaft_children_q: Query<ShaftChildParts, Without<ElevatorShaft>>,
    ambushers: Query<(Entity, &LiftAmbusher)>,
) {
    let Ok(body) = players.single() else {
        return;
    };
    let dt = fixed_time.delta_secs();
    let mut any_due = false;
    for (_, mut shaft, ..) in shafts_q.iter_mut() {
        if !shaft.active || shaft.completed {
            continue;
        }
        let near = (body.position.x - shaft.center_x).abs()
            <= shaft.width * 0.5 + LIFT_LEFT_BEHIND_REACH;
        let below = body.state == crate::physics::MovementState::Grounded
            && body.feet_y() < shaft.current_y - LIFT_LEFT_BEHIND_DROP;
        shaft.left_behind_secs = if near && below {
            shaft.left_behind_secs + dt
        } else {
            0.0
        };
        any_due |= shaft.left_behind_secs >= LIFT_LEFT_BEHIND_SECS;
    }
    if !any_due {
        return;
    }
    let reset = reset_unfinished_lifts(&mut shafts_q, &mut shaft_children_q, |s| {
        s.active && s.left_behind_secs >= LIFT_LEFT_BEHIND_SECS
    });
    for (enemy, rider) in &ambushers {
        if reset.contains(&rider.shaft) {
            commands.entity(enemy).despawn();
        }
    }
}

/// Resets Stage 3 [`LightningStrikeHazard`] cycles and Stage 4 [`SingularityWell`] overcharge
/// cooldown/surge timers cleanly on full stage restarts and checkpoint retries.
fn reset_lightning_and_singularities(
    mut restarts: MessageReader<StageRestartEvent>,
    mut retries: MessageReader<CheckpointRetryEvent>,
    mut lightning_q: Query<&mut LightningStrikeHazard>,
    mut singularities_q: Query<&mut SingularityWell>,
) {
    let any_restart = restarts.read().next().is_some();
    let any_retry = retries.read().next().is_some();
    if !any_restart && !any_retry {
        return;
    }
    for mut strike in &mut lightning_q {
        strike.reset();
    }
    for mut well in &mut singularities_q {
        well.overcharge_cooldown = 0.0;
        well.surge_timer = 0.0;
        well.flare_timer = 0.0;
    }
}
