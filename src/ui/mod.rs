//! Native Bevy UI (`Title -> Playing -> Paused` screens, Smash `%` HUD placeholder,
//! controls legend, and graceful Kenney UI audio feedback).

use std::path::Path;

pub mod boss_armor_meter;
pub mod dev_capture;
pub(crate) mod dispatch_log;
pub mod fonts;

use bevy::audio::Volume;
use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{FontSize, LetterSpacing, LineHeight};
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button as UiButton};
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use leafwing_input_manager::prelude::ActionState;

use crate::audio::AudioSettings;
use crate::combat::{
    BreakerGauge, BusterState, ComboTracker, CounterStance, DamagePercent, GroundDodgeState, Hitstun,
    LastHitTelemetry, LastMoveCallout, MeteorDiveState, OverdriveResonance, RiftOvercharge,
    ShieldState, SmashChargeState, StageRunTimer,
};
use crate::enemies::{
    ArenaScore, BlastZoneKoEvent, BossState, EncounterStatus, EnemyArchetype, EnemyFighter,
    EnemyHealth,
};
use crate::input::{
    ControlConfig, DpadCalibration, DpadWizardState, InputHandlingSet, LiveRawGamepadState,
    MenuAction, MenuInput, PlayerAction,
};
use crate::physics::{KinematicBody, MovementState, PlayerIntent, WorldEra, WorldEraKind};
use crate::player::{Player, PlayerSpriteVisual};
use crate::rendering::{
    PixelWorldCamera, SpriteSheetAnimator, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, compute_integer_viewport,
};
use crate::state::{
    AppState, AspectDiamond, CampaignState, EndingState, GameStateCommand, PlayerStocks,
    STAGE_REGISTRY, STARTING_PLAYER_STOCKS, StageId, StateTransitionSet,
};
use crate::story::{SpeakerId, StoryCommsState, act_relic_names};

const COLOR_PANEL_BG: Color = Color::srgba(0.05, 0.07, 0.12, 0.92);
const COLOR_OVERLAY_BG: Color = Color::srgba(0.02, 0.03, 0.06, 0.72);
const COLOR_BTN_IDLE: Color = Color::srgb(0.11, 0.15, 0.23);
const COLOR_BTN_FOCUSED: Color = Color::srgb(0.14, 0.36, 0.48);
const COLOR_BTN_PRESSED: Color = Color::srgb(0.95, 0.56, 0.14);
const COLOR_ACCENT_CYAN: Color = Color::srgb(0.20, 0.88, 1.0);
const COLOR_ACCENT_AMBER: Color = Color::srgb(1.0, 0.66, 0.18);
const COLOR_BORDER_IDLE: Color = Color::srgb(0.24, 0.32, 0.46);
const COLOR_TEXT_PRIMARY: Color = Color::srgb(0.94, 0.96, 1.0);
const COLOR_TEXT_MUTED: Color = Color::srgb(0.64, 0.72, 0.84);

/// Curated CC0 Kenney Input Prompt icons loaded gracefully from `assets/ui/prompts/`.
#[derive(Resource, Default, Clone)]
struct PromptIconAssets {
    stick_l: Option<Handle<Image>>,
    xbox_a: Option<Handle<Image>>,
    xbox_x: Option<Handle<Image>>,
    xbox_b: Option<Handle<Image>>,
    xbox_y: Option<Handle<Image>>,
    xbox_rb: Option<Handle<Image>>,
    xbox_rt: Option<Handle<Image>>,
    xbox_lb: Option<Handle<Image>>,
    xbox_lt: Option<Handle<Image>>,
    xbox_menu: Option<Handle<Image>>,
    key_space: Option<Handle<Image>>,
    key_j: Option<Handle<Image>>,
    key_k: Option<Handle<Image>>,
    key_l: Option<Handle<Image>>,
    key_e: Option<Handle<Image>>,
    key_q: Option<Handle<Image>>,
    key_esc: Option<Handle<Image>>,
}

/// Story Bible pixel-art portraits and Title/Ending key art loaded gracefully from `assets/ui/`.
#[derive(Resource, Default, Clone)]
struct StoryUiAssets {
    title_key_art: Option<Handle<Image>>,
    ending_diamonds_gate: Option<Handle<Image>>,
    ending_comms_2085: Option<Handle<Image>>,
    ending_homecoming: Option<Handle<Image>>,
    portrait_levy: Option<Handle<Image>>,
    portrait_mina: Option<Handle<Image>>,
    portrait_barnaby: Option<Handle<Image>>,
    portrait_vulcanus: Option<Handle<Image>>,
    portrait_borealis: Option<Handle<Image>>,
    portrait_vex9: Option<Handle<Image>>,
    portrait_architect: Option<Handle<Image>>,
}

/// Tracks the `2.5s` HUD Quick-Toast flashed whenever cycling or equipping an Aspect Diamond!
#[derive(Resource, Debug, Default)]
struct AspectToastState {
    last_diamond: Option<AspectDiamond>,
    timer: f32,
}

impl StoryUiAssets {
    fn portrait_for(&self, speaker: SpeakerId) -> Option<Handle<Image>> {
        match speaker {
            SpeakerId::Levy => self.portrait_levy.clone(),
            SpeakerId::Mina => self.portrait_mina.clone(),
            SpeakerId::Barnaby => self.portrait_barnaby.clone(),
            SpeakerId::Vulcanus => self.portrait_vulcanus.clone(),
            SpeakerId::Borealis => self.portrait_borealis.clone(),
            SpeakerId::Vex9 => self.portrait_vex9.clone(),
            SpeakerId::Architect => self.portrait_architect.clone(),
        }
    }
}

/// Optional UI audio handles loaded gracefully from `assets/audio/ui/`.
#[derive(Resource, Default)]
struct UiAudioAssets {
    click: Option<Handle<AudioSource>>,
    hover: Option<Handle<AudioSource>>,
}

/// Tracks keyboard/gamepad menu selection index and Moveset overlay visibility.
#[derive(Resource, Default)]
struct MenuFocus {
    index: usize,
    count: usize,
    show_moveset_guide: bool,
    /// Page of the open Dispatch Log (an index into `CAMPAIGN_ORDER`), if it is open.
    dispatch_log_page: Option<usize>,
    prev_cal_dpad: Vec2,
}

/// Action triggered by an interactive UI menu button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum MenuButtonAction {
    PlayPrologue,
    PlayStage1,
    PlayStage2,
    PlayStage3,
    PlayStage4,
    Resume,
    DisplayMode,
    MasterVolume,
    MusicVolume,
    SfxVolume,
    ShieldMode,
    ControlLayout,
    TapJump,
    SmashCharge,
    ToggleMovesetGuide,
    OpenDispatchLog,
    RetryCheckpoint,
    RestartStage,
    ContinueToNextAct,
    CalibrateDpad,
    ReturnToTitle,
    Quit,
}

#[derive(Component)]
struct DisplayModeLabel;

#[derive(Component)]
struct MasterVolumeLabel;

#[derive(Component)]
struct MusicVolumeLabel;

#[derive(Component)]
struct SfxVolumeLabel;

#[derive(Component)]
struct ShieldModeLabel;

#[derive(Component)]
struct LayoutModeLabel;

#[derive(Component)]
struct TapJumpLabel;

#[derive(Component)]
struct SmashChargeLabel;

/// Live arcade move-name callout text above the P1 Smash % card.
#[derive(Component)]
struct MoveCalloutText;

/// Floating crisp overhead `STUNNED!` badge tracked right above Levy's head during Hitstun.
#[derive(Component)]
struct PlayerStunTag;

/// Full-screen Smash Moveset & Live Gamepad Button Inspector overlay (`F1` / menu button).
#[derive(Component)]
struct MovesetGuideOverlay;

#[derive(Component)]
struct LivePadMonitorText;

/// Dynamic Aspect Diamond status row inside the Visual Moveset Guide's 4th card.
#[derive(Component, Debug, Clone, Copy)]
struct MovesetAspectRowText(AspectDiamond);

/// Zero-based ordering index for keyboard/gamepad menu focus.
#[derive(Component, Debug, Clone, Copy)]
struct MenuItemIndex(usize);

/// Marker for the live input / speed / Buster telemetry readout in the `Playing` HUD.
#[derive(Component)]
struct InputReadoutText;

/// Marker for the live P1 Smash `%` label.
#[derive(Component)]
struct PlayerPercentText;

/// Marker for the live target Smash `%` label.
#[derive(Component)]
struct TargetPercentText;

/// Fill of the Breaker Gauge bar under the P1 `%` card.
#[derive(Component)]
struct BreakerGaugeFill;

/// Label next to the Breaker Gauge bar ("BREAKER" / "BREAKER ART READY").
#[derive(Component)]
struct BreakerGaugeLabel;

/// Width of the Breaker Gauge bar track (`px`).
const BREAKER_GAUGE_BAR_WIDTH: f32 = 96.0;

/// Marker for the last-hit knockback / hitstop detail subtitle.
#[derive(Component)]
struct TargetHitDetailText;

/// Container box wrapping the top-left Stage/Sector badge (hidden during active boss fights so
/// wide boss health bars and titles never collide with the stage/sector header!).
#[derive(Component)]
struct StageInfoBadgeBox;

/// Marker for the compact Stage title line in the top-left HUD badge.
#[derive(Component)]
struct StageNameText;

/// Marker for the live Sector subtitle in the top-left HUD badge.
#[derive(Component)]
struct ZoneHeaderText;

/// Marker for the compact Energy Cores / Keepsakes / KOs pill in the top-right HUD zone.
#[derive(Component)]
struct StageCollectiblesText;

/// Marker for the dramatic transient `"SMASH KO!"` banner displayed on blast-zone KOs.
#[derive(Component)]
struct KoBannerText {
    timer: f32,
}

/// Marker for the live speedrun stage timer readout (`MM:SS.cc`).
#[derive(Component)]
struct StageTimerText;

/// Marker for the live multi-hit Combo Counter container & text.
#[derive(Component)]
struct ComboBadgeText;

/// Marker for the Ambush Lockdown / Wave / Gate Clear status banner.
#[derive(Component)]
struct EncounterBannerText;

/// Container for the cinematic top-center Boss Health Bar (hidden until Boss is active).
#[derive(Component)]
struct BossHudContainer;

/// Boss title & Phase badge text.
#[derive(Component)]
struct BossNameText;

/// Dynamic portrait image on the Boss Health Bar (swaps between Vulcanus and Borealis!).
#[derive(Component)]
struct BossPortraitImage;

/// Live equipped Aspect Diamond badge on the P1 Levy Smash `%` HUD card.
#[derive(Component)]
struct AspectDiamondBadgeText;

/// Compact `[R1] SWAP` pill container next to the equipped Diamond label.
#[derive(Component)]
struct AspectSwapHintBadge;

/// Label text inside `AspectSwapHintBadge`.
#[derive(Component)]
struct AspectSwapHintText;

/// Crisp Rift Diamond Smash Stock indicator icon (`index = 0..3`) inside Levy's HUD card.
#[derive(Component, Debug, Clone, Copy)]
struct StockIconBadge(u32);

/// Compact live stock counter label (`STOCKS 3/3`) inside Levy's HUD card.
#[derive(Component)]
struct StockCountText;

/// Glowing crimson-gold `OVERCHARGE 1.5x` countdown pill displayed next to Levy's `%` HUD box
/// whenever Levy strikes a Stage 4 Singularity Orb!
#[derive(Component)]
struct OverchargeHudBadge;

/// Live countdown label inside [`OverchargeHudBadge`] (`"OVERCHARGE 1.5x  5.4s"`).
#[derive(Component)]
struct OverchargeHudText;

/// Dynamic width fill bar for the Boss Health Bar.
#[derive(Component)]
struct BossHpFillBar;

/// Container for the live Story Bible comms radio transmission overlay.
#[derive(Component)]
struct StoryCommsOverlay;

#[derive(Component)]
struct StoryCommsPortraitImage;

#[derive(Component)]
struct StoryCommsSpeakerText;

#[derive(Component)]
struct StoryCommsHintText;

#[derive(Component)]
struct StoryCommsBodyText;

/// Persistent modal overlay for the 4-step interactive D-Pad Calibration Wizard (`F2`).
#[derive(Component)]
struct DpadWizardOverlay;

#[derive(Component)]
struct DpadWizardPromptText;

#[derive(Component)]
struct DpadWizardDetailText;

/// Stage 4 live Temporal Era / Gravity Inversion / Overdrive status badge in the Playing HUD.
#[derive(Component)]
struct Stage4StatusBadgeBox;

#[derive(Component)]
struct Stage4StatusBadgeText;

/// Marker identifying one of the 4 beat panels inside `AppState::Ending` (`0..=3`).
#[derive(Component, Debug, Clone, Copy)]
struct EndingBeatPanel(u8);

/// Live prompt footer inside `AppState::Ending` (`[A / ENTER: CONTINUE • ESC: SKIP]`).
#[derive(Component)]
struct EndingPromptFooter;

/// Compact `2.5s` HUD banner flashed above Levy's `%` card on Aspect Diamond swaps.
#[derive(Component)]
struct AspectToastBox;

#[derive(Component)]
struct AspectToastText;

/// Plugin managing all native Bevy UI screens and HUD overlays.
pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        fonts::install_full_default_font(app);
        dispatch_log::register(app);
        dev_capture::register(app);
        boss_armor_meter::register(app);
        app.init_resource::<UiAudioAssets>()
            .init_resource::<PromptIconAssets>()
            .init_resource::<StoryUiAssets>()
            .init_resource::<AspectToastState>()
            .init_resource::<MenuFocus>()
            .add_observer(handle_menu_button_activate)
            .init_resource::<UiAssetsRequested>()
            .add_systems(
                Startup,
                (
                    ensure_ui_assets_requested,
                    spawn_dpad_wizard_overlay,
                    spawn_moveset_guide_overlay,
                )
                    .chain(),
            )
            // Bevy runs the initial state's OnEnter in `StateTransition`, before PreStartup and
            // Startup, so the first Title screen must request its own art and prompt icons.
            .add_systems(
                OnEnter(AppState::Title),
                (ensure_ui_assets_requested, spawn_title_screen).chain(),
            )
            .add_systems(OnEnter(AppState::Playing), spawn_playing_hud)
            .add_systems(OnEnter(AppState::Paused), spawn_pause_overlay)
            .add_systems(OnEnter(AppState::Victory), spawn_victory_screen)
            .add_systems(OnEnter(AppState::GameOver), spawn_game_over_screen)
            .add_systems(OnEnter(AppState::Ending), spawn_ending_screen)
            .add_systems(
                PreUpdate,
                handle_ending_screen_input
                    .in_set(InputHandlingSet)
                    .before(StateTransitionSet)
                    .run_if(in_state(AppState::Ending)),
            )
            .add_systems(
                PreUpdate,
                handle_menu_keyboard_gamepad_nav
                    .in_set(InputHandlingSet)
                    .before(StateTransitionSet)
                    .run_if(in_menu_state),
            )
            .add_systems(
                Update,
                (
                    handle_menu_mouse_hover,
                    style_menu_buttons,
                    style_title_rail,
                    sync_pause_and_control_labels,
                )
                    .chain()
                    .run_if(in_menu_state),
            )
            .add_systems(
                Update,
                update_ending_screen_visuals.run_if(in_state(AppState::Ending)),
            )
            .add_systems(
                Update,
                (update_dpad_wizard_overlay, update_moveset_guide_overlay),
            )
            .add_systems(
                Update,
                (
                    update_input_readout_hud,
                    update_smash_percent_hud,
                    update_move_callout_hud,
                    update_aspect_swap_toast_hud,
                    update_player_stun_tag_hud,
                    update_zone_and_ko_banner,
                    update_stage4_status_hud,
                    update_encounter_and_boss_hud,
                    update_combo_and_run_timer_hud,
                    update_story_comms_hud,
                    update_breaker_gauge_hud,
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Sizes the Breaker Gauge fill, tints it with the active Diamond, and pulses it when full.
fn update_breaker_gauge_hud(
    time: Res<Time>,
    gauge: Res<BreakerGauge>,
    campaign: Res<CampaignState>,
    mut fills: Query<(&mut Node, &mut BackgroundColor), With<BreakerGaugeFill>>,
    mut labels: Query<(&mut Text, &mut TextColor), With<BreakerGaugeLabel>>,
) {
    let [r, g, b] = campaign.active_diamond.vfx_rgb();
    let peak = r.max(g).max(b).max(1.0);
    let diamond = Color::srgb(r / peak, g / peak, b / peak);
    let full = gauge.is_full();
    let pulse = if full {
        0.65 + 0.35 * (time.elapsed_secs() * 8.0).sin().abs()
    } else {
        0.8
    };
    for (mut node, mut bg) in &mut fills {
        node.width = Val::Px(BREAKER_GAUGE_BAR_WIDTH * gauge.ratio());
        bg.0 = diamond.with_alpha(pulse);
    }
    for (mut text, mut color) in &mut labels {
        let wanted = if full { "BREAKER ART READY" } else { "BREAKER" };
        if text.0 != wanted {
            text.0 = wanted.to_string();
        }
        color.0 = if full { diamond } else { COLOR_TEXT_PRIMARY };
    }
}

fn load_prompt_icon(asset_server: &AssetServer, rel: &str) -> Option<Handle<Image>> {
    if Path::new("assets").join(rel).exists() {
        Some(
            asset_server
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.is_srgb = true;
                    s.sampler = ImageSampler::nearest();
                })
                .load(rel.to_string()),
        )
    } else {
        None
    }
}

/// Set once the UI's images and sounds have been requested from the AssetServer.
#[derive(Resource, Default)]
struct UiAssetsRequested(bool);

/// Requests every UI image and sound exactly once, from whichever schedule runs first.
fn ensure_ui_assets_requested(
    asset_server: Res<AssetServer>,
    mut requested: ResMut<UiAssetsRequested>,
    mut ui_audio: ResMut<UiAudioAssets>,
    mut icons: ResMut<PromptIconAssets>,
    mut story_ui: ResMut<StoryUiAssets>,
) {
    if requested.0 {
        return;
    }
    requested.0 = true;
    load_ui_audio_gracefully(&asset_server, &mut ui_audio);
    load_prompt_icons_gracefully(&asset_server, &mut icons);
    load_story_ui_assets_gracefully(&asset_server, &mut story_ui);
}

fn load_prompt_icons_gracefully(asset_server: &AssetServer, icons: &mut PromptIconAssets) {
    icons.stick_l = load_prompt_icon(asset_server, "ui/prompts/xbox_stick_l.png");
    icons.xbox_a = load_prompt_icon(asset_server, "ui/prompts/xbox_button_color_a.png");
    icons.xbox_x = load_prompt_icon(asset_server, "ui/prompts/xbox_button_color_x.png");
    icons.xbox_b = load_prompt_icon(asset_server, "ui/prompts/xbox_button_color_b.png");
    icons.xbox_y = load_prompt_icon(asset_server, "ui/prompts/xbox_button_color_y.png");
    icons.xbox_rb = load_prompt_icon(asset_server, "ui/prompts/xbox_rb.png");
    icons.xbox_rt = load_prompt_icon(asset_server, "ui/prompts/xbox_rt.png");
    icons.xbox_lb = load_prompt_icon(asset_server, "ui/prompts/xbox_lb.png");
    icons.xbox_lt = load_prompt_icon(asset_server, "ui/prompts/xbox_lt.png");
    icons.xbox_menu = load_prompt_icon(asset_server, "ui/prompts/xbox_button_menu.png");
    icons.key_space = load_prompt_icon(asset_server, "ui/prompts/keyboard_space.png");
    icons.key_j = load_prompt_icon(asset_server, "ui/prompts/keyboard_j.png");
    icons.key_k = load_prompt_icon(asset_server, "ui/prompts/keyboard_k.png");
    icons.key_l = load_prompt_icon(asset_server, "ui/prompts/keyboard_l.png");
    icons.key_e = load_prompt_icon(asset_server, "ui/prompts/keyboard_e.png");
    icons.key_q = load_prompt_icon(asset_server, "ui/prompts/keyboard_q.png");
    icons.key_esc = load_prompt_icon(asset_server, "ui/prompts/keyboard_escape.png");
}

fn load_story_ui_assets_gracefully(asset_server: &AssetServer, story_ui: &mut StoryUiAssets) {
    story_ui.title_key_art = load_prompt_icon(asset_server, "ui/title_key_art.png");
    story_ui.ending_diamonds_gate = load_prompt_icon(asset_server, "ui/ending_diamonds_gate.png");
    story_ui.ending_comms_2085 = load_prompt_icon(asset_server, "ui/ending_comms_2085.png");
    story_ui.ending_homecoming = load_prompt_icon(asset_server, "ui/ending_homecoming.png");
    story_ui.portrait_levy = load_prompt_icon(asset_server, "ui/portraits/levy.png");
    story_ui.portrait_mina = load_prompt_icon(asset_server, "ui/portraits/mina.png");
    story_ui.portrait_barnaby = load_prompt_icon(asset_server, "ui/portraits/barnaby.png");
    story_ui.portrait_vulcanus = load_prompt_icon(asset_server, "ui/portraits/vulcanus.png");
    story_ui.portrait_borealis = load_prompt_icon(asset_server, "ui/portraits/borealis.png");
    story_ui.portrait_vex9 = load_prompt_icon(asset_server, "ui/portraits/vex9.png");
    story_ui.portrait_architect = load_prompt_icon(asset_server, "ui/portraits/architect.png");
}

fn in_menu_state(state: Res<State<AppState>>, ending: Option<Res<EndingState>>) -> bool {
    matches!(
        state.get(),
        AppState::Title | AppState::Paused | AppState::Victory | AppState::GameOver
    ) || (*state.get() == AppState::Ending
        && ending.is_some_and(|e| e.beat >= 3 && e.beat_elapsed >= 0.20))
}

fn load_ui_audio_gracefully(asset_server: &AssetServer, ui_audio: &mut UiAudioAssets) {
    let click_path = "audio/ui/click1.wav";
    if Path::new("assets").join(click_path).exists() {
        ui_audio.click = Some(asset_server.load(click_path));
    } else {
        warn!(
            "Optional UI click SFX missing at assets/{}; continuing silently.",
            click_path
        );
    }

    let hover_path = "audio/ui/rollover2.wav";
    if Path::new("assets").join(hover_path).exists() {
        ui_audio.hover = Some(asset_server.load(hover_path));
    } else {
        warn!(
            "Optional UI hover SFX missing at assets/{}; continuing silently.",
            hover_path
        );
    }
}

fn play_ui_sfx(commands: &mut Commands, handle: &Option<Handle<AudioSource>>, volume: f32) {
    if volume <= 0.005 {
        return;
    }
    if let Some(source) = handle {
        commands.spawn((
            AudioPlayer::new(source.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume.clamp(0.0, 1.0))),
        ));
    }
}

fn spawn_icon_if_present(
    parent: &mut ChildSpawnerCommands,
    handle: &Option<Handle<Image>>,
    size_px: f32,
) {
    if let Some(img) = handle {
        parent.spawn((
            ImageNode::new(img.clone()),
            Node {
                width: Val::Px(size_px),
                height: Val::Px(size_px),
                ..default()
            },
        ));
    }
}

/// Title-menu stage entries, items 0-4 of the title menu: (kicker, name, stage, action).
const TITLE_STAGE_BUTTONS: [(&str, &str, StageId, MenuButtonAction); 5] = [
    ("PROLOGUE", "THE UNDERCITY", StageId::Prologue, MenuButtonAction::PlayPrologue),
    ("STAGE 1", "IRON FOUNDRY", StageId::Stage1Foundry, MenuButtonAction::PlayStage1),
    ("STAGE 2", "CRYO CONDUIT", StageId::Stage2Cryo, MenuButtonAction::PlayStage2),
    ("STAGE 3", "ORBITAL SPIRE", StageId::Stage3OrbitalSpire, MenuButtonAction::PlayStage3),
    ("STAGE 4", "AEGIS PRIME", StageId::Stage4AegisPrime, MenuButtonAction::PlayStage4),
];

/// Keepsakes found in `stage`, out of how many it hides.
fn title_keepsake_counts(stage: StageId, campaign: &CampaignState) -> (usize, usize) {
    crate::story::zone_keepsake_counts(campaign, stage)
}

/// A stage's saved progress in one line: best rank and keepsakes found.
pub(crate) fn title_stage_badge(stage: StageId, campaign: &CampaignState) -> String {
    let progress = title_stage_progress(stage, campaign);
    match campaign.stage_best_ranks[stage.index()].as_deref() {
        Some(rank) => format!("BEST RANK {rank}  •  {progress}"),
        None if campaign.is_cleared(stage) => format!("CLEARED  •  {progress}"),
        None => progress,
    }
}

/// The progress note under a stage's name on the title rail (its rank is on the medallion
/// beside it): keepsakes found once the stage is cleared, otherwise why there is nothing yet.
pub(crate) fn title_stage_progress(stage: StageId, campaign: &CampaignState) -> String {
    let ranked = campaign.stage_best_ranks[stage.index()].is_some();
    if ranked || campaign.is_cleared(stage) {
        let (found, total) = title_keepsake_counts(stage, campaign);
        format!("KEEPSAKES {found}/{total}")
    } else if stage == StageId::Stage4AegisPrime {
        "THE FINALE".to_string()
    } else {
        "NOT CLEARED YET".to_string()
    }
}

const RANK_COLOR_S: Color = Color::srgb(1.0, 0.78, 0.24);
const RANK_COLOR_A: Color = Color::srgb(0.30, 0.86, 1.0);
const RANK_COLOR_B: Color = Color::srgb(0.42, 0.90, 0.48);
const RANK_COLOR_C: Color = Color::srgb(0.70, 0.74, 0.82);
const RANK_COLOR_NONE: Color = Color::srgba(0.52, 0.60, 0.74, 0.5);

/// The rank medallion beside a stage on the title rail.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RankMedallion {
    pub letter: String,
    pub color: Color,
    /// `S` only: a solid, glowing gold coin with a dark letter instead of an outlined ring.
    pub filled: bool,
}

/// The medallion for a saved best rank (`S`, `A`, `B` or `C`, see
/// `ArenaScore::compute_stage_rank`). `None`, a stage never cleared, gives a dim empty `–`.
pub(crate) fn rank_medallion(rank: Option<&str>) -> RankMedallion {
    let (letter, color) = match rank {
        None => ("–", RANK_COLOR_NONE),
        Some("S") => ("S", RANK_COLOR_S),
        Some("A") => ("A", RANK_COLOR_A),
        Some("B") => ("B", RANK_COLOR_B),
        // `C`, and anything an older save might hold.
        Some(other) => (other, RANK_COLOR_C),
    };
    RankMedallion {
        letter: letter.to_string(),
        color,
        filled: rank == Some("S"),
    }
}

/// The medallion for `stage`'s saved best rank.
pub(crate) fn title_stage_medallion(stage: StageId, campaign: &CampaignState) -> RankMedallion {
    rank_medallion(campaign.stage_best_ranks[stage.index()].as_deref())
}

/// Left/Right on the title menu jumps between the rail's stage group (items 0-4) and its
/// system group (items 5-8), landing on the nearest row.
pub(crate) fn title_column_jump(index: usize) -> usize {
    if index < 5 { 5 + index.min(3) } else { index - 5 }
}

/// The title screen is laid out for 1280×720. Its sizes are written in those pixels and turned
/// into viewport-height units, so at 1080p (or any 16:9 window) it keeps the same proportions
/// instead of shrinking into the corner.
const TITLE_REF_HEIGHT: f32 = 720.0;

fn title_px(px: f32) -> Val {
    Val::Vh(px * 100.0 / TITLE_REF_HEIGHT)
}

fn title_font(px: f32) -> TextFont {
    TextFont {
        font_size: FontSize::Vh(px * 100.0 / TITLE_REF_HEIGHT),
        ..default()
    }
}

/// Tint of the shading behind the rail and the controls strip.
const TITLE_SHADE: Color = Color::srgb(0.02, 0.03, 0.07);
/// Width of the left rail at 720p; the key art has the rest of the screen.
const TITLE_RAIL_WIDTH: f32 = 440.0;
/// Rank medallion diameter at 720p.
const TITLE_MEDALLION: f32 = 32.0;
/// Gap between a stage's medallion and its name at 720p.
const TITLE_MEDALLION_GAP: f32 = 14.0;

/// A focusable entry on the title rail. Lit by `style_title_rail` (accent bar and a fill that
/// fades to the right), not the boxed `style_menu_buttons` look.
#[derive(Component)]
struct TitleRailItem;

/// The main label of title rail entry `.0`, brightened while that entry is lit.
#[derive(Component)]
struct TitleRailLabel(usize);

fn title_rail_item_node(height: f32) -> Node {
    Node {
        width: Val::Percent(100.0),
        height: title_px(height),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: title_px(TITLE_MEDALLION_GAP),
        padding: UiRect::horizontal(title_px(12.0)),
        border: UiRect::left(title_px(3.0)),
        ..default()
    }
}

fn spawn_title_icon(parent: &mut ChildSpawnerCommands, handle: &Option<Handle<Image>>, size: f32) {
    if let Some(img) = handle {
        parent.spawn((
            ImageNode::new(img.clone()),
            Node {
                width: title_px(size),
                height: title_px(size),
                flex_shrink: 0.0,
                ..default()
            },
        ));
    }
}

/// A small spaced-out caption followed by a hairline that fades to the right.
fn spawn_title_section_header(parent: &mut ChildSpawnerCommands, caption: &str, top: f32) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: title_px(10.0),
            margin: UiRect {
                top: title_px(top),
                bottom: title_px(6.0),
                ..default()
            },
            padding: UiRect::left(title_px(15.0)),
            ..default()
        })
        .with_children(|header| {
            header.spawn((
                Text::new(caption),
                title_font(10.0),
                LetterSpacing::Px(2.0),
                TextColor(COLOR_TEXT_MUTED.with_alpha(0.75)),
            ));
            header.spawn((
                Node {
                    flex_grow: 1.0,
                    height: Val::Px(1.0),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::auto(COLOR_BORDER_IDLE.with_alpha(0.8)),
                    ColorStop::auto(COLOR_BORDER_IDLE.with_alpha(0.0)),
                ])),
            ));
        });
}

/// A round rank badge: an outlined ring in the rank's colour, or a glowing gold coin for `S`.
fn spawn_rank_medallion(parent: &mut ChildSpawnerCommands, medallion: &RankMedallion) {
    let (fill, ring, letter) = if medallion.filled {
        (medallion.color, Color::srgb(1.0, 0.93, 0.66), Color::srgb(0.16, 0.10, 0.02))
    } else {
        (
            medallion.color.with_alpha(medallion.color.alpha() * 0.16),
            medallion.color,
            medallion.color,
        )
    };
    let mut coin = parent.spawn((
        Node {
            width: title_px(TITLE_MEDALLION),
            height: title_px(TITLE_MEDALLION),
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(title_px(2.0)),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(ring),
    ));
    if medallion.filled {
        coin.insert(BoxShadow::new(
            medallion.color.with_alpha(0.5),
            Val::ZERO,
            Val::ZERO,
            Val::ZERO,
            title_px(9.0),
        ));
    }
    coin.with_child((
        Text::new(medallion.letter.clone()),
        title_font(17.0),
        TextColor(letter),
    ));
}

/// A stage on the title rail: its rank medallion, then its name over its number and keepsakes.
fn spawn_title_stage_entry(
    parent: &mut ChildSpawnerCommands,
    (kicker, name, stage, action): (&str, &str, StageId, MenuButtonAction),
    campaign: &CampaignState,
    index: usize,
) {
    let badge = title_stage_badge(stage, campaign);
    parent
        .spawn((
            // The badge in the name keeps the medallion's rank readable in entity inspectors.
            Name::new(format!("TitleStage {kicker}: {name} ({badge})")),
            UiButton,
            Hovered::default(),
            action,
            MenuItemIndex(index),
            TitleRailItem,
            title_rail_item_node(46.0),
            BorderColor::all(Color::NONE),
            BackgroundGradient::default(),
        ))
        .with_children(|row| {
            spawn_rank_medallion(row, &title_stage_medallion(stage, campaign));
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: title_px(2.0),
                ..default()
            })
            .with_children(|lines| {
                lines.spawn((
                    Text::new(name),
                    title_font(17.0),
                    TextColor(COLOR_TEXT_PRIMARY),
                    TitleRailLabel(index),
                ));
                lines
                    .spawn((
                        Text::new(kicker),
                        title_font(10.5),
                        TextColor(COLOR_ACCENT_AMBER.with_alpha(0.9)),
                    ))
                    .with_child((
                        TextSpan::new(format!("  •  {}", title_stage_progress(stage, campaign))),
                        title_font(10.5),
                        TextColor(COLOR_TEXT_MUTED),
                    ));
            });
        });
}

/// A system entry on the title rail: its label, then (right-aligned) a note and a key cap.
fn spawn_title_utility_entry(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    note: Option<(&str, Color)>,
    key: Option<&str>,
    action: MenuButtonAction,
    index: usize,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            MenuItemIndex(index),
            TitleRailItem,
            title_rail_item_node(32.0),
            BorderColor::all(Color::NONE),
            BackgroundGradient::default(),
        ))
        .with_children(|row| {
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Text::new(label),
                title_font(14.0),
                TextColor(COLOR_TEXT_PRIMARY),
                TitleRailLabel(index),
            ));
            if let Some((note, color)) = note {
                row.spawn((Text::new(note), title_font(10.5), TextColor(color)));
            }
            if let Some(key) = key {
                row.spawn((
                    Node {
                        padding: UiRect::axes(title_px(5.0), title_px(1.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(title_px(3.0)),
                        ..default()
                    },
                    BorderColor::all(COLOR_BORDER_IDLE),
                    BackgroundColor(TITLE_SHADE.with_alpha(0.6)),
                ))
                .with_child((
                    Text::new(key),
                    title_font(10.0),
                    TextColor(COLOR_TEXT_MUTED),
                ));
            }
        });
}

/// The controls quick reference: a slim strip along the bottom, five columns of two.
fn spawn_title_controls_strip(parent: &mut ChildSpawnerCommands, icons: &PromptIconAssets) {
    let entries = [
        ("MOVE", &icons.stick_l, &None, "L-Stick/D-Pad | WASD"),
        ("JUMP", &icons.xbox_a, &icons.key_space, "A | Space/Z"),
        ("SABER", &icons.xbox_x, &icons.key_j, "X | J/X"),
        ("SMASH", &icons.stick_l, &icons.key_j, "R-Stick | U/V"),
        ("SPECIAL", &icons.xbox_b, &icons.key_k, "B | K/C"),
        ("BUSTER", &icons.xbox_rb, &icons.key_l, "RB/Y | L/Shift"),
        ("DASH", &icons.xbox_rt, &icons.key_e, "RT | E/Ctrl"),
        ("SHIELD", &icons.xbox_lb, &icons.key_q, "LB/LT | Q/F"),
        ("DIAMOND", &icons.stick_l, &None, "L3 | R"),
        ("TAUNT/PAUSE", &icons.xbox_menu, &icons.key_esc, "Select/Start | T/Esc"),
    ];
    parent
        .spawn((
            Name::new("TitleControlsStrip"),
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: title_px(6.0),
                padding: UiRect {
                    left: title_px(40.0),
                    right: title_px(40.0),
                    top: title_px(8.0),
                    bottom: title_px(14.0),
                },
                ..default()
            },
        ))
        .with_children(|strip| {
            strip.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(1.0),
                    margin: UiRect::bottom(title_px(3.0)),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::auto(COLOR_ACCENT_CYAN.with_alpha(0.45)),
                    ColorStop::auto(COLOR_ACCENT_CYAN.with_alpha(0.12)),
                    ColorStop::auto(COLOR_ACCENT_CYAN.with_alpha(0.0)),
                ])),
            ));
            strip
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|head| {
                    head.spawn((
                        Text::new("CONTROLS"),
                        title_font(10.0),
                        LetterSpacing::Px(2.0),
                        TextColor(COLOR_ACCENT_AMBER),
                    ))
                    .with_child((
                        TextSpan::new("   GAMEPAD | KEYBOARD"),
                        title_font(10.0),
                        TextColor(COLOR_TEXT_MUTED.with_alpha(0.8)),
                    ));
                    head.spawn((
                        Text::new("F1  FULL MOVESET & AERIALS   •   REMAP CONTROLS IN PAUSE"),
                        title_font(10.0),
                        TextColor(COLOR_TEXT_MUTED.with_alpha(0.8)),
                    ));
                });
            // Wraps (rather than overflowing) on a window narrower than 16:9.
            strip
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: title_px(16.0),
                    row_gap: title_px(5.0),
                    ..default()
                })
                .with_children(|grid| {
                    for column in 0..5 {
                        let pair = [entries[column], entries[column + 5]];
                        grid.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: title_px(5.0),
                            ..default()
                        })
                        .with_children(|col| {
                            for (label, pad_icon, key_icon, hint) in pair {
                                col.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: title_px(5.0),
                                    ..default()
                                })
                                .with_children(|cell| {
                                    spawn_title_icon(cell, pad_icon, 15.0);
                                    if key_icon.is_some() {
                                        spawn_title_icon(cell, key_icon, 15.0);
                                    } else if pad_icon.is_some() {
                                        // Keeps the text aligned with two-icon rows.
                                        cell.spawn(Node {
                                            width: title_px(15.0),
                                            flex_shrink: 0.0,
                                            ..default()
                                        });
                                    }
                                    cell.spawn((
                                        Text::new(label),
                                        title_font(10.5),
                                        TextColor(COLOR_TEXT_PRIMARY.with_alpha(0.85)),
                                    ))
                                    .with_child((
                                        TextSpan::new(format!("  {hint}")),
                                        title_font(10.5),
                                        TextColor(COLOR_TEXT_MUTED.with_alpha(0.85)),
                                    ));
                                });
                            }
                        });
                    }
                });
        });
}

/// The title screen: the key art full-bleed, a left rail (logo, the five stages with their
/// rank medallions, then the system entries) and a slim controls strip along the bottom. The
/// rail and strip sit on shading that fades out, so the art stays open on the right.
fn spawn_title_screen(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    icons: Res<PromptIconAssets>,
    story_ui: Res<StoryUiAssets>,
    dpad_cal: Res<DpadCalibration>,
    campaign: Res<CampaignState>,
) {
    focus.index = 0;
    focus.count = 9;
    focus.show_moveset_guide = false;
    focus.dispatch_log_page = None;

    commands
        .spawn((
            Name::new("TitleScreenRoot"),
            DespawnOnExit(AppState::Title),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(COLOR_OVERLAY_BG),
        ))
        .with_children(|root| {
            // Full-bleed pixel-art Title Key Art backdrop (Levy vs. Iron Titan: Vulcanus). The
            // 16:9 art covers the window like CSS `object-fit: cover` (as wide as the window or
            // as tall as it, whichever is larger, centred), so a window that isn't exactly
            // 16:9, such as a maximised one, crops a sliver of art instead of showing bars.
            if let Some(ref key_art) = story_ui.title_key_art {
                root.spawn(Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_child((
                    ImageNode {
                        image_mode: NodeImageMode::Stretch,
                        ..ImageNode::new(key_art.clone())
                    },
                    Node {
                        width: Val::Vh(100.0 * 16.0 / 9.0),
                        min_width: Val::Vw(100.0),
                        height: Val::Vw(100.0 * 9.0 / 16.0),
                        min_height: Val::Vh(100.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
            }
            // Shading: dark behind the rail, fading out into the art; and up from the bottom
            // behind the controls strip.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    top: Val::ZERO,
                    width: title_px(TITLE_RAIL_WIDTH + 190.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.95), 0.0),
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.9), 62.0),
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.55), 78.0),
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.0), 100.0),
                ])),
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    bottom: Val::ZERO,
                    width: Val::Percent(100.0),
                    height: title_px(140.0),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_top(vec![
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.9), 0.0),
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.72), 50.0),
                    ColorStop::percent(TITLE_SHADE.with_alpha(0.0), 100.0),
                ])),
            ));

            root.spawn((
                Name::new("TitleRail"),
                Node {
                    width: title_px(TITLE_RAIL_WIDTH),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    padding: UiRect {
                        left: title_px(40.0),
                        right: title_px(20.0),
                        top: title_px(20.0),
                        bottom: title_px(6.0),
                    },
                    ..default()
                },
            ))
            .with_children(|rail| {
                // Logo
                rail.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::left(title_px(15.0)),
                    margin: UiRect::bottom(title_px(18.0)),
                    ..default()
                })
                .with_children(|logo| {
                    let shadow = TextShadow {
                        offset: Vec2::new(3.0, 3.0),
                        color: Color::BLACK.with_alpha(0.65),
                    };
                    logo.spawn((
                        Text::new("VELOCITY"),
                        title_font(50.0),
                        LineHeight::RelativeToFont(1.0),
                        TextColor(COLOR_ACCENT_CYAN),
                        shadow,
                    ));
                    logo.spawn((
                        Text::new("// "),
                        title_font(50.0),
                        LineHeight::RelativeToFont(1.0),
                        TextColor(COLOR_ACCENT_AMBER),
                        shadow,
                    ))
                    .with_child((
                        TextSpan::new("BREAKER"),
                        title_font(50.0),
                        LineHeight::RelativeToFont(1.0),
                        TextColor(COLOR_TEXT_PRIMARY),
                    ));
                    logo.spawn((
                        Node {
                            width: title_px(220.0),
                            height: title_px(2.0),
                            margin: UiRect::vertical(title_px(10.0)),
                            ..default()
                        },
                        BackgroundGradient::from(LinearGradient::to_right(vec![
                            ColorStop::auto(COLOR_ACCENT_CYAN),
                            ColorStop::auto(COLOR_ACCENT_CYAN.with_alpha(0.0)),
                        ])),
                    ));
                    logo.spawn((
                        Text::new("1700s GRIT  •  2085 CHROME  •  FIVE ASPECT DIAMONDS"),
                        title_font(10.5),
                        TextColor(COLOR_ACCENT_AMBER.with_alpha(0.9)),
                    ));
                });

                // Up/Down walks all nine entries in order; Left/Right jumps between the
                // stage group and the system group (`title_column_jump`).
                spawn_title_section_header(rail, "CAMPAIGN", 0.0);
                rail.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: title_px(4.0),
                    ..default()
                })
                .with_children(|stages| {
                    for (i, entry) in TITLE_STAGE_BUTTONS.into_iter().enumerate() {
                        spawn_title_stage_entry(stages, entry, &campaign, i);
                    }
                });

                spawn_title_section_header(rail, "SYSTEM", 14.0);
                rail.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: title_px(2.0),
                    ..default()
                })
                .with_children(|system| {
                    spawn_title_utility_entry(
                        system,
                        "MOVESET & PAD MONITOR",
                        None,
                        Some("F1"),
                        MenuButtonAction::ToggleMovesetGuide,
                        5,
                    );
                    let (heard, total) = dispatch_log::campaign_dispatch_counts(&campaign);
                    let heard_note = format!("{heard}/{total} HEARD");
                    spawn_title_utility_entry(
                        system,
                        "DISPATCH LOG",
                        Some((&heard_note, COLOR_TEXT_MUTED)),
                        None,
                        MenuButtonAction::OpenDispatchLog,
                        6,
                    );
                    let (cal_label, cal_note) = if dpad_cal.is_active() {
                        ("RE-CALIBRATE D-PAD", Some(("OK", RANK_COLOR_B)))
                    } else {
                        ("CALIBRATE D-PAD", None)
                    };
                    spawn_title_utility_entry(
                        system,
                        cal_label,
                        cal_note,
                        Some("F2"),
                        MenuButtonAction::CalibrateDpad,
                        7,
                    );
                    let quit = MenuButtonAction::Quit;
                    spawn_title_utility_entry(system, "QUIT", None, None, quit, 8);
                });
            });

            spawn_title_controls_strip(root, &icons);
        });
}

fn spawn_playing_hud(
    mut commands: Commands,
    icons: Res<PromptIconAssets>,
    story_ui: Res<StoryUiAssets>,
) {
    commands
        .spawn((
            Name::new("PlayingHudRoot"),
            DespawnOnExit(AppState::Playing),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(16.0)),
                ..default()
            },
        ))
        .with_children(|hud| {
            // Crisp screen-tracked overhead `STUNNED!` pill badge positioned directly above Levy
            hud.spawn((
                PlayerStunTag,
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.14, 0.09, 0.02, 0.94)),
                BorderColor::all(Color::srgb(1.0, 0.88, 0.16)),
                ZIndex(40),
            ))
            .with_children(|tag| {
                tag.spawn((
                    Text::new("STUNNED!"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.95, 0.30)),
                ));
            });

            // Top bar — strict 3-zone Flexbox layout (Left 29% | Center 42% | Right 29%)
            // so Stage/Sector labels, Boss HP bar, and Collectibles/Timer NEVER overlap!
            hud.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|top| {
                // Zone 1 (Left 29%): Compact 2-line Stage + Sector badge, Stage 4 badge & Combo Counter
                top.spawn(Node {
                    width: Val::Percent(29.0),
                    max_width: Val::Percent(30.0),
                    flex_shrink: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    align_items: AlignItems::FlexStart,
                    ..default()
                })
                .with_children(|left| {
                    left.spawn((
                        StageInfoBadgeBox,
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            max_width: Val::Percent(100.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(COLOR_PANEL_BG),
                        BorderColor::all(COLOR_ACCENT_CYAN),
                    ))
                    .with_children(|badge| {
                        badge.spawn((
                            StageNameText,
                            Text::new("STAGE 1  •  IRON FOUNDRY"),
                            TextFont {
                                font_size: FontSize::Px(10.0),
                                ..default()
                            },
                            TextColor(COLOR_ACCENT_CYAN),
                        ));
                        badge.spawn((
                            ZoneHeaderText,
                            Text::new("SECTOR 1: OUTER DECK"),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(COLOR_TEXT_PRIMARY),
                        ));
                    });

                    left.spawn((
                        Stage4StatusBadgeBox,
                        Node {
                            display: Display::None,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.04, 0.12, 0.90)),
                        BorderColor::all(Color::srgb(1.0, 0.38, 0.24)),
                    ))
                    .with_children(|s4| {
                        s4.spawn((
                            Stage4StatusBadgeText,
                            Text::new("ERA: 2085 ORDER"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.72, 0.36)),
                        ));
                    });

                    left.spawn((
                        ComboBadgeText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(COLOR_ACCENT_AMBER),
                    ));
                });

                // Zone 2 (Center 42%): Ambush Wave Banner + Boss Health Bar + Story Comms + KO Banner
                top.spawn(Node {
                    width: Val::Percent(42.0),
                    max_width: Val::Percent(44.0),
                    flex_shrink: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|center| {
                    center.spawn((
                        EncounterBannerText,
                        Node {
                            display: Display::None,
                            ..default()
                        },
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(COLOR_ACCENT_AMBER),
                    ));

                    // Cinematic Boss Health Bar (compact 236px fill bar so it never clips side HUD zones!)
                    center
                        .spawn((
                            BossHudContainer,
                            Node {
                                display: Display::None,
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(8.0),
                                max_width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(COLOR_PANEL_BG),
                            BorderColor::all(Color::srgb(0.95, 0.32, 0.18)),
                        ))
                        .with_children(|boss_row| {
                            if let Some(ref v_port) = story_ui.portrait_vulcanus {
                                boss_row
                                    .spawn((
                                        Node {
                                            width: Val::Px(36.0),
                                            height: Val::Px(36.0),
                                            flex_shrink: 0.0,
                                            border: UiRect::all(Val::Px(1.0)),
                                            ..default()
                                        },
                                        BorderColor::all(COLOR_ACCENT_AMBER),
                                    ))
                                    .with_children(|frame| {
                                        frame.spawn((
                                            BossPortraitImage,
                                            ImageNode::new(v_port.clone()),
                                            Node {
                                                width: Val::Percent(100.0),
                                                height: Val::Percent(100.0),
                                                ..default()
                                            },
                                        ));
                                    });
                            }
                            boss_row
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: Val::Px(3.0),
                                    ..default()
                                })
                                .with_children(|boss_box| {
                                    boss_box.spawn((
                                        BossNameText,
                                        Text::new("VULCANUS  •  PHASE 1"),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_ACCENT_AMBER),
                                    ));
                                    boss_box
                                        .spawn((
                                            Node {
                                                width: Val::Px(236.0),
                                                height: Val::Px(12.0),
                                                border: UiRect::all(Val::Px(1.0)),
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgb(0.08, 0.05, 0.08)),
                                            BorderColor::all(COLOR_BORDER_IDLE),
                                        ))
                                        .with_children(|bar_bg| {
                                            bar_bg.spawn((
                                                BossHpFillBar,
                                                Node {
                                                    width: Val::Percent(100.0),
                                                    height: Val::Percent(100.0),
                                                    ..default()
                                                },
                                                BackgroundColor(Color::srgb(0.96, 0.24, 0.20)),
                                            ));
                                        });
                                    // Super-Armor Breakout pressure meter under the HP bar.
                                    boss_armor_meter::spawn_boss_armor_meter(boss_box);
                                });
                        });

                    // Live Story Bible Comms Radio Panel (Levy, Mina, Barnaby, Bosses)
                    center
                        .spawn((
                            StoryCommsOverlay,
                            Node {
                                display: Display::None,
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(10.0),
                                max_width: Val::Px(490.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.03, 0.05, 0.10, 0.94)),
                            BorderColor::all(COLOR_ACCENT_CYAN),
                        ))
                        .with_children(|comms| {
                            comms
                                .spawn((
                                    Node {
                                        width: Val::Px(54.0),
                                        height: Val::Px(54.0),
                                        flex_shrink: 0.0,
                                        border: UiRect::all(Val::Px(1.0)),
                                        ..default()
                                    },
                                    BorderColor::all(COLOR_ACCENT_CYAN),
                                ))
                                .with_children(|pframe| {
                                    let default_img = story_ui
                                        .portrait_levy
                                        .clone()
                                        .unwrap_or_default();
                                    pframe.spawn((
                                        StoryCommsPortraitImage,
                                        ImageNode::new(default_img),
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                    ));
                                });

                            comms
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(4.0),
                                    max_width: Val::Px(400.0),
                                    ..default()
                                })
                                .with_children(|col| {
                                    col.spawn(Node {
                                        width: Val::Percent(100.0),
                                        justify_content: JustifyContent::SpaceBetween,
                                        column_gap: Val::Px(10.0),
                                        ..default()
                                    })
                                    .with_children(|hdr| {
                                        hdr.spawn((
                                            StoryCommsSpeakerText,
                                            Text::new("LEVY"),
                                            TextFont {
                                                font_size: FontSize::Px(11.0),
                                                ..default()
                                            },
                                            TextColor(COLOR_ACCENT_CYAN),
                                        ));
                                        hdr.spawn((
                                            StoryCommsHintText,
                                            Text::new("[SELECT / ENTER: NEXT]"),
                                            TextFont {
                                                font_size: FontSize::Px(10.0),
                                                ..default()
                                            },
                                            TextColor(COLOR_TEXT_MUTED),
                                        ));
                                    });
                                    col.spawn((
                                        StoryCommsBodyText,
                                        Text::new(""),
                                        TextFont {
                                            font_size: FontSize::Px(12.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_PRIMARY),
                                    ));
                                });
                        });

                    center.spawn((
                        KoBannerText { timer: 0.0 },
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(24.0),
                            ..default()
                        },
                        TextColor(COLOR_ACCENT_AMBER),
                    ));
                });

                // Zone 3 (Right 29%): Row 1 = Speedrun Timer + Pause pill; Row 2 = Collectibles & KOs pill
                top.spawn(Node {
                    width: Val::Percent(29.0),
                    max_width: Val::Percent(30.0),
                    flex_shrink: 1.0,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|right_col| {
                    right_col
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(6.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|right| {
                            right
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(4.0)),
                                        ..default()
                                    },
                                    BackgroundColor(COLOR_PANEL_BG),
                                    BorderColor::all(COLOR_ACCENT_CYAN),
                                ))
                                .with_children(|timer_box| {
                                    timer_box.spawn((
                                        StageTimerText,
                                        Text::new("00:00.00"),
                                        TextFont {
                                            font_size: FontSize::Px(13.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_ACCENT_CYAN),
                                    ));
                                });

                            right
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        column_gap: Val::Px(5.0),
                                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::all(Val::Px(4.0)),
                                        ..default()
                                    },
                                    BackgroundColor(COLOR_PANEL_BG),
                                    BorderColor::all(COLOR_BORDER_IDLE),
                                ))
                                .with_children(|hint| {
                                    spawn_icon_if_present(hint, &icons.xbox_menu, 16.0);
                                    spawn_icon_if_present(hint, &icons.key_esc, 16.0);
                                    hint.spawn((
                                        Text::new("PAUSE"),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_ACCENT_AMBER),
                                    ));
                                });
                        });

                    right_col
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(COLOR_PANEL_BG),
                            BorderColor::all(COLOR_BORDER_IDLE),
                        ))
                        .with_children(|stats_pill| {
                            stats_pill.spawn((
                                StageCollectiblesText,
                                Text::new("CORES 0/0  •  KEEPSAKES 0/3  •  KOs 0"),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(COLOR_TEXT_PRIMARY),
                            ));
                        });
                });
            });

            // Bottom bar: Smash % HUD cards (left) + live telemetry (right)
            hud.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexEnd,
                ..default()
            })
            .with_children(|bottom| {
                // Smash % group (Live Move Callout + P1 + Last Struck Target)
                bottom
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        align_items: AlignItems::FlexStart,
                        ..default()
                    })
                    .with_children(|left_col| {
                        left_col
                            .spawn((
                                AspectToastBox,
                                Node {
                                    display: Display::None,
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                    border: UiRect::all(Val::Px(1.5)),
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.04, 0.05, 0.11, 0.94)),
                                BorderColor::all(COLOR_ACCENT_CYAN),
                            ))
                            .with_children(|toast| {
                                toast.spawn((
                                    AspectToastText,
                                    Text::new(""),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(COLOR_TEXT_PRIMARY),
                                ));
                            });
                        left_col.spawn((
                            MoveCalloutText,
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(COLOR_ACCENT_AMBER),
                        ));
                        left_col
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(12.0),
                                align_items: AlignItems::FlexEnd,
                                ..default()
                            })
                            .with_children(|cards| {
                                cards
                                    .spawn((
                                        Node {
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Center,
                                            column_gap: Val::Px(10.0),
                                            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                            border: UiRect::all(Val::Px(2.0)),
                                            border_radius: BorderRadius::all(Val::Px(4.0)),
                                            ..default()
                                        },
                                        BackgroundColor(COLOR_PANEL_BG),
                                        BorderColor::all(COLOR_ACCENT_CYAN),
                                    ))
                                    .with_children(|card| {
                                        if let Some(ref levy_img) = story_ui.portrait_levy {
                                            card.spawn((
                                                Node {
                                                    width: Val::Px(52.0),
                                                    height: Val::Px(52.0),
                                                    border: UiRect::all(Val::Px(1.0)),
                                                    ..default()
                                                },
                                                BorderColor::all(COLOR_ACCENT_CYAN),
                                            ))
                                            .with_children(|pf| {
                                                pf.spawn((
                                                    ImageNode::new(levy_img.clone()),
                                                    Node {
                                                        width: Val::Percent(100.0),
                                                        height: Val::Percent(100.0),
                                                        ..default()
                                                    },
                                                ));
                                            });
                                        }
                                        card.spawn(Node {
                                            flex_direction: FlexDirection::Column,
                                            row_gap: Val::Px(2.0),
                                            ..default()
                                        })
                                        .with_children(|pct| {
                                            pct.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                align_items: AlignItems::Center,
                                                column_gap: Val::Px(8.0),
                                                ..default()
                                            })
                                            .with_children(|hdr| {
                                                hdr.spawn((
                                                    Text::new("P1  LEVY"),
                                                    TextFont {
                                                        font_size: FontSize::Px(11.0),
                                                        ..default()
                                                    },
                                                    TextColor(COLOR_ACCENT_CYAN),
                                                ));
                                                // 3 Crisp Rift Diamond Smash Stock icons!
                                                hdr.spawn(Node {
                                                    flex_direction: FlexDirection::Row,
                                                    align_items: AlignItems::Center,
                                                    column_gap: Val::Px(5.0),
                                                    ..default()
                                                })
                                                .with_children(|stock_row| {
                                                    for slot in 0..STARTING_PLAYER_STOCKS {
                                                        stock_row.spawn((
                                                            StockIconBadge(slot),
                                                            Node {
                                                                width: Val::Px(11.0),
                                                                height: Val::Px(11.0),
                                                                border: UiRect::all(Val::Px(1.5)),
                                                                border_radius: BorderRadius::all(
                                                                    Val::Px(2.0),
                                                                ),
                                                                ..default()
                                                            },
                                                            BackgroundColor(COLOR_ACCENT_CYAN),
                                                            BorderColor::all(Color::srgb(
                                                                0.86, 0.98, 1.0,
                                                            )),
                                                        ));
                                                    }
                                                    stock_row.spawn((
                                                        StockCountText,
                                                        Text::new("3/3"),
                                                        TextFont {
                                                            font_size: FontSize::Px(10.0),
                                                            ..default()
                                                        },
                                                        TextColor(COLOR_TEXT_PRIMARY),
                                                    ));
                                                });
                                            });
                                            pct.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                align_items: AlignItems::Center,
                                                column_gap: Val::Px(8.0),
                                                ..default()
                                            })
                                            .with_children(|pct_row| {
                                                pct_row.spawn((
                                                    PlayerPercentText,
                                                    Text::new("0%"),
                                                    TextFont {
                                                        font_size: FontSize::Px(32.0),
                                                        ..default()
                                                    },
                                                    TextColor(COLOR_TEXT_PRIMARY),
                                                ));
                                                pct_row
                                                    .spawn((
                                                        OverchargeHudBadge,
                                                        Node {
                                                            display: Display::None,
                                                            flex_direction: FlexDirection::Row,
                                                            align_items: AlignItems::Center,
                                                            padding: UiRect::axes(
                                                                Val::Px(7.0),
                                                                Val::Px(3.0),
                                                            ),
                                                            border: UiRect::all(Val::Px(1.5)),
                                                            border_radius: BorderRadius::all(
                                                                Val::Px(4.0),
                                                            ),
                                                            ..default()
                                                        },
                                                        BackgroundColor(Color::srgba(
                                                            0.34, 0.08, 0.06, 0.94,
                                                        )),
                                                        BorderColor::all(Color::srgb(
                                                            1.0, 0.72, 0.24,
                                                        )),
                                                    ))
                                                    .with_children(|pill| {
                                                        pill.spawn((
                                                            OverchargeHudText,
                                                            Text::new("OVERCHARGE 1.5x 6.0s"),
                                                            TextFont {
                                                                font_size: FontSize::Px(10.0),
                                                                ..default()
                                                            },
                                                            TextColor(Color::srgb(
                                                                1.0, 0.88, 0.42,
                                                            )),
                                                        ));
                                                    });
                                            });
                                            // Breaker Gauge: fills from hits and KOs; full powers
                                            // BREAKER ART (Guard + Special).
                                            pct.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                align_items: AlignItems::Center,
                                                column_gap: Val::Px(6.0),
                                                ..default()
                                            })
                                            .with_children(|gauge_row| {
                                                gauge_row
                                                    .spawn((
                                                        Node {
                                                            width: Val::Px(BREAKER_GAUGE_BAR_WIDTH),
                                                            height: Val::Px(7.0),
                                                            border: UiRect::all(Val::Px(1.0)),
                                                            border_radius: BorderRadius::all(
                                                                Val::Px(2.0),
                                                            ),
                                                            ..default()
                                                        },
                                                        BackgroundColor(Color::srgba(
                                                            0.04, 0.06, 0.12, 0.92,
                                                        )),
                                                        BorderColor::all(COLOR_BORDER_IDLE),
                                                    ))
                                                    .with_children(|track| {
                                                        track.spawn((
                                                            BreakerGaugeFill,
                                                            Node {
                                                                width: Val::Px(0.0),
                                                                height: Val::Percent(100.0),
                                                                ..default()
                                                            },
                                                            BackgroundColor(COLOR_ACCENT_CYAN),
                                                        ));
                                                    });
                                                gauge_row.spawn((
                                                    BreakerGaugeLabel,
                                                    Text::new("BREAKER"),
                                                    TextFont {
                                                        font_size: FontSize::Px(9.0),
                                                        ..default()
                                                    },
                                                    TextColor(COLOR_TEXT_PRIMARY),
                                                ));
                                            });
                                            pct.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                align_items: AlignItems::Center,
                                                column_gap: Val::Px(6.0),
                                                ..default()
                                            })
                                            .with_children(|aspect_row| {
                                                aspect_row.spawn((
                                                    AspectDiamondBadgeText,
                                                    Text::new("RIFT [CYAN]"),
                                                    TextFont {
                                                        font_size: FontSize::Px(10.0),
                                                        ..default()
                                                    },
                                                    TextColor(COLOR_ACCENT_CYAN),
                                                ));
                                                aspect_row
                                                    .spawn((
                                                        AspectSwapHintBadge,
                                                        Node {
                                                            flex_direction: FlexDirection::Row,
                                                            align_items: AlignItems::Center,
                                                            column_gap: Val::Px(3.0),
                                                            padding: UiRect::axes(
                                                                Val::Px(5.0),
                                                                Val::Px(1.0),
                                                            ),
                                                            border: UiRect::all(Val::Px(1.0)),
                                                            border_radius: BorderRadius::all(
                                                                Val::Px(3.0),
                                                            ),
                                                            ..default()
                                                        },
                                                        BackgroundColor(Color::srgba(
                                                            0.06, 0.10, 0.18, 0.92,
                                                        )),
                                                        BorderColor::all(COLOR_BORDER_IDLE),
                                                    ))
                                                    .with_children(|swap_pill| {
                                                        spawn_icon_if_present(
                                                            swap_pill,
                                                            &icons.xbox_rb,
                                                            15.0,
                                                        );
                                                        swap_pill.spawn((
                                                            AspectSwapHintText,
                                                            Text::new("[R1] SWAP"),
                                                            TextFont {
                                                                font_size: FontSize::Px(9.0),
                                                                ..default()
                                                            },
                                                            TextColor(COLOR_TEXT_MUTED),
                                                        ));
                                                    });
                                            });
                                        });
                                    });

                                cards
                                    .spawn((
                                        Node {
                                            flex_direction: FlexDirection::Column,
                                            padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                                            border: UiRect::all(Val::Px(2.0)),
                                            border_radius: BorderRadius::all(Val::Px(4.0)),
                                            ..default()
                                        },
                                        BackgroundColor(COLOR_PANEL_BG),
                                        BorderColor::all(COLOR_ACCENT_AMBER),
                                    ))
                                    .with_children(|pct| {
                                        pct.spawn((
                                            Text::new("TARGET  SMASH %"),
                                            TextFont {
                                                font_size: FontSize::Px(11.0),
                                                ..default()
                                            },
                                            TextColor(COLOR_TEXT_MUTED),
                                        ));
                                        pct.spawn((
                                            TargetPercentText,
                                            Text::new("0%"),
                                            TextFont {
                                                font_size: FontSize::Px(32.0),
                                                ..default()
                                            },
                                            TextColor(COLOR_TEXT_PRIMARY),
                                        ));
                                        pct.spawn((
                                            TargetHitDetailText,
                                            Text::new("STRIKE ENEMY TO TEST KB"),
                                            TextFont {
                                                font_size: FontSize::Px(10.0),
                                                ..default()
                                            },
                                            TextColor(COLOR_ACCENT_AMBER),
                                        ));
                                    });
                            });
                    });

                bottom
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::FlexEnd,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(COLOR_PANEL_BG),
                        BorderColor::all(COLOR_BORDER_IDLE),
                    ))
                    .with_children(|telemetry| {
                        telemetry
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|strip| {
                                for (icon, tag) in [
                                    (&icons.xbox_x, "MELEE"),
                                    (&icons.xbox_b, "SPECIAL"),
                                    (&icons.xbox_y, "BUSTER"),
                                    (&icons.xbox_rb, "SWAP"),
                                    (&icons.xbox_rt, "DASH"),
                                    (&icons.xbox_lt, "SHIELD"),
                                ] {
                                    spawn_icon_if_present(strip, icon, 16.0);
                                    strip.spawn((
                                        Text::new(tag),
                                        TextFont {
                                            font_size: FontSize::Px(10.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_MUTED),
                                    ));
                                }
                            });

                        telemetry.spawn((
                            InputReadoutText,
                            Text::new("MOVE (0.00, 0.00)  |  ACTIONS: READY"),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(COLOR_ACCENT_CYAN),
                        ));
                    });
            });
        });
}

fn spawn_pause_overlay(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    audio_settings: Res<AudioSettings>,
    control_cfg: Res<ControlConfig>,
    primary_window: Query<&Window, With<PrimaryWindow>>,
) {
    focus.index = 0;
    focus.count = 14;
    focus.show_moveset_guide = false;
    focus.dispatch_log_page = None;
    let is_borderless = primary_window
        .single()
        .is_ok_and(|w| !matches!(w.mode, WindowMode::Windowed));

    commands
        .spawn((
            Name::new("PauseOverlayRoot"),
            DespawnOnExit(AppState::Paused),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(COLOR_OVERLAY_BG),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::axes(Val::Px(36.0), Val::Px(18.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(COLOR_ACCENT_AMBER),
            ))
            .with_children(|modal| {
                modal.spawn((
                    Text::new("PAUSED  •  SMASH CONFIG"),
                    TextFont {
                        font_size: FontSize::Px(28.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));

                spawn_compact_menu_button(modal, "RESUME  [ESC / START]", MenuButtonAction::Resume, 0);
                spawn_config_button(
                    modal,
                    format!(
                        "DISPLAY [F11]: < {} >",
                        if is_borderless { "BORDERLESS FULL" } else { "WINDOWED" }
                    ),
                    MenuButtonAction::DisplayMode,
                    1,
                    DisplayModeLabel,
                );
                spawn_config_button(
                    modal,
                    format!("SHIELD BTN: < {} >", control_cfg.shield_mode.label()),
                    MenuButtonAction::ShieldMode,
                    2,
                    ShieldModeLabel,
                );
                spawn_config_button(
                    modal,
                    format!("LAYOUT: < {} >", control_cfg.layout.label()),
                    MenuButtonAction::ControlLayout,
                    3,
                    LayoutModeLabel,
                );
                spawn_config_button(
                    modal,
                    format!(
                        "TAP-JUMP (UP): < {} >",
                        if control_cfg.tap_jump { "ON" } else { "OFF" }
                    ),
                    MenuButtonAction::TapJump,
                    4,
                    TapJumpLabel,
                );
                spawn_config_button(
                    modal,
                    format!(
                        "SMASH CHARGE: < {} >",
                        if control_cfg.smash_charge { "ON" } else { "OFF" }
                    ),
                    MenuButtonAction::SmashCharge,
                    5,
                    SmashChargeLabel,
                );
                spawn_config_button(
                    modal,
                    format!("MASTER VOLUME: < {:3.0}% >", audio_settings.master_volume * 100.0),
                    MenuButtonAction::MasterVolume,
                    6,
                    MasterVolumeLabel,
                );
                spawn_config_button(
                    modal,
                    format!("MUSIC VOLUME: < {:3.0}% >", audio_settings.music_volume * 100.0),
                    MenuButtonAction::MusicVolume,
                    7,
                    MusicVolumeLabel,
                );
                spawn_config_button(
                    modal,
                    format!("SFX VOLUME: < {:3.0}% >", audio_settings.sfx_volume * 100.0),
                    MenuButtonAction::SfxVolume,
                    8,
                    SfxVolumeLabel,
                );
                spawn_compact_menu_button(
                    modal,
                    "MOVESET GUIDE & PAD MONITOR  [F1]",
                    MenuButtonAction::ToggleMovesetGuide,
                    9,
                );
                spawn_compact_menu_button(
                    modal,
                    "CALIBRATE D-PAD  [F2]",
                    MenuButtonAction::CalibrateDpad,
                    10,
                );
                spawn_compact_menu_button(modal, "RESTART STAGE", MenuButtonAction::RestartStage, 11);
                spawn_compact_menu_button(modal, "RETURN TO TITLE", MenuButtonAction::ReturnToTitle, 12);
                spawn_compact_menu_button(modal, "QUIT", MenuButtonAction::Quit, 13);
                modal.spawn((
                    Text::new("TIP: Left/Right adjusts options  •  If Right D-Pad triggers Shield, switch SHIELD BTN to LT ONLY or press F2!"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_MUTED),
                ));
            });
        });
}

fn spawn_compact_menu_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: MenuButtonAction,
    index: usize,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            MenuItemIndex(index),
            Node {
                width: Val::Px(420.0),
                height: Val::Px(34.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(COLOR_BTN_IDLE),
            BorderColor::all(COLOR_BORDER_IDLE),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(COLOR_TEXT_PRIMARY),
            ));
        });
}

fn spawn_config_button<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: String,
    action: MenuButtonAction,
    index: usize,
    marker: M,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            MenuItemIndex(index),
            Node {
                width: Val::Px(420.0),
                height: Val::Px(34.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(COLOR_BTN_IDLE),
            BorderColor::all(COLOR_BORDER_IDLE),
        ))
        .with_children(|btn| {
            btn.spawn((
                marker,
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(COLOR_TEXT_PRIMARY),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_victory_screen(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    campaign: Res<CampaignState>,
    stocks: Res<PlayerStocks>,
    score: Res<ArenaScore>,
    combo: Res<ComboTracker>,
    run_timer: Res<StageRunTimer>,
    comms: Res<StoryCommsState>,
    story_ui: Res<StoryUiAssets>,
) {
    focus.index = 0;
    focus.count = 3;

    let stage = campaign.active_stage;
    let total = run_timer.elapsed_secs.max(0.0);
    let mins = (total / 60.0).floor() as u32;
    let secs = (total % 60.0).floor() as u32;
    let cs = (total.fract() * 100.0).floor() as u32;
    let rank = score.compute_stage_rank_with_stocks(
        total,
        combo.best_hits,
        stocks.remaining,
        stocks.continues_used,
    );

    let act_clear = !campaign.is_final_act();
    let relic_names = act_relic_names(stage, campaign.active_act());
    let keepsakes_summary: String = relic_names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            if comms.found_relics[i] {
                format!("[X] {name}")
            } else {
                format!("[ ] {name}")
            }
        })
        .collect::<Vec<_>>()
        .join("   •   ");

    let stage_header = if act_clear {
        format!(
            "ACT {} CLEAR!   •   RANK  {rank}",
            campaign.active_act_meta().number
        )
    } else if stage == StageId::Prologue {
        format!("PROLOGUE CLEAR!   •   RANK  {rank}")
    } else {
        format!("STAGE {} CLEAR!   •   RANK  {rank}", stage.number())
    };
    let next_act_line = if act_clear {
        format!(
            "{} DOWN  •  NEXT: {}",
            campaign.active_act_meta().boss_title,
            stage.act(campaign.active_act() + 1).title
        )
    } else {
        String::new()
    };
    let diamond_subtitle = match stage {
        _ if act_clear => next_act_line.as_str(),
        StageId::Prologue => "THE RIFT DIAMOND IS AWAKE  •  THE SLUM GATE IS OPEN",
        StageId::Stage1Foundry => {
            "FORGE DIAMOND UNLOCKED  (1 / 4 ASPECT DIAMONDS)  •  VULCANUS DEFEATED"
        }
        StageId::Stage2Cryo => {
            "STASIS DIAMOND UNLOCKED  (2 / 4 ASPECT DIAMONDS)  •  BOREALIS DEFEATED"
        }
        StageId::Stage3OrbitalSpire => {
            "VOLT DIAMOND UNLOCKED  (3 / 4 ASPECT DIAMONDS)  •  VEX-9 DEFEATED"
        }
        StageId::Stage4AegisPrime => {
            "CORE DIAMOND UNLOCKED  (ALL 5 ASPECT DIAMONDS!)  •  THE ARCHITECT DEFEATED"
        }
    };

    commands
        .spawn((
            Name::new("VictoryScreenRoot"),
            DespawnOnExit(AppState::Victory),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(COLOR_OVERLAY_BG),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    padding: UiRect::axes(Val::Px(44.0), Val::Px(28.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(COLOR_ACCENT_CYAN),
            ))
            .with_children(|card| {
                // Levy & Mina Victory Portraits Row
                if story_ui.portrait_levy.is_some() || story_ui.portrait_mina.is_some() {
                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(14.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        for (img_opt, border_col) in [
                            (&story_ui.portrait_levy, COLOR_ACCENT_CYAN),
                            (&story_ui.portrait_mina, COLOR_ACCENT_AMBER),
                        ] {
                            if let Some(img) = img_opt {
                                row.spawn((
                                    Node {
                                        width: Val::Px(64.0),
                                        height: Val::Px(64.0),
                                        border: UiRect::all(Val::Px(2.0)),
                                        ..default()
                                    },
                                    BorderColor::all(border_col),
                                ))
                                .with_children(|pf| {
                                    pf.spawn((
                                        ImageNode::new(img.clone()),
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                    ));
                                });
                            }
                        }
                    });
                }

                card.spawn((
                    Text::new(stage_header),
                    TextFont {
                        font_size: FontSize::Px(40.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));
                card.spawn((
                    Text::new(diamond_subtitle),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));
                let stock_note = if stocks.continues_used > 0 {
                    format!(
                        "STOCKS: {}/{}  (CONTINUE USED • MAX RANK A)",
                        stocks.remaining, stocks.max
                    )
                } else {
                    format!("STOCKS: {}/{}", stocks.remaining, stocks.max)
                };
                card.spawn((
                    Text::new(format!(
                        "TIME: {mins:02}:{secs:02}.{cs:02}  |  {}  |  KOs: {}  |  BEST COMBO: {}  |  CORES: {}/{}  |  KEEPSAKES: {}/{}",
                        stock_note,
                        score.ko_count,
                        combo.best_hits,
                        score.cores_collected,
                        score.cores_total,
                        score.relics_collected,
                        score.relics_total
                    )),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_PRIMARY),
                ));
                card.spawn((
                    Text::new(format!("1700s KEEPSAKES:  {keepsakes_summary}")),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_MUTED),
                ));

                let epilogue = match stage {
                    _ if act_clear => {
                        if score.relics_collected >= 3 {
                            "MINA: \"Every keepsake in the warrens, and the Foreman's crew scrapped. The Citadel's next, cowboy.\""
                        } else {
                            "LEVY: \"Warrens are behind me. Next stop's the Citadel, and whatever's burning at the top of it.\""
                        }
                    }
                    StageId::Prologue => {
                        if score.relics_collected >= 1 {
                            "LEVY: \"Her ribbon's safe in my coat. Now point me at that Foundry.\""
                        } else {
                            "MINA: \"Next stop: the Foundry Citadel. Try not to fall out of any more skies.\""
                        }
                    }
                    StageId::Stage4AegisPrime => {
                        "LEVY: \"All five Diamonds aligned. The Temporal Gate is ours—I'm heading home.\""
                    }
                    StageId::Stage3OrbitalSpire => {
                        if comms.all_stage1_relics_found() || score.relics_collected >= 3 {
                            "MINA: \"Volt Diamond AND every Spire keepsake secured! Next stop: AEGIS PRIME and The Architect!\""
                        } else {
                            "LEVY: \"Three Diamonds down, one left to crack the Chrono-Core. Hold fast back home—I'm almost there.\""
                        }
                    }
                    StageId::Stage2Cryo => {
                        if comms.all_stage1_relics_found() || score.relics_collected >= 3 {
                            "MINA: \"Stasis Diamond AND every frozen keepsake recovered! Press R/L3 to cycle Aspects—next stop: Vex-9 atop The Orbital Spire!\""
                        } else {
                            "LEVY: \"Two Diamonds down, two left before the portal opens home. Next target: The Orbital Spire.\""
                        }
                    }
                    StageId::Stage1Foundry => {
                        if comms.all_stage1_relics_found() || score.relics_collected >= 3 {
                            "MINA: \"All three 1700s keepsakes intact... Forge Diamond unlocked! Next stop: The Cryo Conduit.\""
                        } else {
                            "LEVY: \"One Diamond down, three to go. Hold on back home—I'm coming.\""
                        }
                    }
                };
                card.spawn((
                    Text::new(epilogue),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));

                card.spawn(Node {
                    margin: UiRect::top(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|btns| {
                    match stage {
                        _ if act_clear => {
                            let next = stage.act(campaign.active_act() + 1);
                            spawn_menu_button(
                                btns,
                                &format!("CONTINUE: {}  [ENTER / A]", next.title),
                                MenuButtonAction::ContinueToNextAct,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                &format!("REPLAY {}", campaign.active_act_meta().title),
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                        StageId::Prologue => {
                            spawn_menu_button(
                                btns,
                                "NEXT STAGE: IRON FOUNDRY  [ENTER / A]",
                                MenuButtonAction::PlayStage1,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                "REPLAY PROLOGUE",
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                        StageId::Stage1Foundry => {
                            spawn_menu_button(
                                btns,
                                "NEXT STAGE: CRYO CONDUIT  [ENTER / A]",
                                MenuButtonAction::PlayStage2,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                "REPLAY STAGE 1 (WITH FORGE DIAMOND!)",
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                        StageId::Stage2Cryo => {
                            spawn_menu_button(
                                btns,
                                "NEXT STAGE: ORBITAL SPIRE  [ENTER / A]",
                                MenuButtonAction::PlayStage3,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                "REPLAY STAGE 2 (WITH STASIS DIAMOND!)",
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                        StageId::Stage3OrbitalSpire => {
                            spawn_menu_button(
                                btns,
                                "NEXT STAGE: AEGIS PRIME (FINALE!)  [ENTER / A]",
                                MenuButtonAction::PlayStage4,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                "REPLAY STAGE 3 (WITH VOLT DIAMOND!)",
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                        StageId::Stage4AegisPrime => {
                            spawn_menu_button(
                                btns,
                                "REPLAY CAMPAIGN WITH CORE DIAMOND (STAGE 1)",
                                MenuButtonAction::PlayStage1,
                                0,
                            );
                            spawn_menu_button(
                                btns,
                                "REPLAY STAGE 4: AEGIS PRIME",
                                MenuButtonAction::RestartStage,
                                1,
                            );
                        }
                    }
                    spawn_menu_button(btns, "RETURN TO TITLE", MenuButtonAction::ReturnToTitle, 2);
                });
            });
        });
}

/// Dramatic `STAGE FAILED` screen shown when Levy loses all 3 Smash Stocks.
fn spawn_game_over_screen(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    campaign: Res<CampaignState>,
    score: Res<ArenaScore>,
    story_ui: Res<StoryUiAssets>,
) {
    focus.index = 0;
    focus.count = 3;
    focus.show_moveset_guide = false;
    focus.dispatch_log_page = None;

    let stage = campaign.active_stage;

    commands
        .spawn((
            Name::new("GameOverScreenRoot"),
            DespawnOnExit(AppState::GameOver),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.01, 0.02, 0.84)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    padding: UiRect::axes(Val::Px(46.0), Val::Px(28.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(Color::srgb(0.96, 0.24, 0.30)),
            ))
            .with_children(|card| {
                if let Some(ref levy_img) = story_ui.portrait_levy {
                    card.spawn((
                        Node {
                            width: Val::Px(64.0),
                            height: Val::Px(64.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(0.96, 0.24, 0.30)),
                    ))
                    .with_children(|pf| {
                        pf.spawn((
                            ImageNode::new(levy_img.clone()),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                        ));
                    });
                }

                card.spawn((
                    Text::new("STAGE FAILED  •  0 STOCKS"),
                    TextFont {
                        font_size: FontSize::Px(38.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.28, 0.34)),
                ));
                card.spawn((
                    Text::new(format!(
                        "{}  |  KOs: {}  |  CORES: {}/{}  |  KEEPSAKES: {}/{}",
                        stage.full_title(),
                        score.ko_count,
                        score.cores_collected,
                        score.cores_total,
                        score.relics_collected,
                        score.relics_total
                    )),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_PRIMARY),
                ));
                card.spawn((
                    Text::new("MINA: \"Rift tether snapped—I can pull you right back to your last beacon, Levy!\""),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));

                card.spawn(Node {
                    margin: UiRect::top(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_menu_button(
                        btns,
                        "RETRY CHECKPOINT  (3 STOCKS • MAX RANK A)",
                        MenuButtonAction::RetryCheckpoint,
                        0,
                    );
                    spawn_menu_button(
                        btns,
                        "RESTART STAGE  (FRESH S-RANK RUN)",
                        MenuButtonAction::RestartStage,
                        1,
                    );
                    spawn_menu_button(btns, "RETURN TO TITLE", MenuButtonAction::ReturnToTitle, 2);
                });
            });
        });
}

fn spawn_dpad_wizard_overlay(mut commands: Commands) {
    commands
        .spawn((
            Name::new("DpadWizardOverlay"),
            DpadWizardOverlay,
            GlobalZIndex(100),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.88)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(14.0),
                    padding: UiRect::axes(Val::Px(42.0), Val::Px(30.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(COLOR_ACCENT_CYAN),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("GAMEPAD D-PAD CALIBRATION"),
                    TextFont {
                        font_size: FontSize::Px(24.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));
                box_node.spawn((
                    DpadWizardPromptText,
                    Text::new("STEP 1 / 4 :  PRESS  D-PAD  LEFT"),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));
                box_node.spawn((
                    DpadWizardDetailText,
                    Text::new("Captures raw buttons, axes & HID hat switches  |  ESC to cancel"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_MUTED),
                ));
            });
        });
}

fn spawn_moveset_guide_overlay(mut commands: Commands, icons: Res<PromptIconAssets>) {
    let spawn_card_row = |card: &mut ChildSpawnerCommands,
                          icon: &Option<Handle<Image>>,
                          input_tag: &str,
                          move_name: &str,
                          tag_col: Color| {
        card.spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        })
        .insert(BackgroundColor(Color::srgba(0.05, 0.08, 0.14, 0.85)))
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|lhs| {
                spawn_icon_if_present(lhs, icon, 16.0);
                lhs.spawn((
                    Text::new(input_tag),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(tag_col),
                ));
            });
            row.spawn((
                Text::new(move_name),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(COLOR_TEXT_PRIMARY),
            ));
        });
    };

    commands
        .spawn((
            Name::new("MovesetGuideOverlay"),
            MovesetGuideOverlay,
            GlobalZIndex(95),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.93)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    max_width: Val::Px(880.0),
                    padding: UiRect::axes(Val::Px(22.0), Val::Px(16.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(COLOR_ACCENT_CYAN),
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("MOVESET & CONTROLS"),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));

                // Top Visual Control Legend Strip with Kenney glyphs
                box_node
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(12.0),
                            row_gap: Val::Px(4.0),
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.03, 0.05, 0.10, 0.95)),
                        BorderColor::all(COLOR_BORDER_IDLE),
                    ))
                    .with_children(|legend| {
                        for (icon, tag) in [
                            (&icons.stick_l, "MOVE"),
                            (&icons.xbox_a, "JUMP"),
                            (&icons.xbox_x, "MELEE (J)"),
                            (&icons.xbox_b, "SPECIAL (K)"),
                            (&icons.xbox_y, "BUSTER (L)"),
                            (&icons.xbox_rt, "DASH (E)"),
                            (&icons.xbox_lt, "SHIELD (Q)"),
                            (&icons.xbox_rb, "SWAP (R/TAB)"),
                        ] {
                            legend
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(4.0),
                                    ..default()
                                })
                                .with_children(|item| {
                                    spawn_icon_if_present(item, icon, 17.0);
                                    item.spawn((
                                        Text::new(tag),
                                        TextFont {
                                            font_size: FontSize::Px(10.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_PRIMARY),
                                    ));
                                });
                        }
                    });

                // 2x2 Visual Moveset Card Grid — Row 1: GROUNDED | AERIALS
                box_node
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        align_items: AlignItems::Stretch,
                        ..default()
                    })
                    .with_children(|row1| {
                        // Card 1: GROUNDED
                        row1.spawn((
                            Node {
                                width: Val::Px(404.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(5.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.03, 0.06, 0.11, 0.94)),
                            BorderColor::all(COLOR_ACCENT_CYAN),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new("GROUNDED"),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(COLOR_ACCENT_CYAN),
                            ));
                            spawn_card_row(card, &icons.xbox_x, "X / J (x3)", "3-Hit Rift Saber Combo", COLOR_ACCENT_CYAN);
                            spawn_card_row(card, &icons.xbox_x, "UP / DN + X", "Up-Tilt Launcher / Low Sweep", COLOR_ACCENT_CYAN);
                            spawn_card_row(card, &icons.xbox_x, "HIT > NEW MOVE", "Combo Cancel (any different move)", COLOR_ACCENT_CYAN);
                            spawn_card_row(card, &icons.xbox_lt, "LT + X", "Grab > X Pummel / DIR Throw", COLOR_ACCENT_CYAN);
                            spawn_card_row(card, &icons.stick_l, "R-STICK / U", "Chargeable F / U / D-Smash", COLOR_ACCENT_AMBER);
                            spawn_card_row(card, &icons.xbox_lt, "LT + DIR / DN", "Shield Roll / Spot-Dodge", COLOR_ACCENT_CYAN);
                            spawn_card_row(card, &icons.xbox_rt, "RT / E", "Boost Dash / Spin-Dash", COLOR_ACCENT_CYAN);
                        });

                        // Card 2: AERIALS
                        row1.spawn((
                            Node {
                                width: Val::Px(404.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(5.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.05, 0.05, 0.11, 0.94)),
                            BorderColor::all(COLOR_ACCENT_AMBER),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new("AERIALS"),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(COLOR_ACCENT_AMBER),
                            ));
                            spawn_card_row(card, &icons.xbox_x, "AIR + X", "N-Air Rift Wheel (juggle)", COLOR_ACCENT_AMBER);
                            spawn_card_row(card, &icons.xbox_x, "AIR + F / B + X", "F-Air Arc / B-Air Finisher", COLOR_ACCENT_AMBER);
                            spawn_card_row(card, &icons.xbox_x, "AIR + UP + X", "U-Air Overhead Flip (juggle)", COLOR_ACCENT_AMBER);
                            spawn_card_row(card, &icons.xbox_x, "AIR + DN + X", "D-Air Meteor Spike", COLOR_ACCENT_AMBER);
                            spawn_card_row(card, &icons.xbox_lt, "AIR + LT / DN", "Air-Dodge / Apex Fast-Fall", COLOR_ACCENT_AMBER);
                        });
                    });

                // 2x2 Visual Moveset Card Grid — Row 2: SPECIALS & BUSTER | UNLOCKED ASPECTS
                box_node
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        align_items: AlignItems::Stretch,
                        ..default()
                    })
                    .with_children(|row2| {
                        let violet = Color::srgb(0.76, 0.44, 1.0);
                        // Card 3: SPECIALS & BUSTER
                        row2.spawn((
                            Node {
                                width: Val::Px(404.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(5.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.05, 0.04, 0.12, 0.94)),
                            BorderColor::all(violet),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Text::new("SPECIALS & BUSTER"),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(violet),
                            ));
                            spawn_card_row(card, &icons.xbox_b, "B / K", "Neutral-B: Breaker Wave", violet);
                            spawn_card_row(card, &icons.xbox_b, "SIDE + B", "Side-B: Plasma Blitz", violet);
                            spawn_card_row(card, &icons.xbox_b, "UP + B", "Up-B: Hurricane / Cyclone", violet);
                            spawn_card_row(card, &icons.xbox_b, "DOWN + B", "Down-B: Counter / Meteor Dive", violet);
                            spawn_card_row(card, &icons.xbox_y, "Y / L (HOLD)", "Buster Shot / Charged Beam", Color::srgb(0.35, 0.95, 1.0));
                            spawn_card_row(card, &icons.xbox_lt, "LT + B (FULL)", "BREAKER ART Super", Color::srgb(1.0, 0.82, 0.30));
                        });

                        // Card 4: UNLOCKED ASPECTS (live-synced in update_moveset_guide_overlay)
                        let gold = Color::srgb(1.0, 0.78, 0.28);
                        row2.spawn((
                            Node {
                                width: Val::Px(404.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(5.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.06, 0.05, 0.09, 0.94)),
                            BorderColor::all(gold),
                        ))
                        .with_children(|card| {
                            card.spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|hdr| {
                                hdr.spawn((
                                    Text::new("UNLOCKED ASPECTS"),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(gold),
                                ));
                                hdr.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(4.0),
                                    ..default()
                                })
                                .with_children(|swap_hint| {
                                    spawn_icon_if_present(swap_hint, &icons.xbox_lb, 15.0);
                                    spawn_icon_if_present(swap_hint, &icons.xbox_rb, 15.0);
                                    swap_hint.spawn((
                                        Text::new("SWAP"),
                                        TextFont {
                                            font_size: FontSize::Px(10.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_MUTED),
                                    ));
                                });
                            });

                            for diamond in [
                                AspectDiamond::Rift,
                                AspectDiamond::Forge,
                                AspectDiamond::Stasis,
                                AspectDiamond::Volt,
                                AspectDiamond::Core,
                            ] {
                                card.spawn((
                                    Node {
                                        width: Val::Percent(100.0),
                                        padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                                        border_radius: BorderRadius::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.05, 0.07, 0.13, 0.85)),
                                ))
                                .with_children(|r| {
                                    r.spawn((
                                        MovesetAspectRowText(diamond),
                                        Text::new(diamond.short_tag()),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_MUTED),
                                    ));
                                });
                            }
                        });
                    });

                // Live Raw Gamepad Monitor Footer
                box_node
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.95)),
                        BorderColor::all(COLOR_ACCENT_AMBER),
                    ))
                    .with_children(|mon| {
                        mon.spawn((
                            LivePadMonitorText,
                            Text::new("LIVE PAD: IDLE (press any controller button to inspect)"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(COLOR_ACCENT_AMBER),
                        ));
                        mon.spawn((
                            Text::new("F1 / B / ESC TO CLOSE"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(COLOR_TEXT_MUTED),
                        ));
                    });
            });
        });
}

fn spawn_menu_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: MenuButtonAction,
    index: usize,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            MenuItemIndex(index),
            Node {
                width: Val::Px(370.0),
                height: Val::Px(42.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(COLOR_BTN_IDLE),
            BorderColor::all(COLOR_BORDER_IDLE),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(COLOR_TEXT_PRIMARY),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn dispatch_menu_action(
    action: MenuButtonAction,
    focus: &mut MenuFocus,
    wizard: &mut DpadWizardState,
    raw_gp: &LiveRawGamepadState,
    audio_settings: &mut AudioSettings,
    control_cfg: &mut ControlConfig,
    primary_window: &mut Query<&mut Window, With<PrimaryWindow>>,
    state_commands: &mut MessageWriter<GameStateCommand>,
) {
    match action {
        MenuButtonAction::OpenDispatchLog => {
            focus.dispatch_log_page = Some(0);
        }
        MenuButtonAction::PlayPrologue => {
            state_commands.write(GameStateCommand::SelectStageAndPlay(StageId::Prologue));
        }
        MenuButtonAction::PlayStage1 => {
            state_commands.write(GameStateCommand::SelectStageAndPlay(StageId::Stage1Foundry));
        }
        MenuButtonAction::PlayStage2 => {
            state_commands.write(GameStateCommand::SelectStageAndPlay(StageId::Stage2Cryo));
        }
        MenuButtonAction::PlayStage3 => {
            state_commands.write(GameStateCommand::SelectStageAndPlay(
                StageId::Stage3OrbitalSpire,
            ));
        }
        MenuButtonAction::PlayStage4 => {
            state_commands.write(GameStateCommand::SelectStageAndPlay(
                StageId::Stage4AegisPrime,
            ));
        }
        MenuButtonAction::Resume => {
            state_commands.write(GameStateCommand::ResumeGame);
        }
        MenuButtonAction::ContinueToNextAct => {
            state_commands.write(GameStateCommand::ContinueToNextAct);
        }
        MenuButtonAction::DisplayMode => {
            if let Ok(mut win) = primary_window.single_mut() {
                win.mode = match win.mode {
                    WindowMode::Windowed => {
                        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                    }
                    _ => WindowMode::Windowed,
                };
            }
        }
        MenuButtonAction::MasterVolume => {
            if audio_settings.master_volume >= 0.99 {
                audio_settings.master_volume = 0.0;
            } else {
                audio_settings.adjust_master(0.10);
            }
        }
        MenuButtonAction::MusicVolume => {
            if audio_settings.music_volume >= 0.99 {
                audio_settings.music_volume = 0.0;
            } else {
                audio_settings.adjust_music(0.10);
            }
        }
        MenuButtonAction::SfxVolume => {
            if audio_settings.sfx_volume >= 0.99 {
                audio_settings.sfx_volume = 0.0;
            } else {
                audio_settings.adjust_sfx(0.10);
            }
        }
        MenuButtonAction::ShieldMode => {
            control_cfg.shield_mode = control_cfg.shield_mode.cycle(1);
            control_cfg.save_to_disk();
        }
        MenuButtonAction::ControlLayout => {
            control_cfg.layout = control_cfg.layout.toggle();
            control_cfg.save_to_disk();
        }
        MenuButtonAction::TapJump => {
            control_cfg.tap_jump = !control_cfg.tap_jump;
            control_cfg.save_to_disk();
        }
        MenuButtonAction::SmashCharge => {
            control_cfg.smash_charge = !control_cfg.smash_charge;
            control_cfg.save_to_disk();
        }
        MenuButtonAction::ToggleMovesetGuide => {
            focus.show_moveset_guide = !focus.show_moveset_guide;
        }
        MenuButtonAction::RetryCheckpoint => {
            state_commands.write(GameStateCommand::RetryCheckpoint);
        }
        MenuButtonAction::RestartStage => {
            state_commands.write(GameStateCommand::RestartStage);
        }
        MenuButtonAction::CalibrateDpad => {
            wizard.start(raw_gp);
        }
        MenuButtonAction::ReturnToTitle => {
            state_commands.write(GameStateCommand::ReturnToTitle);
        }
        MenuButtonAction::Quit => {
            state_commands.write(GameStateCommand::QuitGame);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_menu_keyboard_gamepad_nav(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    mut wizard: ResMut<DpadWizardState>,
    dpad_cal: Res<DpadCalibration>,
    raw_gp: Res<LiveRawGamepadState>,
    keys: Res<ButtonInput<KeyCode>>,
    mut audio_settings: ResMut<AudioSettings>,
    mut control_cfg: ResMut<ControlConfig>,
    mut primary_window: Query<&mut Window, With<PrimaryWindow>>,
    ui_audio: Res<UiAudioAssets>,
    menu_input: Query<&ActionState<MenuAction>, With<MenuInput>>,
    buttons: Query<(&MenuItemIndex, &MenuButtonAction)>,
    mut state_commands: MessageWriter<GameStateCommand>,
    app_state: Res<State<AppState>>,
) {
    if wizard.active {
        return;
    }

    if keys.just_pressed(KeyCode::F1) {
        focus.show_moveset_guide = !focus.show_moveset_guide;
        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
        return;
    }

    let Ok(actions) = menu_input.single() else {
        return;
    };

    if focus.show_moveset_guide {
        if actions.just_pressed(&MenuAction::Cancel) || actions.just_pressed(&MenuAction::Confirm) {
            focus.show_moveset_guide = false;
            play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
        }
        return;
    }

    if let Some(page) = focus.dispatch_log_page {
        let pages = crate::state::CAMPAIGN_ORDER.len();
        if actions.just_pressed(&MenuAction::Cancel) || actions.just_pressed(&MenuAction::Confirm) {
            focus.dispatch_log_page = None;
            play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
        } else if actions.just_pressed(&MenuAction::Left) {
            focus.dispatch_log_page = Some((page + pages - 1) % pages);
            play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
        } else if actions.just_pressed(&MenuAction::Right) {
            focus.dispatch_log_page = Some((page + 1) % pages);
            play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
        }
        return;
    }

    if focus.count == 0 {
        return;
    }

    // Also allow calibrated D-Pad directions to drive menu navigation seamlessly!
    let cal_v = if dpad_cal.is_active() {
        dpad_cal.sample_vector(&raw_gp)
    } else {
        Vec2::ZERO
    };
    let cal_up = cal_v.y > 0.5 && focus.prev_cal_dpad.y <= 0.5;
    let cal_down = cal_v.y < -0.5 && focus.prev_cal_dpad.y >= -0.5;
    let cal_left = cal_v.x < -0.5 && focus.prev_cal_dpad.x >= -0.5;
    let cal_right = cal_v.x > 0.5 && focus.prev_cal_dpad.x <= 0.5;
    focus.prev_cal_dpad = cal_v;

    if actions.just_pressed(&MenuAction::Up) || cal_up {
        focus.index = (focus.index + focus.count - 1) % focus.count;
        play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
    } else if actions.just_pressed(&MenuAction::Down) || cal_down {
        focus.index = (focus.index + 1) % focus.count;
        play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
    }

    let step_dir: i32 = if actions.just_pressed(&MenuAction::Left) || cal_left {
        -1
    } else if actions.just_pressed(&MenuAction::Right) || cal_right {
        1
    } else {
        0
    };
    if step_dir != 0 && *app_state.get() == AppState::Title {
        focus.index = title_column_jump(focus.index);
        play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
        return;
    }
    if step_dir != 0 {
        let delta_f = (step_dir as f32) * 0.10;
        for (item_idx, action) in &buttons {
            if item_idx.0 == focus.index {
                match action {
                    MenuButtonAction::DisplayMode => {
                        if let Ok(mut win) = primary_window.single_mut() {
                            win.mode = match win.mode {
                                WindowMode::Windowed => {
                                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                                }
                                _ => WindowMode::Windowed,
                            };
                        }
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::MasterVolume => {
                        audio_settings.adjust_master(delta_f);
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::MusicVolume => {
                        audio_settings.adjust_music(delta_f);
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::SfxVolume => {
                        audio_settings.adjust_sfx(delta_f);
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::ShieldMode => {
                        control_cfg.shield_mode = control_cfg.shield_mode.cycle(step_dir);
                        control_cfg.save_to_disk();
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::ControlLayout => {
                        control_cfg.layout = control_cfg.layout.toggle();
                        control_cfg.save_to_disk();
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::TapJump => {
                        control_cfg.tap_jump = !control_cfg.tap_jump;
                        control_cfg.save_to_disk();
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    MenuButtonAction::SmashCharge => {
                        control_cfg.smash_charge = !control_cfg.smash_charge;
                        control_cfg.save_to_disk();
                        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                    }
                    _ => {}
                }
                break;
            }
        }
    }

    if actions.just_pressed(&MenuAction::Confirm) {
        for (item_idx, action) in &buttons {
            if item_idx.0 == focus.index {
                dispatch_menu_action(
                    *action,
                    &mut focus,
                    &mut wizard,
                    &raw_gp,
                    &mut audio_settings,
                    &mut control_cfg,
                    &mut primary_window,
                    &mut state_commands,
                );
                play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
                break;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_menu_button_activate(
    activate: On<Activate>,
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    mut wizard: ResMut<DpadWizardState>,
    raw_gp: Res<LiveRawGamepadState>,
    mut audio_settings: ResMut<AudioSettings>,
    mut control_cfg: ResMut<ControlConfig>,
    mut primary_window: Query<&mut Window, With<PrimaryWindow>>,
    ui_audio: Res<UiAudioAssets>,
    buttons: Query<(&MenuItemIndex, &MenuButtonAction)>,
    mut state_commands: MessageWriter<GameStateCommand>,
) {
    if wizard.active || focus.show_moveset_guide {
        return;
    }
    let Ok((item_idx, action)) = buttons.get(activate.entity) else {
        return;
    };

    focus.index = item_idx.0;
    dispatch_menu_action(
        *action,
        &mut focus,
        &mut wizard,
        &raw_gp,
        &mut audio_settings,
        &mut control_cfg,
        &mut primary_window,
        &mut state_commands,
    );
    play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_pause_and_control_labels(
    audio_settings: Res<AudioSettings>,
    control_cfg: Res<ControlConfig>,
    primary_window: Query<&Window, With<PrimaryWindow>>,
    mut display_q: Query<
        &mut Text,
        (
            With<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut music_q: Query<
        &mut Text,
        (
            With<MusicVolumeLabel>,
            Without<DisplayModeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut sfx_q: Query<
        &mut Text,
        (
            With<SfxVolumeLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut shield_q: Query<
        &mut Text,
        (
            With<ShieldModeLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut layout_q: Query<
        &mut Text,
        (
            With<LayoutModeLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut tap_q: Query<
        &mut Text,
        (
            With<TapJumpLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
    mut charge_q: Query<
        &mut Text,
        (
            With<SmashChargeLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
        ),
    >,
    mut master_q: Query<
        &mut Text,
        (
            With<MasterVolumeLabel>,
            Without<DisplayModeLabel>,
            Without<MusicVolumeLabel>,
            Without<SfxVolumeLabel>,
            Without<ShieldModeLabel>,
            Without<LayoutModeLabel>,
            Without<TapJumpLabel>,
            Without<SmashChargeLabel>,
        ),
    >,
) {
    if let Ok(mut t) = master_q.single_mut() {
        **t = format!("MASTER VOLUME: < {:3.0}% >", audio_settings.master_volume * 100.0);
    }
    if let Ok(mut t) = display_q.single_mut() {
        let is_borderless = primary_window
            .single()
            .is_ok_and(|w| !matches!(w.mode, WindowMode::Windowed));
        **t = format!(
            "DISPLAY [F11]: < {} >",
            if is_borderless { "BORDERLESS FULL" } else { "WINDOWED" }
        );
    }
    if let Ok(mut t) = music_q.single_mut() {
        **t = format!("MUSIC VOLUME: < {:3.0}% >", audio_settings.music_volume * 100.0);
    }
    if let Ok(mut t) = sfx_q.single_mut() {
        **t = format!("SFX VOLUME: < {:3.0}% >", audio_settings.sfx_volume * 100.0);
    }
    if let Ok(mut t) = shield_q.single_mut() {
        **t = format!("SHIELD BTN: < {} >", control_cfg.shield_mode.label());
    }
    if let Ok(mut t) = layout_q.single_mut() {
        **t = format!("LAYOUT: < {} >", control_cfg.layout.label());
    }
    if let Ok(mut t) = tap_q.single_mut() {
        **t = format!(
            "TAP-JUMP (UP): < {} >",
            if control_cfg.tap_jump { "ON" } else { "OFF" }
        );
    }
    if let Ok(mut t) = charge_q.single_mut() {
        **t = format!(
            "SMASH CHARGE: < {} >",
            if control_cfg.smash_charge { "ON" } else { "OFF" }
        );
    }
}

#[allow(clippy::type_complexity)]
fn update_moveset_guide_overlay(
    focus: Res<MenuFocus>,
    campaign: Res<CampaignState>,
    raw_gp: Res<LiveRawGamepadState>,
    mut overlays: Query<&mut Node, With<MovesetGuideOverlay>>,
    mut monitor: Query<&mut Text, (With<LivePadMonitorText>, Without<MovesetAspectRowText>)>,
    mut aspect_rows: Query<
        (&MovesetAspectRowText, &mut Text, &mut TextColor),
        Without<LivePadMonitorText>,
    >,
) {
    for mut node in &mut overlays {
        node.display = if focus.show_moveset_guide {
            Display::Flex
        } else {
            Display::None
        };
    }
    if focus.show_moveset_guide {
        if let Ok(mut text) = monitor.single_mut() {
            **text = format!("LIVE PAD: {}", raw_gp.active_summary());
        }
        let unlocked = campaign.unlocked_diamonds();
        for (row_tag, mut text, mut color) in &mut aspect_rows {
            let d = row_tag.0;
            let is_unlocked = unlocked.contains(&d);
            let is_equipped = campaign.active_diamond == d;
            let summary = match d {
                AspectDiamond::Rift => "RIFT: Balanced Saber & Breaker Wave",
                AspectDiamond::Forge => "FORGE: Thermal Melt 2x & Magma Slam",
                AspectDiamond::Stasis => "STASIS: Cryo Freeze Wave & Ice Stun",
                AspectDiamond::Volt => "VOLT: Chain Lightning & Air-Dash",
                AspectDiamond::Core => "CORE: Singularity Nova & Phase Rift",
            };
            if is_equipped {
                **text = format!("> {summary}  [ACTIVE]");
                *color = TextColor(d.ui_color());
            } else if is_unlocked {
                **text = format!("  {summary}");
                *color = TextColor(COLOR_TEXT_PRIMARY);
            } else {
                **text = format!("  {}  [LOCKED]", d.short_tag());
                *color = TextColor(Color::srgb(0.42, 0.48, 0.58));
            }
        }
    }
}

fn update_move_callout_hud(
    time: Res<Time>,
    callout: Res<LastMoveCallout>,
    players: Query<Option<&Hitstun>, With<Player>>,
    mut labels: Query<(&mut Text, &mut TextColor), With<MoveCalloutText>>,
) {
    let Ok((mut text, mut color)) = labels.single_mut() else {
        return;
    };
    let stunned = players
        .single()
        .ok()
        .flatten()
        .is_some_and(Hitstun::is_active);
    if stunned {
        let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 28.0).sin();
        **text = "STUNNED!".to_string();
        *color = TextColor(Color::srgb(1.0, 0.78 + 0.22 * pulse, 0.18 + 0.45 * pulse));
    } else if callout.timer > 0.0 && !callout.label.is_empty() {
        **text = callout.label.clone();
        *color = TextColor(if callout.is_heavy {
            COLOR_ACCENT_AMBER
        } else {
            COLOR_ACCENT_CYAN
        });
    } else {
        **text = String::new();
    }
}

/// Flashes a compact `2.5s` HUD banner directly above Levy's `%` card naming the equipped
/// Aspect Diamond's 2 signature move inputs whenever cycling Aspects (`R` / `L3` / `LB`) or
/// entering a stage with a newly unlocked Diamond!
#[allow(clippy::type_complexity)]
fn update_aspect_swap_toast_hud(
    time: Res<Time>,
    campaign: Res<CampaignState>,
    mut toast: ResMut<AspectToastState>,
    mut boxes: Query<(&mut Node, &mut BorderColor), With<AspectToastBox>>,
    mut texts: Query<(&mut Text, &mut TextColor), With<AspectToastText>>,
) {
    let active = campaign.active_diamond;
    let should_trigger = match toast.last_diamond {
        None => {
            toast.last_diamond = Some(active);
            active != AspectDiamond::Rift
        }
        Some(prev) if prev != active => {
            toast.last_diamond = Some(active);
            true
        }
        Some(_) => false,
    };
    if should_trigger {
        toast.timer = 2.5;
    } else if toast.timer > 0.0 {
        toast.timer = (toast.timer - time.delta_secs()).max(0.0);
    }

    let Ok((mut node, mut border)) = boxes.single_mut() else {
        return;
    };
    let Ok((mut text, mut color)) = texts.single_mut() else {
        return;
    };

    if toast.timer > 0.0 {
        let accent = active.ui_color();
        node.display = Display::Flex;
        *border = BorderColor::all(accent);
        **text = active.move_hint().to_string();
        *color = TextColor(accent);
    } else {
        node.display = Display::None;
    }
}

/// Projects Levy's world position onto the upscaled viewport to anchor a razor-sharp
/// flashing `STUNNED!` tag directly over his head whenever Hitstun or Shield Break is active.
#[allow(clippy::type_complexity)]
fn update_player_stun_tag_hud(
    time: Res<Time>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<&Transform, With<PixelWorldCamera>>,
    players: Query<(&KinematicBody, Option<&Hitstun>), With<Player>>,
    mut tags: Query<(&mut Node, &mut BorderColor), With<PlayerStunTag>>,
) {
    let Ok((mut node, mut border)) = tags.single_mut() else {
        return;
    };
    let Ok((body, hitstun)) = players.single() else {
        node.display = Display::None;
        return;
    };
    if !hitstun.is_some_and(Hitstun::is_active) {
        node.display = Display::None;
        return;
    }
    let Ok(win) = windows.single() else {
        node.display = Display::None;
        return;
    };
    let Ok(cam_tf) = cameras.single() else {
        node.display = Display::None;
        return;
    };

    let win_w = win.width().max(1.0);
    let win_h = win.height().max(1.0);
    let vp = compute_integer_viewport(win_w, win_h, VIRTUAL_WIDTH, VIRTUAL_HEIGHT);
    let scale = vp.scale as f32;
    let offset_x = (win_w - vp.display_width as f32) * 0.5;
    let offset_y = (win_h - vp.display_height as f32) * 0.5;

    let head_world = body.position + Vec2::new(0.0, 56.0 * body.gravity_sign);
    let rel = head_world - cam_tf.translation.truncate();
    let sx = offset_x + (VIRTUAL_WIDTH as f32 * 0.5 + rel.x) * scale;
    let sy = offset_y + (VIRTUAL_HEIGHT as f32 * 0.5 - rel.y) * scale;

    let tag_half_w = 46.0;
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 32.0).sin();
    node.display = Display::Flex;
    node.left = Val::Px((sx - tag_half_w).clamp(12.0, (win_w - 104.0).max(12.0)));
    node.top = Val::Px((sy - 14.0).clamp(12.0, (win_h - 40.0).max(12.0)));
    *border = BorderColor::all(Color::srgb(1.0, 0.72 + 0.28 * pulse, 0.14 + 0.65 * pulse));
}

#[allow(clippy::type_complexity)]
fn update_dpad_wizard_overlay(
    wizard: Res<DpadWizardState>,
    mut overlays: Query<&mut Node, With<DpadWizardOverlay>>,
    mut prompts: Query<&mut Text, (With<DpadWizardPromptText>, Without<DpadWizardDetailText>)>,
    mut details: Query<&mut Text, (With<DpadWizardDetailText>, Without<DpadWizardPromptText>)>,
) {
    for mut node in &mut overlays {
        node.display = if wizard.active {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !wizard.active {
        return;
    }
    if let Ok(mut prompt) = prompts.single_mut() {
        **prompt = if wizard.settle_timer > 0.0 {
            "RELEASE D-PAD TO NEUTRAL...".to_string()
        } else {
            wizard.current_step_prompt().to_string()
        };
    }
    if let Ok(mut detail) = details.single_mut() {
        if wizard.last_captured_label.is_empty() {
            **detail = "Captures raw buttons, axes & HID hat switches  |  ESC to cancel".to_string();
        } else {
            **detail = format!("{}   |   ESC to cancel", wizard.last_captured_label);
        }
    }
}

fn handle_menu_mouse_hover(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    audio_settings: Res<AudioSettings>,
    ui_audio: Res<UiAudioAssets>,
    hovered_buttons: Query<(&Hovered, &MenuItemIndex), Changed<Hovered>>,
) {
    for (hovered, item_idx) in &hovered_buttons {
        if hovered.get() && focus.index != item_idx.0 {
            focus.index = item_idx.0;
            play_ui_sfx(&mut commands, &ui_audio.hover, audio_settings.effective_sfx());
        }
    }
}

#[allow(clippy::type_complexity)]
fn style_menu_buttons(
    focus: Res<MenuFocus>,
    mut buttons: Query<
        (
            &Hovered,
            Has<Pressed>,
            &MenuItemIndex,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<TitleRailItem>,
    >,
) {
    for (hovered, is_pressed, item_idx, mut bg, mut border) in &mut buttons {
        let is_focused = item_idx.0 == focus.index;
        if is_pressed {
            *bg = BackgroundColor(COLOR_BTN_PRESSED);
            *border = BorderColor::all(COLOR_ACCENT_AMBER);
        } else if hovered.get() || is_focused {
            *bg = BackgroundColor(COLOR_BTN_FOCUSED);
            *border = BorderColor::all(COLOR_ACCENT_CYAN);
        } else {
            *bg = BackgroundColor(COLOR_BTN_IDLE);
            *border = BorderColor::all(COLOR_BORDER_IDLE);
        }
    }
}

/// Lights the focused (or hovered) title rail entry with an accent bar on its left edge and a
/// fill that fades out to the right, cyan (amber while pressed), and brightens its label.
#[allow(clippy::type_complexity)]
fn style_title_rail(
    focus: Res<MenuFocus>,
    mut items: Query<
        (
            &Hovered,
            Has<Pressed>,
            &MenuItemIndex,
            &mut BackgroundGradient,
            &mut BorderColor,
        ),
        With<TitleRailItem>,
    >,
    mut labels: Query<(&TitleRailLabel, &mut TextColor)>,
) {
    let mut lit = [false; 16];
    for (hovered, is_pressed, item_idx, mut fill, mut border) in &mut items {
        let accent = if is_pressed {
            Some(COLOR_ACCENT_AMBER)
        } else if hovered.get() || item_idx.0 == focus.index {
            Some(COLOR_ACCENT_CYAN)
        } else {
            None
        };
        let (new_fill, bar) = match accent {
            Some(color) => {
                if let Some(slot) = lit.get_mut(item_idx.0) {
                    *slot = true;
                }
                let fade = LinearGradient::to_right(vec![
                    ColorStop::auto(color.with_alpha(0.26)),
                    ColorStop::auto(color.with_alpha(0.0)),
                ]);
                (BackgroundGradient::from(fade), color)
            }
            None => (BackgroundGradient::default(), Color::NONE),
        };
        fill.set_if_neq(new_fill);
        border.set_if_neq(BorderColor::all(bar));
    }
    for (label, mut color) in &mut labels {
        let bright = lit.get(label.0).copied().unwrap_or(false);
        let alpha = if bright { 1.0 } else { 0.72 };
        color.set_if_neq(TextColor(COLOR_TEXT_PRIMARY.with_alpha(alpha)));
    }
}

fn smash_percent_color(percent: f32) -> Color {
    if percent >= 140.0 {
        Color::srgb(1.0, 0.22, 0.22)
    } else if percent >= 90.0 {
        Color::srgb(1.0, 0.52, 0.16)
    } else if percent >= 40.0 {
        Color::srgb(1.0, 0.86, 0.28)
    } else {
        COLOR_TEXT_PRIMARY
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_smash_percent_hud(
    campaign: Res<CampaignState>,
    stocks: Res<PlayerStocks>,
    player_pct: Query<(&DamagePercent, Option<&RiftOvercharge>), With<Player>>,
    telemetry: Res<LastHitTelemetry>,
    mut p1_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectDiamondBadgeText>,
            Without<AspectSwapHintText>,
            Without<StockCountText>,
            Without<OverchargeHudText>,
        ),
    >,
    mut overcharge_badges: Query<
        (&mut Node, &mut BorderColor),
        (
            With<OverchargeHudBadge>,
            Without<AspectSwapHintBadge>,
            Without<StockIconBadge>,
        ),
    >,
    mut overcharge_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<OverchargeHudText>,
            Without<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectDiamondBadgeText>,
            Without<AspectSwapHintText>,
            Without<StockCountText>,
        ),
    >,
    mut aspect_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<AspectDiamondBadgeText>,
            Without<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectSwapHintText>,
            Without<StockCountText>,
            Without<OverchargeHudText>,
        ),
    >,
    mut swap_badges: Query<
        &mut BorderColor,
        (
            With<AspectSwapHintBadge>,
            Without<StockIconBadge>,
            Without<OverchargeHudBadge>,
        ),
    >,
    mut swap_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<AspectSwapHintText>,
            Without<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectDiamondBadgeText>,
            Without<StockCountText>,
            Without<OverchargeHudText>,
        ),
    >,
    mut stock_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<StockCountText>,
            Without<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectDiamondBadgeText>,
            Without<AspectSwapHintText>,
            Without<OverchargeHudText>,
        ),
    >,
    mut stock_badges: Query<
        (&StockIconBadge, &mut BackgroundColor, &mut BorderColor),
        (Without<AspectSwapHintBadge>, Without<OverchargeHudBadge>),
    >,
    mut target_labels: Query<
        (&mut Text, &mut TextColor),
        (
            With<TargetPercentText>,
            Without<PlayerPercentText>,
            Without<TargetHitDetailText>,
            Without<AspectDiamondBadgeText>,
            Without<AspectSwapHintText>,
            Without<StockCountText>,
            Without<OverchargeHudText>,
        ),
    >,
    mut detail_labels: Query<
        &mut Text,
        (
            With<TargetHitDetailText>,
            Without<PlayerPercentText>,
            Without<TargetPercentText>,
            Without<AspectDiamondBadgeText>,
            Without<AspectSwapHintText>,
            Without<StockCountText>,
            Without<OverchargeHudText>,
        ),
    >,
) {
    if let Ok((pct, overcharge)) = player_pct.single() {
        if let Ok((mut text, mut color)) = p1_labels.single_mut() {
            **text = format!("{:.0}%", pct.0);
            *color = TextColor(smash_percent_color(pct.0));
        }
        let oc_secs = overcharge.map_or(0.0, |oc| oc.remaining_secs);
        if let Ok((mut badge_node, mut badge_border)) = overcharge_badges.single_mut() {
            if oc_secs > 0.0 {
                badge_node.display = Display::Flex;
                *badge_border = BorderColor::all(if oc_secs <= 1.5 {
                    Color::srgb(0.32, 0.92, 1.0)
                } else {
                    Color::srgb(1.0, 0.72, 0.24)
                });
            } else {
                badge_node.display = Display::None;
            }
        }
        if oc_secs > 0.0
            && let Ok((mut text, mut color)) = overcharge_labels.single_mut()
        {
            **text = format!("OVERCHARGE 1.5x  {oc_secs:.1}s");
            *color = TextColor(Color::srgb(1.0, 0.90, 0.44));
        }
    }

    let unlocked = campaign.unlocked_diamonds().len();
    let accent = campaign.active_diamond.ui_color();
    if let Ok((mut text, mut color)) = aspect_labels.single_mut() {
        **text = campaign.active_diamond.short_tag().to_string();
        *color = TextColor(accent);
    }
    if let Ok(mut border) = swap_badges.single_mut() {
        *border = BorderColor::all(if unlocked > 1 {
            accent
        } else {
            COLOR_BORDER_IDLE
        });
    }
    if let Ok((mut text, mut color)) = swap_labels.single_mut() {
        if unlocked > 1 {
            **text = format!("[R1] SWAP {unlocked}/5");
            *color = TextColor(accent);
        } else {
            **text = "[R1] SWAP".to_string();
            *color = TextColor(COLOR_TEXT_MUTED);
        }
    }

    // Live 3-Stock Rift Diamond HUD indicators!
    for (badge, mut bg, mut border) in &mut stock_badges {
        if badge.0 < stocks.remaining {
            let active_col = if stocks.remaining == 1 {
                Color::srgb(1.0, 0.34, 0.24)
            } else {
                campaign.active_diamond.ui_color()
            };
            *bg = BackgroundColor(active_col);
            *border = BorderColor::all(Color::srgb(0.92, 0.98, 1.0));
        } else {
            *bg = BackgroundColor(Color::srgba(0.10, 0.13, 0.20, 0.85));
            *border = BorderColor::all(Color::srgb(0.24, 0.30, 0.42));
        }
    }
    if let Ok((mut text, mut color)) = stock_labels.single_mut() {
        **text = format!("{}/{}", stocks.remaining, stocks.max);
        *color = TextColor(if stocks.remaining <= 1 {
            Color::srgb(1.0, 0.34, 0.24)
        } else {
            COLOR_TEXT_PRIMARY
        });
    }

    if let Ok((mut text, mut color)) = target_labels.single_mut() {
        **text = format!("{:.0}%", telemetry.target_percent);
        *color = TextColor(smash_percent_color(telemetry.target_percent));
    }

    if let Ok(mut detail) = detail_labels.single_mut() {
        if telemetry.has_hit {
            **detail = format!(
                "KB {:.0} px/s  •  {}F STOP",
                telemetry.last_knockback, telemetry.last_hitstop_frames
            );
        } else {
            **detail = "STRIKE ENEMY TO TEST KB".to_string();
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_zone_and_ko_banner(
    time: Res<Time>,
    campaign: Res<CampaignState>,
    score: Res<ArenaScore>,
    players: Query<&KinematicBody, With<Player>>,
    zone_labels: Query<&crate::level::ZoneLabel>,
    mut ko_events: MessageReader<BlastZoneKoEvent>,
    mut stage_labels: Query<
        &mut Text,
        (
            With<StageNameText>,
            Without<ZoneHeaderText>,
            Without<StageCollectiblesText>,
            Without<KoBannerText>,
        ),
    >,
    mut header_labels: Query<
        &mut Text,
        (
            With<ZoneHeaderText>,
            Without<StageNameText>,
            Without<StageCollectiblesText>,
            Without<KoBannerText>,
        ),
    >,
    mut collectible_labels: Query<
        &mut Text,
        (
            With<StageCollectiblesText>,
            Without<StageNameText>,
            Without<ZoneHeaderText>,
            Without<KoBannerText>,
        ),
    >,
    mut banner_labels: Query<
        (&mut KoBannerText, &mut Text),
        (
            Without<StageNameText>,
            Without<ZoneHeaderText>,
            Without<StageCollectiblesText>,
        ),
    >,
) {
    let stage = campaign.active_stage;
    // Designed levels name their rooms with ZoneLabel entities; the older stages use x ranges.
    let labelled_zone = players.single().ok().and_then(|b| {
        zone_labels
            .iter()
            .find(|z| b.position.x >= z.min_x && b.position.x < z.max_x)
            .map(|z| z.title.clone())
    });
    let zone_name = players
        .single()
        .map(|b| match stage {
            StageId::Prologue => "THE UNDERCITY",
            StageId::Stage1Foundry => {
                if b.position.x >= 8520.0 {
                    "FINAL SANCTUM: IRON TITAN VULCANUS"
                } else if b.position.x >= 7440.0 {
                    "SECTOR 8: CITADEL APPROACH"
                } else if b.position.x >= 6780.0 {
                    "SECTOR 7: REACTOR CRUCIBLE"
                } else if b.position.x >= 5280.0 {
                    "SECTOR 6: CONVEYOR TOWER"
                } else if b.position.x >= 3660.0 {
                    "SECTOR 5: SKY-GONDOLA ABYSS"
                } else if b.position.x >= 1740.0 {
                    "SECTOR 4: SLAG-SLOPE SPEEDWAY"
                } else if b.position.x >= 1100.0 {
                    "SECTOR 3: SMELTER CAGE"
                } else if b.position.x >= 470.0 {
                    "SECTOR 2: SMELTER SHAFT"
                } else {
                    "SECTOR 1: OUTER DECK"
                }
            }
            StageId::Stage2Cryo => {
                if b.position.x >= 19060.0 {
                    "FINAL SANCTUM: SUB-ZERO WARDEN BOREALIS"
                } else if b.position.x >= 17260.0 {
                    "SECTOR 10: PERMAFROST ASCENT"
                } else if b.position.x >= 16500.0 {
                    "SECTOR 9: ABSOLUTE ZERO VAULT"
                } else if b.position.x >= 14860.0 {
                    "SECTOR 8: HYPER-VELOCITY EXPRESSWAY"
                } else if b.position.x >= 12500.0 {
                    if b.position.y < 150.0 {
                        "SECTOR 7: PERMAFROST CATACOMBS"
                    } else {
                        "SECTOR 7: OVERCLOCKED CONDUIT ROOF"
                    }
                } else if b.position.x >= 11560.0 {
                    "SECTOR 6: SUB-ZERO COOLANT BRIDGE"
                } else if b.position.x >= 3560.0 {
                    "SECTOR 4: GLACIER RIDGE EXPRESSWAY"
                } else if b.position.x >= 2640.0 {
                    "SECTOR 3: SERVER FARM ALPHA"
                } else if b.position.x >= 1240.0 {
                    "SECTOR 2: SUPERCONDUCTOR GLIDEWAY"
                } else {
                    "SECTOR 1: ALPINE RIDGE PLUNGE"
                }
            }
            StageId::Stage3OrbitalSpire => {
                if b.position.x >= 9100.0 {
                    "SPIRE SUMMIT: DIRECTORATE ACE VEX-9"
                } else if b.position.x >= 8280.0 {
                    "SECTOR 8: LIGHTNING BRIDGE"
                } else if b.position.x >= 7180.0 {
                    "SECTOR 7: HIGH-VOLTAGE SKY-BARGE"
                } else if b.position.x >= 6350.0 {
                    "SECTOR 6: THE ORBITAL ASCENT"
                } else if b.position.x >= 4960.0 {
                    "SECTOR 5: CYCLONE TURBINE SHAFT"
                } else if b.position.x >= 3200.0 {
                    if b.position.y >= 260.0 {
                        "SECTOR 4: STORM SKYWAY (HIGH ROUTE)"
                    } else {
                        "SECTOR 4: MAG-RAIL EXPRESSWAY"
                    }
                } else if b.position.x >= 2260.0 {
                    "SECTOR 3: THE CAPACITOR DECK"
                } else if b.position.x >= 960.0 {
                    "SECTOR 2: SOLAR ARRAY CROSSING"
                } else {
                    "SECTOR 1: SKY-DOCK APRON"
                }
            }
            StageId::Stage4AegisPrime => {
                if b.position.x >= 11160.0 {
                    "THE TEMPORAL GATE: THE ARCHITECT"
                } else if b.position.x >= 10540.0 {
                    "SECTOR 8: THE ARCHITECT'S STAIRCASE"
                } else if b.position.x >= 9320.0 {
                    "SECTOR 7: THE SINGULARITY VAULT"
                } else if b.position.x >= 5920.0 {
                    "SECTOR 6: THE SHATTERED ARCHIVE"
                } else if b.position.x >= 4720.0 {
                    "SECTOR 5: THE TEMPORAL PULSE GAUNTLET"
                } else if b.position.x >= 3660.0 {
                    "SECTOR 4: THE UPSIDE-DOWN GALLERY"
                } else if b.position.x >= 2720.0 {
                    "SECTOR 3: THE PARADOX CHAMBER"
                } else if b.position.x >= 1280.0 {
                    "SECTOR 2: THE FRACTURED PROMENADE"
                } else {
                    "SECTOR 1: THE IVORY THRESHOLD"
                }
            }
        })
        .unwrap_or("SECTOR 1");
    let zone_name = labelled_zone.as_deref().unwrap_or(zone_name);

    if let Ok(mut st) = stage_labels.single_mut() {
        **st = if stage == StageId::Prologue {
            format!("PROLOGUE  •  {}", stage.short_name())
        } else {
            format!("STAGE {}  •  {}", stage.number(), stage.short_name())
        };
    }
    if let Ok(mut header) = header_labels.single_mut() {
        **header = zone_name.to_string();
    }
    if let Ok(mut stats) = collectible_labels.single_mut() {
        **stats = format!(
            "CORES {}/{}  •  KEEPSAKES {}/{}  •  KOs {}",
            score.cores_collected,
            score.cores_total,
            score.relics_collected,
            score.relics_total,
            score.ko_count
        );
    }

    let mut latest_ko: Option<BlastZoneKoEvent> = None;
    for ev in ko_events.read() {
        latest_ko = Some(*ev);
    }

    if let Ok((mut banner, mut text)) = banner_labels.single_mut() {
        if let Some(ko) = latest_ko {
            banner.timer = 2.0;
            let prefix = if ko.is_player { "RING OUT!" } else { "KO!" };
            **text = format!(
                "{}  {} ({:.0}%)",
                prefix,
                ko.display_name(),
                ko.final_percent
            );
        } else if banner.timer > 0.0 {
            banner.timer = (banner.timer - time.delta_secs()).max(0.0);
            if banner.timer <= 0.0 {
                **text = String::new();
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_encounter_and_boss_hud(
    enc_status: Res<EncounterStatus>,
    wizard: Res<DpadWizardState>,
    story_ui: Res<StoryUiAssets>,
    bosses: Query<(&EnemyFighter, &EnemyHealth, &BossState)>,
    mut enc_texts: Query<
        (&mut Node, &mut Text),
        (
            With<EncounterBannerText>,
            Without<BossNameText>,
            Without<ZoneHeaderText>,
            Without<KoBannerText>,
            Without<BossHudContainer>,
            Without<BossHpFillBar>,
            Without<StageInfoBadgeBox>,
        ),
    >,
    mut stage_badges: Query<
        &mut Node,
        (
            With<StageInfoBadgeBox>,
            Without<EncounterBannerText>,
            Without<BossHudContainer>,
            Without<BossHpFillBar>,
        ),
    >,
    mut boss_boxes: Query<
        (&mut Node, &mut BorderColor),
        (
            With<BossHudContainer>,
            Without<BossHpFillBar>,
            Without<EncounterBannerText>,
            Without<StageInfoBadgeBox>,
        ),
    >,
    mut boss_portraits: Query<&mut ImageNode, With<BossPortraitImage>>,
    mut boss_names: Query<(&mut Text, &mut TextColor), (With<BossNameText>, Without<EncounterBannerText>)>,
    mut boss_fills: Query<
        (&mut Node, &mut BackgroundColor),
        (
            With<BossHpFillBar>,
            Without<BossHudContainer>,
            Without<EncounterBannerText>,
            Without<StageInfoBadgeBox>,
        ),
    >,
) {
    let active_boss = bosses.iter().next();
    let boss_active = active_boss.is_some();

    // Hide the top-left Stage/Sector badge while a Boss HP bar is active so long boss titles
    // (especially Borealis!) NEVER collide with or overlap the sector header!
    for mut badge_node in &mut stage_badges {
        badge_node.display = if boss_active {
            Display::None
        } else {
            Display::Flex
        };
    }

    if let Ok((mut enc_node, mut text)) = enc_texts.single_mut() {
        let banner_str = if wizard.completed_banner_timer > 0.0 {
            "D-PAD CALIBRATED & SAVED!".to_string()
        } else if boss_active {
            // Suppress redundant "LOCKDOWN • DEFEAT ..." header while Boss HP bar is displayed!
            String::new()
        } else if !enc_status.banner_text.is_empty() {
            enc_status.banner_text.clone()
        } else if let Some(ref title) = enc_status.active_title {
            if enc_status.is_boss {
                String::new()
            } else {
                format!(
                    "LOCKDOWN: {}  •  WAVE {}/{}  •  {} HOSTILES LEFT",
                    title,
                    enc_status.current_wave,
                    enc_status.total_waves,
                    enc_status.enemies_remaining
                )
            }
        } else {
            String::new()
        };
        enc_node.display = if banner_str.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        **text = banner_str;
    }

    for (mut node, mut border) in &mut boss_boxes {
        node.display = if boss_active {
            Display::Flex
        } else {
            Display::None
        };
        if let Some((fighter, _, _)) = active_boss {
            *border = BorderColor::all(match fighter.archetype {
                EnemyArchetype::CryoBoss => Color::srgb(0.32, 0.84, 1.0),
                EnemyArchetype::VoltBoss => Color::srgb(0.76, 0.34, 1.0),
                EnemyArchetype::ArchitectBoss => Color::srgb(1.0, 0.38, 0.22),
                _ => Color::srgb(0.95, 0.32, 0.18),
            });
        }
    }

    if let Some((fighter, hp, boss)) = active_boss {
        let port_opt = match fighter.archetype {
            EnemyArchetype::CryoBoss => story_ui.portrait_borealis.as_ref(),
            EnemyArchetype::VoltBoss => story_ui.portrait_vex9.as_ref(),
            EnemyArchetype::ArchitectBoss => story_ui.portrait_architect.as_ref(),
            _ => story_ui.portrait_vulcanus.as_ref(),
        };
        if let Some(port) = port_opt {
            for mut img in &mut boss_portraits {
                img.image = port.clone();
            }
        }
        if let Ok((mut name, mut name_col)) = boss_names.single_mut() {
            let short_boss = match fighter.archetype {
                EnemyArchetype::FoundryBoss => "VULCANUS",
                EnemyArchetype::CryoBoss => "BOREALIS",
                EnemyArchetype::VoltBoss => "VEX-9",
                EnemyArchetype::ArchitectBoss => "THE ARCHITECT",
                _ => fighter.archetype.display_name(),
            };
            let phase_tag = match (fighter.archetype, boss.phase) {
                (EnemyArchetype::ArchitectBoss, 3..) => "P3 TEMPORAL BREACH",
                (EnemyArchetype::ArchitectBoss, 2) => "P2 ECHOES OF 2085",
                (EnemyArchetype::ArchitectBoss, _) => "P1 SOVEREIGN ORDER",
                (EnemyArchetype::CryoBoss, 2..) => "P2 ABSOLUTE ZERO",
                (EnemyArchetype::VoltBoss, 2..) => "P2 OVERDRIVE",
                (_, 2..) => "P2 OVERDRIVE",
                _ => "PHASE 1",
            };
            **name = format!(
                "{}  •  {}  ({:.0}/{:.0})",
                short_boss, phase_tag, hp.current, hp.max
            );
            *name_col = TextColor(match fighter.archetype {
                EnemyArchetype::CryoBoss => Color::srgb(0.50, 0.90, 1.0),
                EnemyArchetype::VoltBoss => Color::srgb(0.84, 0.48, 1.0),
                EnemyArchetype::ArchitectBoss if boss.phase >= 3 => Color::srgb(1.0, 0.86, 0.32),
                EnemyArchetype::ArchitectBoss => Color::srgb(1.0, 0.46, 0.28),
                _ => COLOR_ACCENT_AMBER,
            });
        }
        if let Ok((mut bar_node, mut bg)) = boss_fills.single_mut() {
            bar_node.width = Val::Percent(hp.ratio() * 100.0);
            *bg = BackgroundColor(match fighter.archetype {
                EnemyArchetype::CryoBoss => {
                    if boss.phase >= 2 {
                        Color::srgb(0.55, 0.95, 1.0)
                    } else {
                        Color::srgb(0.24, 0.72, 1.0)
                    }
                }
                EnemyArchetype::VoltBoss => {
                    if boss.phase >= 2 {
                        Color::srgb(0.92, 0.48, 1.0)
                    } else {
                        Color::srgb(0.68, 0.28, 1.0)
                    }
                }
                EnemyArchetype::ArchitectBoss => {
                    if boss.phase >= 3 {
                        Color::srgb(1.0, 0.78, 0.22)
                    } else if boss.phase >= 2 {
                        Color::srgb(1.0, 0.36, 0.22)
                    } else {
                        Color::srgb(0.88, 0.18, 0.26)
                    }
                }
                _ => {
                    if boss.phase >= 2 {
                        Color::srgb(1.0, 0.62, 0.14)
                    } else {
                        Color::srgb(0.96, 0.24, 0.20)
                    }
                }
            });
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_story_comms_hud(
    comms: Res<StoryCommsState>,
    story_ui: Res<StoryUiAssets>,
    mut overlays: Query<(&mut Node, &mut BorderColor), With<StoryCommsOverlay>>,
    mut portraits: Query<&mut ImageNode, With<StoryCommsPortraitImage>>,
    mut speakers: Query<
        (&mut Text, &mut TextColor),
        (
            With<StoryCommsSpeakerText>,
            Without<StoryCommsBodyText>,
            Without<StoryCommsHintText>,
        ),
    >,
    mut hints: Query<
        (&mut Text, &mut TextColor),
        (
            With<StoryCommsHintText>,
            Without<StoryCommsSpeakerText>,
            Without<StoryCommsBodyText>,
        ),
    >,
    mut bodies: Query<
        &mut Text,
        (
            With<StoryCommsBodyText>,
            Without<StoryCommsSpeakerText>,
            Without<StoryCommsHintText>,
        ),
    >,
) {
    let Some(line) = comms.current else {
        for (mut node, _) in &mut overlays {
            node.display = Display::None;
        }
        return;
    };

    let accent = line.speaker.accent_color();
    for (mut node, mut border) in &mut overlays {
        node.display = Display::Flex;
        *border = BorderColor::all(accent);
    }

    if let Some(handle) = story_ui.portrait_for(line.speaker) {
        for mut img in &mut portraits {
            img.image = handle.clone();
        }
    }

    if let Ok((mut sp_text, mut sp_col)) = speakers.single_mut() {
        **sp_text = line.speaker.display_name().to_string();
        *sp_col = TextColor(accent);
    }

    if let Ok((mut hint_text, mut hint_col)) = hints.single_mut() {
        if comms.is_boss_intro_active() {
            **hint_text = "[A / ENTER: NEXT  •  START: SKIP]".to_string();
            *hint_col = TextColor(COLOR_ACCENT_AMBER);
        } else {
            **hint_text = "[TAB / SELECT: NEXT]".to_string();
            *hint_col = TextColor(COLOR_TEXT_MUTED);
        }
    }

    if let Ok(mut body_text) = bodies.single_mut() {
        **body_text = comms.visible_text();
    }
}

#[allow(clippy::type_complexity)]
fn update_combo_and_run_timer_hud(
    combo: Res<ComboTracker>,
    run_timer: Res<StageRunTimer>,
    mut timer_labels: Query<&mut Text, (With<StageTimerText>, Without<ComboBadgeText>)>,
    mut combo_labels: Query<&mut Text, (With<ComboBadgeText>, Without<StageTimerText>)>,
) {
    if let Ok(mut t_text) = timer_labels.single_mut() {
        let total = run_timer.elapsed_secs.max(0.0);
        let mins = (total / 60.0).floor() as u32;
        let secs = (total % 60.0).floor() as u32;
        let cs = ((total.fract()) * 100.0).floor() as u32;
        **t_text = format!("{mins:02}:{secs:02}.{cs:02}");
    }

    if let Ok(mut c_text) = combo_labels.single_mut() {
        if combo.hits >= 2 {
            **c_text = format!(
                "{} HIT COMBO!  •  +{:.0}%   (BEST: {})",
                combo.hits, combo.damage, combo.best_hits
            );
        } else if combo.best_hits >= 2 {
            **c_text = format!("BEST COMBO: {} HITS ({:.0}%)", combo.best_hits, combo.best_damage);
        } else {
            **c_text = String::new();
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_input_readout_hud(
    player_query: Query<
        (
            &ActionState<PlayerAction>,
            &PlayerIntent,
            &KinematicBody,
            &BusterState,
            &ShieldState,
            Option<&GroundDodgeState>,
            Option<&SmashChargeState>,
            Option<&CounterStance>,
            Option<&MeteorDiveState>,
        ),
        With<Player>,
    >,
    hero_anim: Query<&SpriteSheetAnimator, With<PlayerSpriteVisual>>,
    mut labels: Query<&mut Text, With<InputReadoutText>>,
) {
    let Ok((actions, intent, body, buster, shield, ground_dodge, smash_charge, counter, dive)) =
        player_query.single()
    else {
        return;
    };
    let Ok(mut text) = labels.single_mut() else {
        return;
    };

    let mut active = Vec::new();
    if actions.pressed(&PlayerAction::Jump) {
        active.push("JUMP");
    }
    if actions.pressed(&PlayerAction::MeleeAttack) {
        active.push("MELEE");
    }
    if actions.pressed(&PlayerAction::Special) {
        active.push("SPECIAL");
    }
    if actions.pressed(&PlayerAction::Buster) {
        active.push("BUSTER");
    }
    if actions.pressed(&PlayerAction::SpinDash) {
        active.push("DASH");
    }
    if intent.guard_held || shield.active {
        active.push("GUARD");
    }

    let action_summary = if active.is_empty() {
        "READY".to_string()
    } else {
        active.join("+")
    };

    let state_label = match body.state {
        MovementState::Grounded if body.on_ice => "ICE-SLIDE".to_string(),
        MovementState::Grounded => "GROUND".to_string(),
        MovementState::SpinCharging { charge } => format!("SPIN {:3.0}%", charge * 100.0),
        MovementState::Airborne => "AIR".to_string(),
        MovementState::WallSliding { .. } => "WALL-SLIDE".to_string(),
        MovementState::LoopLocked { .. } => "LOOP 360°".to_string(),
    };

    let charge_tag = if let Some(sc) = smash_charge
        && sc.is_visibly_charging()
    {
        format!("  |  SMASH CHG: {:3.0}%", sc.charge_ratio() * 100.0)
    } else if ground_dodge.is_some_and(GroundDodgeState::is_active) {
        "  |  DODGE!".to_string()
    } else if counter.is_some_and(CounterStance::is_active) {
        "  |  AEGIS COUNTER!".to_string()
    } else if dive.is_some_and(|d| d.active) {
        "  |  METEOR DIVE!".to_string()
    } else if buster.is_fully_charged() {
        "  |  BUSTER: CHARGED!".to_string()
    } else if buster.charge_secs >= 0.15 {
        format!("  |  CHG: {:3.0}%", buster.charge_ratio() * 100.0)
    } else if shield.active {
        format!("  |  SHIELD: {:3.0}%", shield.health_ratio() * 100.0)
    } else {
        String::new()
    };

    let anim_tag = hero_anim
        .single()
        .map(|a| format!("ANIM: {} [{:02}]  |  ", a.current_anim, a.current_frame))
        .unwrap_or_default();

    **text = format!(
        "SPD: {:4.0}  |  {}  |  {}{}{}",
        body.speed(),
        state_label,
        anim_tag,
        action_summary,
        charge_tag
    );
}

/// Updates the Stage 4 live Temporal Era (`2085 ORDER` / `1700s RIFT`), Pulse Countdown,
/// Inverted Gravity / Low-G, and Phase 3 Overdrive Resonance pill badge!
#[allow(clippy::type_complexity)]
fn update_stage4_status_hud(
    time: Res<Time>,
    campaign: Res<CampaignState>,
    world_era: Res<WorldEra>,
    overdrive: Res<OverdriveResonance>,
    players: Query<&KinematicBody, With<Player>>,
    mut boxes: Query<(&mut Node, &mut BorderColor), With<Stage4StatusBadgeBox>>,
    mut texts: Query<(&mut Text, &mut TextColor), With<Stage4StatusBadgeText>>,
) {
    let show = campaign.active_stage == StageId::Stage4AegisPrime || overdrive.active;
    let Ok((mut node, mut border)) = boxes.single_mut() else {
        return;
    };
    if !show {
        node.display = Display::None;
        return;
    }
    node.display = Display::Flex;

    let mut parts: Vec<String> = Vec::new();
    if campaign.active_stage == StageId::Stage4AegisPrime {
        parts.push(format!("ERA: {}", world_era.active.label()));
    }
    if let Some(rem) = world_era.pulse_countdown {
        parts.push(format!("PULSE SHIFT {:.1}s!", rem.max(0.0)));
    }
    if let Ok(body) = players.single() {
        if body.is_gravity_inverted() {
            parts.push("INVERTED GRAVITY".to_string());
        } else if body.gravity_scale < 0.85 {
            parts.push("LOW-G SINGULARITY".to_string());
        }
    }
    if overdrive.active {
        parts.push("OVERDRIVE RESONANCE!".to_string());
    }

    let flash = 0.5 + 0.5 * (time.elapsed_secs() * 18.0).sin();
    let accent = if overdrive.active {
        Color::srgb(1.0, 0.80 + 0.16 * flash, 0.24)
    } else if world_era.pulse_countdown.is_some() {
        Color::srgb(1.0, 0.55 + 0.40 * flash, 0.25)
    } else {
        match world_era.active {
            WorldEraKind::Era2085 => Color::srgb(1.0, 0.38, 0.24),
            WorldEraKind::Era1700 => Color::srgb(0.32, 0.88, 0.96),
        }
    };
    *border = BorderColor::all(accent);
    if let Ok((mut text, mut col)) = texts.single_mut() {
        **text = parts.join("   •   ");
        *col = TextColor(accent);
    }
}

/// Spawns the 4-beat illustrated True Ending epilogue (`AppState::Ending` — `STAGE4_SPEC.md` Section 5).
fn spawn_ending_screen(
    mut commands: Commands,
    mut focus: ResMut<MenuFocus>,
    campaign: Res<CampaignState>,
    story_ui: Res<StoryUiAssets>,
) {
    focus.index = 0;
    focus.count = 3;
    focus.show_moveset_guide = false;
    focus.dispatch_log_page = None;

    let total_secs = campaign.total_playtime_secs.max(0.0);
    let mins = (total_secs / 60.0).floor() as u32;
    let secs = (total_secs % 60.0).floor() as u32;
    let keepsakes = campaign.total_keepsakes_found();

    commands
        .spawn((
            Name::new("EndingScreenRoot"),
            DespawnOnExit(AppState::Ending),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                padding: UiRect::all(Val::Px(24.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.015, 0.045, 0.96)),
        ))
        .with_children(|root| {
            // ── BEAT 0: THE FIVE DIAMONDS ALIGN ──────────────────────────────
            root.spawn((
                EndingBeatPanel(0),
                Node {
                    display: Display::Flex,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    max_width: Val::Px(760.0),
                    padding: UiRect::axes(Val::Px(26.0), Val::Px(18.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.04, 0.10, 0.95)),
                BorderColor::all(Color::srgb(1.0, 0.72, 0.24)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("EPILOGUE  I  /  IV   •   THE FIVE DIAMONDS ALIGN"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));

                if let Some(ref art) = story_ui.ending_diamonds_gate {
                    card.spawn((
                        Node {
                            width: Val::Px(576.0),
                            height: Val::Px(324.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(1.0, 0.72, 0.24)),
                    ))
                    .with_children(|frame| {
                        frame.spawn((
                            ImageNode::new(art.clone()),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                        ));
                    });
                }

                // Five Aspect Diamond Resonance Badges
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    for diamond in [
                        AspectDiamond::Rift,
                        AspectDiamond::Forge,
                        AspectDiamond::Stasis,
                        AspectDiamond::Volt,
                        AspectDiamond::Core,
                    ] {
                        let col = diamond.ui_color();
                        row.spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(9.0), Val::Px(4.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.08, 0.09, 0.16, 0.92)),
                            BorderColor::all(col),
                        ))
                        .with_children(|badge| {
                            badge.spawn((
                                Text::new(diamond.display_name()),
                                TextFont {
                                    font_size: FontSize::Px(10.0),
                                    ..default()
                                },
                                TextColor(col),
                            ));
                        });
                    }
                });

                card.spawn((
                    Text::new("All five Aspect Diamonds rise into orbit around Levy's coat. The violent crimson-gold rift hums into harmony and parts into a calm golden doorway smelling of pine smoke and October rain."),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_PRIMARY),
                ));
            });

            // ── BEAT 1: SIGN-OFF FROM 2085 (MINA & BARNABY) ──────────────────
            root.spawn((
                EndingBeatPanel(1),
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    max_width: Val::Px(760.0),
                    padding: UiRect::axes(Val::Px(26.0), Val::Px(18.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.95)),
                BorderColor::all(COLOR_ACCENT_CYAN),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("EPILOGUE  II  /  IV   •   FINAL TRANSMISSION FROM 2085"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));

                if let Some(ref art) = story_ui.ending_comms_2085 {
                    card.spawn((
                        Node {
                            width: Val::Px(576.0),
                            height: Val::Px(324.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(COLOR_ACCENT_CYAN),
                    ))
                    .with_children(|frame| {
                        frame.spawn((
                            ImageNode::new(art.clone()),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                        ));
                    });
                }

                // Compact side-by-side Mina & Barnaby Comms Sign-Off Strip
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|strip| {
                    strip
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                flex_basis: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(COLOR_PANEL_BG),
                            BorderColor::all(COLOR_ACCENT_AMBER),
                        ))
                        .with_children(|col| {
                            col.spawn((
                                Text::new("MINA  •  RESISTANCE COMMS"),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(COLOR_ACCENT_AMBER),
                            ));
                            col.spawn((
                                Text::new("\"Go get 'em, 1700s. We'll clean up the rest of 2085 down here.\""),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(COLOR_TEXT_PRIMARY),
                            ));
                        });

                    strip
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                flex_basis: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                ..default()
                            },
                            BackgroundColor(COLOR_PANEL_BG),
                            BorderColor::all(Color::srgb(0.45, 0.92, 0.62)),
                        ))
                        .with_children(|col| {
                            col.spawn((
                                Text::new("BARNABY  •  FIELD ENGINEER"),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.45, 0.92, 0.62)),
                            ));
                            col.spawn((
                                Text::new("\"Aegis Prime's relays are dark across every sector. Keep your boots dry—give 'em hell in 1778, lad!\""),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(COLOR_TEXT_PRIMARY),
                            ));
                        });
                });
            });

            // ── BEAT 2: HOMECOMING KEY-ART (AUTUMN, 1778) ────────────────────
            root.spawn((
                EndingBeatPanel(2),
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    max_width: Val::Px(760.0),
                    padding: UiRect::axes(Val::Px(26.0), Val::Px(20.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.035, 0.04, 0.95)),
                BorderColor::all(Color::srgb(1.0, 0.72, 0.28)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("EPILOGUE  III  /  IV   •   HOMECOMING  —  AUTUMN, 1778"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));
                if let Some(ref art) = story_ui.ending_homecoming {
                    card.spawn((
                        Node {
                            width: Val::Px(640.0),
                            height: Val::Px(360.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(1.0, 0.72, 0.28)),
                    ))
                    .with_children(|frame| {
                        frame.spawn((
                            ImageNode::new(art.clone()),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                        ));
                    });
                }
                card.spawn((
                    Text::new("Levy steps onto the quiet dirt road beneath turning maples as the portal seals into golden dust behind him. Ahead, a warm farmhouse window burns against the dusk."),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_PRIMARY),
                ));
            });

            // ── BEAT 3: CAMPAIGN COMPLETE SUMMARY CARD ───────────────────────
            root.spawn((
                EndingBeatPanel(3),
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    max_width: Val::Px(760.0),
                    padding: UiRect::axes(Val::Px(42.0), Val::Px(26.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_BG),
                BorderColor::all(Color::srgb(1.0, 0.38, 0.24)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("VELOCITY // BREAKER"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_CYAN),
                ));
                card.spawn((
                    Text::new("CAMPAIGN COMPLETE!"),
                    TextFont {
                        font_size: FontSize::Px(42.0),
                        ..default()
                    },
                    TextColor(COLOR_ACCENT_AMBER),
                ));

                // Core Diamond Aspect Unlock Banner
                card.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.18, 0.05, 0.06, 0.94)),
                    BorderColor::all(Color::srgb(1.0, 0.38, 0.24)),
                ))
                .with_children(|banner| {
                    banner.spawn((
                        Text::new("CORE DIAMOND ASPECT UNLOCKED!  •  SINGULARITY NOVA + GRAVITY SNAP"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.80, 0.34)),
                    ));
                });

                card.spawn((
                    Text::new(format!(
                        "TOTAL PLAYTIME:  {mins:02}:{secs:02}   |   1700s KEEPSAKES FOUND:  {keepsakes} / 12"
                    )),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(COLOR_TEXT_PRIMARY),
                ));

                // Stage 1–4 Best Ranks Strip
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|ranks| {
                    for meta in &STAGE_REGISTRY {
                        let rank_str = campaign.stage_best_ranks[meta.id.index()]
                            .as_deref()
                            .unwrap_or("—");
                        let rank_col = match rank_str {
                            "S" => Color::srgb(1.0, 0.82, 0.24),
                            "A" => COLOR_ACCENT_CYAN,
                            "B" => Color::srgb(0.48, 0.92, 0.62),
                            _ => COLOR_TEXT_MUTED,
                        };
                        ranks
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: Val::Px(3.0),
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                    border: UiRect::all(Val::Px(1.5)),
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.92)),
                                BorderColor::all(rank_col),
                            ))
                            .with_children(|cell| {
                                cell.spawn((
                                    Text::new(format!("STAGE {}: {}", meta.number, meta.short_name)),
                                    TextFont {
                                        font_size: FontSize::Px(10.0),
                                        ..default()
                                    },
                                    TextColor(COLOR_TEXT_MUTED),
                                ));
                                cell.spawn((
                                    Text::new(format!("RANK  {rank_str}")),
                                    TextFont {
                                        font_size: FontSize::Px(18.0),
                                        ..default()
                                    },
                                    TextColor(rank_col),
                                ));
                            });
                    }
                });

                // Interactive Replay / Title buttons
                card.spawn(Node {
                    margin: UiRect::top(Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_menu_button(
                        btns,
                        "REPLAY WITH CORE DIAMOND (STAGE 1)  [ENTER / A]",
                        MenuButtonAction::PlayStage1,
                        0,
                    );
                    spawn_menu_button(
                        btns,
                        "REPLAY STAGE 4: AEGIS PRIME",
                        MenuButtonAction::PlayStage4,
                        1,
                    );
                    spawn_menu_button(btns, "RETURN TO TITLE", MenuButtonAction::ReturnToTitle, 2);
                });
            });

            // Footer prompt for Beats 0..=2 (hidden automatically on Beat 3 Summary Card)
            root.spawn((
                EndingPromptFooter,
                Text::new("[A / ENTER / SPACE / CLICK: CONTINUE   •   ESC / START: SKIP TO SUMMARY]"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(COLOR_TEXT_MUTED),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn handle_ending_screen_input(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut ending: ResMut<EndingState>,
    audio_settings: Res<AudioSettings>,
    ui_audio: Res<UiAudioAssets>,
    menu_input: Query<&ActionState<MenuAction>, With<MenuInput>>,
) {
    ending.beat_elapsed += time.delta_secs();
    if ending.beat >= 3 || ending.beat_elapsed < 0.22 {
        return;
    }

    let menu_act = menu_input.single().ok();
    let skip = keys.just_pressed(KeyCode::Escape)
        || menu_act.is_some_and(|a| a.just_pressed(&MenuAction::Cancel));
    if skip {
        ending.beat = 3;
        ending.beat_elapsed = 0.0;
        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
        return;
    }

    let advance = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Enter)
        || mouse.just_pressed(MouseButton::Left)
        || menu_act.is_some_and(|a| a.just_pressed(&MenuAction::Confirm));
    if advance {
        ending.advance();
        play_ui_sfx(&mut commands, &ui_audio.click, audio_settings.effective_sfx());
    }
}

#[allow(clippy::type_complexity)]
fn update_ending_screen_visuals(
    ending: Res<EndingState>,
    mut panels: Query<(&EndingBeatPanel, &mut Node), Without<EndingPromptFooter>>,
    mut footers: Query<&mut Node, (With<EndingPromptFooter>, Without<EndingBeatPanel>)>,
) {
    for (panel, mut node) in &mut panels {
        node.display = if panel.0 == ending.beat {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut node in &mut footers {
        node.display = if ending.beat < 3 {
            Display::Flex
        } else {
            Display::None
        };
    }
}

#[cfg(test)]
mod title_rail_tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn test_rank_medallions_by_tier() {
        let s = rank_medallion(Some("S"));
        assert_eq!((s.letter.as_str(), s.color, s.filled), ("S", RANK_COLOR_S, true));
        for (rank, color) in [("A", RANK_COLOR_A), ("B", RANK_COLOR_B), ("C", RANK_COLOR_C)] {
            let m = rank_medallion(Some(rank));
            assert_eq!((m.letter.as_str(), m.color, m.filled), (rank, color, false));
        }
        let empty = rank_medallion(None);
        assert_eq!((empty.letter.as_str(), empty.filled), ("–", false));
        assert!(empty.color.alpha() < 0.75, "an uncleared stage's medallion is dim");

        // Every tier reads differently at a glance.
        let colors = [RANK_COLOR_S, RANK_COLOR_A, RANK_COLOR_B, RANK_COLOR_C, empty.color];
        for (i, a) in colors.iter().enumerate() {
            for b in &colors[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // A rank string from an older save still shows, in the lowest tier's colour.
        assert_eq!(rank_medallion(Some("D")).letter, "D");
        assert_eq!(rank_medallion(Some("D")).color, RANK_COLOR_C);
    }

    #[test]
    fn test_title_rail_stage_progress() {
        let mut campaign = CampaignState {
            stage2_cleared: true,
            ..Default::default()
        };
        campaign.stage_best_ranks[StageId::Stage2Cryo.index()] = Some("A".into());
        campaign.found_keepsakes[StageId::Stage2Cryo.index()] = [true, true, false];

        assert_eq!(title_stage_medallion(StageId::Stage2Cryo, &campaign).letter, "A");
        assert_eq!(title_stage_progress(StageId::Stage2Cryo, &campaign), "KEEPSAKES 2/3");
        assert_eq!(title_stage_medallion(StageId::Prologue, &campaign).letter, "–");
        assert_eq!(title_stage_progress(StageId::Prologue, &campaign), "NOT CLEARED YET");
        assert_eq!(title_stage_progress(StageId::Stage4AegisPrime, &campaign), "THE FINALE");
        // Cleared on a save from before ranks were kept: no medallion, but keepsakes count.
        campaign.prologue_cleared = true;
        assert_eq!(title_stage_medallion(StageId::Prologue, &campaign).letter, "–");
        assert_eq!(title_stage_progress(StageId::Prologue, &campaign), "KEEPSAKES 0/1");

        // The rail lists the stages in campaign order.
        assert_eq!(
            TITLE_STAGE_BUTTONS.map(|(_, _, stage, _)| stage),
            crate::state::CAMPAIGN_ORDER
        );
    }

    /// The rail keeps the menu's nine items and their order (stages 0-4, then the system
    /// entries, which keyboard, gamepad and `title_column_jump` rely on), and each stage shows
    /// its saved rank on a medallion.
    #[test]
    fn test_title_rail_items_and_medallions() {
        use bevy::asset::AssetPlugin;
        use bevy::state::app::StatesPlugin;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            StatesPlugin,
            crate::state::GameStatePlugin,
            crate::input::GameInputPlugin,
            crate::audio::GameAudioPlugin,
            GameUiPlugin,
        ));
        app.init_asset::<Image>()
            .init_asset::<AudioSource>()
            .add_message::<bevy::window::WindowResized>();
        let mut campaign = CampaignState {
            stage1_cleared: true,
            stage3_cleared: true,
            ..Default::default()
        };
        campaign.stage_best_ranks[StageId::Stage1Foundry.index()] = Some("S".into());
        campaign.stage_best_ranks[StageId::Stage3OrbitalSpire.index()] = Some("B".into());
        app.insert_resource(campaign);
        app.finish();
        app.cleanup();
        app.world_mut().run_schedule(bevy::state::state::StateTransition);

        let world = app.world_mut();
        let mut items: Vec<(usize, MenuButtonAction, Entity)> = world
            .query_filtered::<(Entity, &MenuItemIndex, &MenuButtonAction), With<TitleRailItem>>()
            .iter(world)
            .map(|(e, idx, action)| (idx.0, *action, e))
            .collect();
        items.sort_by_key(|(idx, ..)| *idx);
        let order: Vec<usize> = items.iter().map(|(idx, ..)| *idx).collect();
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        let actions: Vec<MenuButtonAction> = items.iter().map(|(_, action, _)| *action).collect();
        assert_eq!(
            actions,
            [
                MenuButtonAction::PlayPrologue,
                MenuButtonAction::PlayStage1,
                MenuButtonAction::PlayStage2,
                MenuButtonAction::PlayStage3,
                MenuButtonAction::PlayStage4,
                MenuButtonAction::ToggleMovesetGuide,
                MenuButtonAction::OpenDispatchLog,
                MenuButtonAction::CalibrateDpad,
                MenuButtonAction::Quit,
            ]
        );

        fn texts_under(world: &World, root: Entity, out: &mut Vec<String>) {
            if let Some(children) = world.get::<Children>(root) {
                for child in children.iter() {
                    if let Some(text) = world.get::<Text>(child) {
                        out.push(text.0.clone());
                    }
                    texts_under(world, child, out);
                }
            }
        }
        for ((_, _, entity), letter) in items[..5].iter().zip(["–", "S", "–", "B", "–"]) {
            let mut texts = Vec::new();
            texts_under(world, *entity, &mut texts);
            assert!(texts.iter().any(|t| t == letter), "medallion {letter:?} in {texts:?}");
        }
    }

    #[test]
    fn test_title_rail_lights_only_the_focused_entry() {
        let mut world = World::new();
        world.insert_resource(MenuFocus {
            index: 6,
            count: 9,
            ..default()
        });
        let entries: Vec<(Entity, Entity)> = (0..9)
            .map(|i| {
                let item = world
                    .spawn((
                        TitleRailItem,
                        MenuItemIndex(i),
                        Hovered::default(),
                        BackgroundColor(Color::NONE),
                        BackgroundGradient::default(),
                        BorderColor::all(Color::NONE),
                    ))
                    .id();
                let label = world
                    .spawn((TitleRailLabel(i), TextColor(COLOR_TEXT_PRIMARY)))
                    .id();
                (item, label)
            })
            .collect();

        world.run_system_once(style_menu_buttons).unwrap();
        world.run_system_once(style_title_rail).unwrap();

        for (i, (item, label)) in entries.into_iter().enumerate() {
            let lit = i == 6;
            let bar = world.get::<BorderColor>(item).unwrap().left;
            assert_eq!(bar, if lit { COLOR_ACCENT_CYAN } else { Color::NONE }, "item {i}");
            let fill = world.get::<BackgroundGradient>(item).unwrap();
            assert_eq!(fill.0.is_empty(), !lit, "item {i}");
            assert_eq!(
                world.get::<BackgroundColor>(item).unwrap().0,
                Color::NONE,
                "the boxed menu style leaves rail items alone"
            );
            let alpha = world.get::<TextColor>(label).unwrap().0.alpha();
            assert_eq!(alpha >= 1.0, lit, "label {i}");
        }
    }
}
