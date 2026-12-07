//! Opt-in screenshot script, for checking menus and stages without anyone at the keyboard.
//!
//! Off unless `VB_CAPTURE` is set to a `;`-separated script, for example:
//!
//! ```text
//! VB_CAPTURE="wait 3; shot title; log 0; wait 1; shot log; close; stage 4; wait 5; well; wait 2; shot aegis; quit"
//! ```
//!
//! | step | does |
//! |---|---|
//! | `wait <secs>` | waits (real time) |
//! | `shot <name>` | saves the window to `<VB_CAPTURE_DIR or target/captures>/<name>.png` |
//! | `log <page>` / `close` | opens the Dispatch Log on a page (0 = Prologue) / closes overlays |
//! | `stage <0-4>` | plays a stage (0 = Prologue) |
//! | `act <0-4> <act>` | plays act `act` of a stage (0 = its first; Foundry Act 2 is `act 1 1`) |
//! | `tp <x> <y>` | moves Levy |
//! | `well [dx dy]` | moves Levy beside the first hazard singularity (or to its center + offset) |
//! | `pause` | toggles the pause menu |
//! | `quit` | exits |
//!
//! Screenshots come from the engine, so no OS screen-recording or keystroke access is needed.

use std::collections::VecDeque;
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use super::MenuFocus;
use crate::physics::{KinematicBody, SingularityWell};
use crate::player::Player;
use crate::state::{CAMPAIGN_ORDER, GameStateCommand};

pub const CAPTURE_ENV: &str = "VB_CAPTURE";
pub const CAPTURE_DIR_ENV: &str = "VB_CAPTURE_DIR";

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureStep {
    Wait(f32),
    Shot(String),
    Log(usize),
    Close,
    Stage(usize),
    /// `(stage, act)`: plays act `act` (0-based) of a stage.
    Act(usize, usize),
    Teleport(Vec2),
    /// `None`: just left of the well. `Some(offset)`: the well's center plus `offset`.
    BesideWell(Option<Vec2>),
    Pause,
    Quit,
}

/// Parses a capture script. Unknown or malformed steps are errors, so a typo can't silently
/// produce the wrong screenshots.
pub fn parse_capture_script(script: &str) -> Result<Vec<CaptureStep>, String> {
    let mut steps = Vec::new();
    for raw in script.split(';') {
        let words: Vec<&str> = raw.split_whitespace().collect();
        let num = |i: usize| -> Result<f32, String> {
            words
                .get(i)
                .and_then(|w| w.parse::<f32>().ok())
                .ok_or_else(|| format!("'{}' needs a number", raw.trim()))
        };
        let step = match words.as_slice() {
            [] => continue,
            ["wait", ..] => CaptureStep::Wait(num(1)?),
            ["shot", name] => CaptureStep::Shot((*name).to_string()),
            ["log", ..] => CaptureStep::Log(num(1)? as usize % CAMPAIGN_ORDER.len()),
            ["close"] => CaptureStep::Close,
            ["stage", ..] => {
                let n = num(1)? as usize;
                if n >= CAMPAIGN_ORDER.len() {
                    return Err(format!("stage {n} doesn't exist (0-4)"));
                }
                CaptureStep::Stage(n)
            }
            ["act", ..] => {
                let n = num(1)? as usize;
                if n >= CAMPAIGN_ORDER.len() {
                    return Err(format!("stage {n} doesn't exist (0-4)"));
                }
                let act = num(2)? as usize;
                if act >= CAMPAIGN_ORDER[n].acts().len() {
                    return Err(format!("stage {n} has no act {act}"));
                }
                CaptureStep::Act(n, act)
            }
            ["tp", ..] => CaptureStep::Teleport(Vec2::new(num(1)?, num(2)?)),
            ["well"] => CaptureStep::BesideWell(None),
            ["well", _, _] => CaptureStep::BesideWell(Some(Vec2::new(num(1)?, num(2)?))),
            ["pause"] => CaptureStep::Pause,
            ["quit"] => CaptureStep::Quit,
            _ => return Err(format!("unknown capture step '{}'", raw.trim())),
        };
        steps.push(step);
    }
    Ok(steps)
}

#[derive(Resource, Debug)]
struct CaptureScript {
    steps: VecDeque<CaptureStep>,
    resume_at: f32,
    dir: PathBuf,
}

pub(crate) fn register(app: &mut App) {
    let Ok(script) = std::env::var(CAPTURE_ENV) else {
        return;
    };
    match parse_capture_script(&script) {
        Ok(steps) => {
            let dir = std::env::var(CAPTURE_DIR_ENV)
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("target/captures"));
            if let Err(e) = std::fs::create_dir_all(&dir) {
                warn!("capture: can't create {}: {e}", dir.display());
                return;
            }
            info!("capture: {} steps, screenshots to {}", steps.len(), dir.display());
            app.insert_resource(CaptureScript {
                steps: steps.into(),
                resume_at: 0.0,
                dir,
            })
            .add_systems(Update, run_capture_script);
        }
        Err(e) => warn!("capture: {CAPTURE_ENV} ignored: {e}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_capture_script(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut script: ResMut<CaptureScript>,
    mut focus: ResMut<MenuFocus>,
    mut state_commands: MessageWriter<GameStateCommand>,
    mut exit: MessageWriter<AppExit>,
    mut players: Query<&mut KinematicBody, With<Player>>,
    wells: Query<&SingularityWell>,
) {
    let now = time.elapsed_secs();
    while now >= script.resume_at {
        let Some(step) = script.steps.pop_front() else {
            return;
        };
        info!("capture: {step:?}");
        match step {
            CaptureStep::Wait(secs) => script.resume_at = now + secs,
            CaptureStep::Shot(name) => {
                let path = script.dir.join(format!("{name}.png"));
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
                // One shot per frame.
                script.resume_at = now + 0.25;
            }
            CaptureStep::Log(page) => focus.dispatch_log_page = Some(page),
            CaptureStep::Close => {
                focus.dispatch_log_page = None;
                focus.show_moveset_guide = false;
            }
            CaptureStep::Stage(n) => {
                state_commands.write(GameStateCommand::SelectStageAndPlay(CAMPAIGN_ORDER[n]));
                script.resume_at = now + 0.5;
            }
            CaptureStep::Act(n, act) => {
                state_commands.write(GameStateCommand::SelectStageActAndPlay(CAMPAIGN_ORDER[n], act));
                script.resume_at = now + 0.5;
            }
            CaptureStep::Teleport(to) => {
                for mut body in &mut players {
                    body.position = to;
                    body.velocity = Vec2::ZERO;
                }
            }
            CaptureStep::BesideWell(offset) => {
                let first = wells
                    .iter()
                    .filter(|w| w.temp_lifetime.is_none())
                    .min_by(|a, b| a.center.x.total_cmp(&b.center.x));
                match first {
                    Some(well) => {
                        for mut body in &mut players {
                            body.position = well.center
                                + offset.unwrap_or(Vec2::new(-(well.radius + 40.0), 0.0));
                            body.velocity = Vec2::ZERO;
                        }
                    }
                    None => warn!("capture: no hazard singularity in this stage"),
                }
            }
            CaptureStep::Pause => {
                state_commands.write(GameStateCommand::TogglePause);
            }
            CaptureStep::Quit => {
                exit.write(AppExit::Success);
                return;
            }
        }
    }
}
