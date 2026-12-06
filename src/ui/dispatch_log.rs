//! The Dispatch Log: every story dispatch heard so far, one page per stage, opened from the
//! title screen. Comms play mid-action, so this is where players catch up on what they missed.
//! Unheard dispatches and keepsakes still hidden show as gaps, with a hint for keepsakes.

use bevy::prelude::*;

use super::{
    COLOR_ACCENT_AMBER, COLOR_ACCENT_CYAN, COLOR_BORDER_IDLE, COLOR_TEXT_MUTED,
    COLOR_TEXT_PRIMARY, MenuFocus,
};
use crate::state::{AppState, CAMPAIGN_ORDER, CampaignState, StageId};
use crate::story::{
    SpeakerId, StoryBeat, act_relic_names, beats_for_stage, keepsake_found, script_for_beat,
    zone_keepsake_counts,
};

/// What a row of a Dispatch Log page shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowKind {
    /// A heard line, colored by its speaker.
    Line(SpeakerId),
    /// A dispatch not heard yet.
    Unheard,
    /// A keepsake, found or still hidden.
    Keepsake { found: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DispatchRow {
    pub kind: RowKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DispatchPage {
    pub title: String,
    pub summary: String,
    pub rows: Vec<DispatchRow>,
    pub heard: usize,
    pub total: usize,
}

fn speaker_short_name(speaker: SpeakerId) -> &'static str {
    let full = speaker.display_name();
    full.split("  •").next().unwrap_or(full)
}

fn keepsake_hint(stage: StageId, slot: usize) -> &'static str {
    match (stage, slot) {
        (StageId::Prologue, _) => "up and off the main path",
        (_, 0) => "early in the stage",
        (_, 1) => "around the middle of the stage",
        _ => "late in the stage",
    }
}

/// Heard and total dispatches across the whole campaign.
pub(crate) fn campaign_dispatch_counts(campaign: &CampaignState) -> (usize, usize) {
    CAMPAIGN_ORDER.iter().fold((0, 0), |(heard, total), &stage| {
        let beats = beats_for_stage(stage);
        let h = beats
            .iter()
            .filter(|b| campaign.heard_dispatches.contains(&b.id()))
            .count();
        (heard + h, total + beats.len())
    })
}

/// Builds the Dispatch Log page for `stage` from the saved campaign.
pub(crate) fn build_dispatch_page(stage: StageId, campaign: &CampaignState) -> DispatchPage {
    let heard = |beat: StoryBeat| campaign.heard_dispatches.contains(&beat.id());
    let beats = beats_for_stage(stage);
    let last_act = stage.acts().len() - 1;
    let mut rows = Vec::new();

    for &beat in beats {
        // A zone keepsake belongs to its last act; earlier acts have keepsakes of their own.
        let keepsake = beat
            .relic_slot()
            .map(|slot| (last_act, slot))
            .or_else(|| beat.act_keepsake().map(|(_, act, slot)| (act, slot)));
        if let Some((act, slot)) = keepsake {
            let found = heard(beat) || keepsake_found(campaign, stage, act, slot);
            let text = if found {
                format!("KEEPSAKE: {}", act_relic_names(stage, act)[slot])
            } else if act < last_act {
                format!(
                    "KEEPSAKE: ???  (still hidden in {})",
                    stage.act(act).title
                )
            } else {
                format!("KEEPSAKE: ???  (still hidden {})", keepsake_hint(stage, slot))
            };
            rows.push(DispatchRow {
                kind: RowKind::Keepsake { found },
                text,
            });
            if !found {
                continue;
            }
        } else if !heard(beat) {
            rows.push(DispatchRow {
                kind: RowKind::Unheard,
                text: "-  DISPATCH NOT YET HEARD  -".to_string(),
            });
            continue;
        }
        for line in script_for_beat(beat) {
            rows.push(DispatchRow {
                kind: RowKind::Line(line.speaker),
                text: format!("{}: {}", speaker_short_name(line.speaker), line.text),
            });
        }
    }

    let heard_count = beats.iter().filter(|&&b| heard(b)).count();
    let keepsake_total = zone_keepsake_counts(campaign, stage).1;
    let keepsakes_found = rows
        .iter()
        .filter(|r| r.kind == RowKind::Keepsake { found: true })
        .count();
    let rank = campaign.stage_best_ranks[stage.index()]
        .as_deref()
        .unwrap_or("-");
    let page_no = CAMPAIGN_ORDER.iter().position(|&s| s == stage).unwrap_or(0) + 1;
    DispatchPage {
        title: format!("{}   ({page_no}/{})", stage.full_title(), CAMPAIGN_ORDER.len()),
        summary: format!(
            "DISPATCHES HEARD {heard_count}/{}   •   KEEPSAKES {keepsakes_found}/{keepsake_total}   •   BEST RANK {rank}",
            beats.len()
        ),
        rows,
        heard: heard_count,
        total: beats.len(),
    }
}

/// Root of the Dispatch Log overlay (hidden unless open).
#[derive(Component)]
pub(crate) struct DispatchLogOverlay;

/// The node whose children are rebuilt for each page.
#[derive(Component)]
struct DispatchLogBody;

pub(crate) fn register(app: &mut App) {
    app.add_systems(OnEnter(AppState::Title), spawn_dispatch_log_overlay)
        .add_systems(
            Update,
            sync_dispatch_log_overlay.run_if(in_state(AppState::Title)),
        );
}

fn spawn_dispatch_log_overlay(mut commands: Commands) {
    commands
        .spawn((
            Name::new("DispatchLogOverlay"),
            DispatchLogOverlay,
            DespawnOnExit(AppState::Title),
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.05, 0.90)),
        ))
        .with_children(|root| {
            root.spawn((
                DispatchLogBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    max_width: Val::Px(980.0),
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(20.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.11, 0.96)),
                BorderColor::all(COLOR_BORDER_IDLE),
            ));
        });
}

fn text_row(text: String, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn sync_dispatch_log_overlay(
    mut commands: Commands,
    focus: Res<MenuFocus>,
    campaign: Res<CampaignState>,
    mut shown_page: Local<Option<usize>>,
    mut overlays: Query<&mut Node, With<DispatchLogOverlay>>,
    bodies: Query<Entity, With<DispatchLogBody>>,
) {
    for mut node in &mut overlays {
        node.display = if focus.dispatch_log_page.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    let Some(page_idx) = focus.dispatch_log_page else {
        *shown_page = None;
        return;
    };
    if *shown_page == Some(page_idx) && !campaign.is_changed() {
        return;
    }
    let Ok(body) = bodies.single() else {
        return;
    };
    *shown_page = Some(page_idx);

    let stage = CAMPAIGN_ORDER[page_idx % CAMPAIGN_ORDER.len()];
    let page = build_dispatch_page(stage, &campaign);
    commands.entity(body).despawn_children();
    commands.entity(body).with_children(|b| {
        b.spawn(text_row("DISPATCH LOG".into(), 13.0, COLOR_ACCENT_AMBER));
        b.spawn(text_row(format!("<  {}  >", page.title), 20.0, COLOR_ACCENT_CYAN));
        b.spawn(text_row(page.summary.clone(), 12.0, COLOR_TEXT_MUTED));
        b.spawn(Node {
            height: Val::Px(6.0),
            ..default()
        });
        for row in &page.rows {
            let color = match row.kind {
                RowKind::Line(speaker) => speaker.accent_color(),
                RowKind::Unheard => COLOR_TEXT_MUTED.with_alpha(0.55),
                RowKind::Keepsake { found: true } => COLOR_ACCENT_AMBER,
                RowKind::Keepsake { found: false } => COLOR_TEXT_MUTED.with_alpha(0.75),
            };
            b.spawn(text_row(row.text.clone(), 13.0, color));
        }
        b.spawn(Node {
            height: Val::Px(6.0),
            ..default()
        });
        b.spawn(text_row(
            "LEFT / RIGHT: CHANGE STAGE    •    A / B / ENTER / ESC: CLOSE".into(),
            11.0,
            COLOR_TEXT_PRIMARY.with_alpha(0.8),
        ));
    });
}
