//! Slim "ARMOR" meter under the boss HP bar: how close the boss is to a Super-Armor
//! Combo-Breakout ([`breakout_pressure`]).
//!
//! It fills with pressure: dim below the warning threshold, steady pale white-gold in the
//! warning band (matching the boss's strain outline), then hot amber-to-red and blinking at
//! critical. When the boss breaks out the label flashes "BREAKOUT!" for
//! [`BREAKOUT_LABEL_SECS`].

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::enemies::{ArmorStrainBand, BREAKOUT_CRITICAL_PRESSURE, BossState, breakout_pressure};
use crate::state::AppState;

/// How long the "BREAKOUT!" label stays up after a breakout (s).
pub const BREAKOUT_LABEL_SECS: f32 = 1.0;
/// Blink rate of the critical meter and the "BREAKOUT!" flash (Hz, on+off cycles).
pub const ARMOR_METER_BLINK_HZ: f32 = 8.0;
/// Width of the whole meter row; matches the boss HP bar above it.
const ARMOR_METER_ROW_WIDTH: f32 = 236.0;

/// Label text in the calm / warning / critical bands.
pub const ARMOR_LABEL: &str = "ARMOR";
/// Label text while the breakout flash is up.
pub const BREAKOUT_LABEL: &str = "BREAKOUT!";

/// Dim, unthreatening fill below the warning threshold.
const CALM_FILL: Color = Color::srgb(0.58, 0.55, 0.47);
/// Pale white-gold: the warning band, same family as the boss's strain outline.
const WARNING_FILL: Color = Color::srgb(1.0, 0.93, 0.66);
/// Critical fill at [`BREAKOUT_CRITICAL_PRESSURE`] (amber)...
const CRITICAL_FILL_LOW: [f32; 3] = [1.0, 0.62, 0.12];
/// ...turning red right before the break.
const CRITICAL_FILL_HIGH: [f32; 3] = [1.0, 0.16, 0.10];
const LABEL_DIM: Color = Color::srgb(0.62, 0.62, 0.66);
const BREAKOUT_FLASH: Color = Color::srgb(1.0, 0.97, 0.82);

/// The row under the boss HP bar.
#[derive(Component, Debug)]
pub struct BossArmorMeterRow;

/// "ARMOR" / "BREAKOUT!" label.
#[derive(Component, Debug)]
pub struct BossArmorMeterLabel;

/// The fill bar inside the meter track.
#[derive(Component, Debug)]
pub struct BossArmorMeterFill;

/// What the meter shows for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorMeterLook {
    pub band: ArmorStrainBand,
    /// Fill width as a fraction of the track (`0..=1`).
    pub fill_frac: f32,
    pub fill_color: Color,
    pub label: &'static str,
    pub label_color: Color,
    /// `false` on the "off" half of a blink (critical band and breakout flash).
    pub lit: bool,
}

fn blink_on(elapsed: f32) -> bool {
    ((elapsed.max(0.0) * ARMOR_METER_BLINK_HZ * 2.0) as u32).is_multiple_of(2)
}

/// The meter's look for `pressure` (see [`breakout_pressure`]), with the "BREAKOUT!" flash up
/// while `breakout_hold > 0`. `elapsed` (s) drives the blinking. Pure, for headless tests.
pub fn armor_meter_look(pressure: f32, breakout_hold: f32, elapsed: f32) -> ArmorMeterLook {
    let pressure = pressure.clamp(0.0, 1.0);
    if breakout_hold > 0.0 {
        let lit = blink_on(elapsed);
        return ArmorMeterLook {
            band: ArmorStrainBand::Critical,
            fill_frac: 1.0,
            fill_color: if lit {
                BREAKOUT_FLASH
            } else {
                BREAKOUT_FLASH.with_alpha(0.35)
            },
            label: BREAKOUT_LABEL,
            label_color: if lit {
                BREAKOUT_FLASH
            } else {
                Color::srgb(1.0, 0.62, 0.12)
            },
            lit,
        };
    }
    let band = ArmorStrainBand::from_pressure(pressure);
    let (fill_color, label_color, lit) = match band {
        ArmorStrainBand::Calm => (CALM_FILL, LABEL_DIM, true),
        ArmorStrainBand::Warning => (WARNING_FILL, WARNING_FILL, true),
        ArmorStrainBand::Critical => {
            let c = ((pressure - BREAKOUT_CRITICAL_PRESSURE) / (1.0 - BREAKOUT_CRITICAL_PRESSURE))
                .clamp(0.0, 1.0);
            let [r0, g0, b0] = CRITICAL_FILL_LOW;
            let [r1, g1, b1] = CRITICAL_FILL_HIGH;
            let hot = Color::srgb(r0 + (r1 - r0) * c, g0 + (g1 - g0) * c, b0 + (b1 - b0) * c);
            let lit = blink_on(elapsed);
            let fill = if lit { hot } else { hot.with_alpha(0.35) };
            (fill, hot, lit)
        }
    };
    ArmorMeterLook {
        band,
        fill_frac: pressure,
        fill_color,
        label: ARMOR_LABEL,
        label_color,
        lit,
    }
}

/// Holds the "BREAKOUT!" label up for [`BREAKOUT_LABEL_SECS`] after each breakout.
///
/// A breakout sets `BossState::breakout_flash_timer` (it only ever jumps up at a breakout and
/// counts down otherwise), so a rise in that timer starts the hold.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct BossArmorMeterState {
    /// Seconds the "BREAKOUT!" label has left.
    pub breakout_hold: f32,
    last_flash: f32,
}

impl BossArmorMeterState {
    /// Advances by `dt` seconds having seen the boss's current `breakout_flash_timer`
    /// (`None` when no boss is up); returns the remaining hold.
    pub fn advance(&mut self, flash_timer: Option<f32>, dt: f32) -> f32 {
        let flash = flash_timer.unwrap_or(0.0);
        if flash > self.last_flash + 1e-4 {
            self.breakout_hold = BREAKOUT_LABEL_SECS;
        } else {
            self.breakout_hold = (self.breakout_hold - dt).max(0.0);
        }
        if flash_timer.is_none() {
            self.breakout_hold = 0.0;
        }
        self.last_flash = flash;
        self.breakout_hold
    }
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<BossArmorMeterState>().add_systems(
        Update,
        update_boss_armor_meter.run_if(in_state(AppState::Playing)),
    );
}

/// Spawns the meter row; call inside the boss HP bar's column, right after the HP bar.
pub(crate) fn spawn_boss_armor_meter(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            BossArmorMeterRow,
            Node {
                width: Val::Px(ARMOR_METER_ROW_WIDTH),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                BossArmorMeterLabel,
                Text::new(ARMOR_LABEL),
                TextFont {
                    font_size: FontSize::Px(9.0),
                    ..default()
                },
                TextColor(LABEL_DIM),
                Node {
                    min_width: Val::Px(56.0),
                    ..default()
                },
            ));
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    height: Val::Px(5.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.06, 0.05, 0.07)),
                BorderColor::all(Color::srgb(0.30, 0.28, 0.26)),
            ))
            .with_children(|track| {
                track.spawn((
                    BossArmorMeterFill,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(CALM_FILL),
                ));
            });
        });
}

#[allow(clippy::type_complexity)]
fn update_boss_armor_meter(
    time: Res<Time>,
    mut meter: ResMut<BossArmorMeterState>,
    bosses: Query<&BossState>,
    mut labels: Query<(&mut Text, &mut TextColor), With<BossArmorMeterLabel>>,
    mut fills: Query<(&mut Node, &mut BackgroundColor), With<BossArmorMeterFill>>,
) {
    let boss = bosses.iter().next();
    let hold = meter.advance(boss.map(|b| b.breakout_flash_timer), time.delta_secs());
    let Some(boss) = boss else {
        return;
    };
    let look = armor_meter_look(breakout_pressure(boss), hold, time.elapsed_secs());
    for (mut node, mut bg) in &mut fills {
        let width = Val::Percent(look.fill_frac * 100.0);
        if node.width != width {
            node.width = width;
        }
        bg.set_if_neq(BackgroundColor(look.fill_color));
    }
    for (mut text, mut color) in &mut labels {
        if text.0 != look.label {
            text.0 = look.label.to_string();
        }
        color.set_if_neq(TextColor(look.label_color));
    }
}
