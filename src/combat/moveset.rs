//! Moveset v2 for Levy (`docs/moveset-v2.md`): hit-confirm cancels, stale-move decay, the
//! Up-tilt launcher and juggle aerials, grabs and throws, the Breaker Gauge and the
//! BREAKER ART super.
//!
//! Like the rest of `combat`, everything here runs in the deterministic 60 Hz `FixedUpdate`
//! and never touches rendering, so headless tests cover it.

use std::collections::{HashSet, VecDeque};

use bevy::prelude::*;

use super::{
    AttackKind, AttackState, CombatHitEvent, CombatVisualEvent, ComboTracker, DamagePercent,
    Hitstop, Hitstun, Hurtbox, Invulnerable, KnockbackWeight, LastMoveCallout, LaunchTumble, Team,
    compute_smash_knockback, knockback_vector,
};
use crate::physics::{BreakableWall, KinematicBody, MovementState, PlayerIntent, SnowmobileRider};
use crate::player::{Player, PlayerRespawnState};
use crate::state::{
    AspectDiamond, CampaignState, CheckpointRetryEvent, StageRestartEvent, StageSwitchEvent,
};

// -----------------------------------------------------------------------------
// Combo engine
// -----------------------------------------------------------------------------

/// Bosses and other heavyweights: immune to grabs, the launcher and juggle knockback.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SuperArmor;

/// Records which move spawned a melee hitbox, so a confirmed hit can open a cancel window and
/// apply that move's combo role.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeleeMoveTag(pub AttackKind);

/// Cancel window opened by a confirmed melee hit. It only counts down once hitstop ends.
pub const HIT_CONFIRM_WINDOW_SECS: f32 = 0.22;
/// Set launch applied by the Up-tilt launcher (`x` is along the hit direction).
pub const LAUNCHER_LAUNCH: Vec2 = Vec2::new(40.0, 520.0);
pub const LAUNCHER_HITSTUN_SECS: f32 = 0.70;
/// Set "pop" applied by juggle aerials to an enemy already tumbling in the air.
pub const JUGGLE_POP: Vec2 = Vec2::new(60.0, 260.0);
pub const JUGGLE_HITSTUN_SECS: f32 = 0.50;
/// Minimum upward speed Levy keeps after landing a juggle aerial, so air strings stay airborne.
pub const JUGGLE_AIR_STALL_VY: f32 = 120.0;

/// How a confirmed melee hit launches its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboLaunch {
    /// Normal %-scaled Smash knockback.
    Scaled,
    /// Set vertical launch that does not scale with %.
    Launcher,
    /// Small set pop that keeps an airborne enemy in range.
    Juggle,
}

/// Combo role of `kind`. `target_juggled` is true when the target is airborne and already in
/// hitstun. Armored targets always take [`ComboLaunch::Scaled`]; the caller checks that.
pub fn combo_launch_for(kind: AttackKind, target_juggled: bool) -> ComboLaunch {
    match kind {
        AttackKind::UpTilt => ComboLaunch::Launcher,
        AttackKind::NeutralAir | AttackKind::UpAir if target_juggled => ComboLaunch::Juggle,
        _ => ComboLaunch::Scaled,
    }
}

/// Number of recent hits remembered for stale-move decay.
pub const STALE_QUEUE_LEN: usize = 6;
const STALE_HITSTUN_STEP: f32 = 0.12;
const STALE_KB_STEP: f32 = 0.06;

/// Smash-style stale-move queue: repeating a move inside one combo weakens it.
#[derive(Resource, Debug, Clone, Default)]
pub struct StaleMoveQueue {
    moves: VecDeque<AttackKind>,
}

impl StaleMoveQueue {
    /// How many times `kind` appears among the last [`STALE_QUEUE_LEN`] hits.
    pub fn staleness(&self, kind: AttackKind) -> usize {
        self.moves.iter().filter(|k| **k == kind).count()
    }

    pub fn push(&mut self, kind: AttackKind) {
        if self.moves.len() == STALE_QUEUE_LEN {
            self.moves.pop_front();
        }
        self.moves.push_back(kind);
    }

    pub fn clear(&mut self) {
        self.moves.clear();
    }

    pub fn hitstun_mult(staleness: usize) -> f32 {
        (1.0 - STALE_HITSTUN_STEP * staleness as f32).max(0.4)
    }

    pub fn knockback_mult(staleness: usize) -> f32 {
        (1.0 - STALE_KB_STEP * staleness as f32).max(0.6)
    }
}

/// How far ahead [`launch_exits_blast_zone`] projects a launch.
pub const LETHAL_PROJECTION_SECS: f32 = 1.6;

/// Whether a body launched from `pos` at `vel` would leave the blast zone (`zone_min..zone_max`)
/// through the top or a side within [`LETHAL_PROJECTION_SECS`]. It integrates the same tumble
/// gravity and drag as hitstun physics, ignoring terrain, so it is a presentation hint ("this
/// hit is lethal") and never decides a KO. Downward exits are ignored, since floors usually
/// stop them.
pub fn launch_exits_blast_zone(
    pos: Vec2,
    vel: Vec2,
    gravity: f32,
    air_drag: f32,
    zone_min: Vec2,
    zone_max: Vec2,
) -> bool {
    const DT: f32 = 1.0 / 60.0;
    let mut p = pos;
    let mut v = vel;
    let steps = (LETHAL_PROJECTION_SECS / DT) as usize;
    for _ in 0..steps {
        v.y -= gravity * 0.92 * DT;
        let drag = air_drag * 0.35 * DT;
        v.x = if v.x.abs() <= drag {
            0.0
        } else {
            v.x - drag * v.x.signum()
        };
        p += v * DT;
        if p.x < zone_min.x || p.x > zone_max.x || p.y > zone_max.y {
            return true;
        }
        if v.y < 0.0 && p.y < pos.y - 400.0 {
            return false;
        }
    }
    false
}

// -----------------------------------------------------------------------------
// Breaker Gauge
// -----------------------------------------------------------------------------

pub const GAUGE_PER_MELEE_HIT: f32 = 3.5;
pub const GAUGE_PER_OTHER_HIT: f32 = 1.5;
pub const GAUGE_PER_PUMMEL: f32 = 1.0;
pub const GAUGE_PER_KO: f32 = 12.0;

/// Super meter filled by landing hits and KOs; a full gauge powers BREAKER ART.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct BreakerGauge {
    pub value: f32,
}

impl BreakerGauge {
    pub const MAX: f32 = 100.0;

    pub fn add(&mut self, amount: f32) {
        self.value = (self.value + amount).clamp(0.0, Self::MAX);
    }

    pub fn is_full(&self) -> bool {
        self.value >= Self::MAX
    }

    pub fn ratio(&self) -> f32 {
        (self.value / Self::MAX).clamp(0.0, 1.0)
    }
}

// -----------------------------------------------------------------------------
// Grab and throws
// -----------------------------------------------------------------------------

/// Total length of the grab reach.
pub const GRAB_REACH_SECS: f32 = 0.16;
/// The reach can catch from this point on.
pub const GRAB_ACTIVE_FROM_SECS: f32 = 0.03;
/// Lag after a missed grab, a "too heavy" grab or an escape.
pub const GRAB_WHIFF_SECS: f32 = 0.30;
pub const GRAB_REACH_OFFSET: Vec2 = Vec2::new(24.0, 2.0);
pub const GRAB_REACH_RADIUS: f32 = 16.0;
/// Where a held enemy is pinned, relative to Levy (`x` along his facing).
pub const GRAB_HOLD_POINT: Vec2 = Vec2::new(22.0, 2.0);
/// A held direction only throws after this long, so the grab input can't throw by accident.
pub const THROW_HOLD_DELAY_SECS: f32 = 0.10;
pub const PUMMEL_DAMAGE: f32 = 2.5;
pub const PUMMEL_COOLDOWN_SECS: f32 = 0.22;
pub const THROW_RECOVERY_SECS: f32 = 0.28;
/// How long a Frontier Hurl victim stays a projectile that can hit other enemies.
pub const THROWN_BODY_SECS: f32 = 0.70;
pub const THROWN_BODY_IMPACT_DAMAGE: f32 = 8.0;

/// How long Levy can hold an enemy before it breaks free: longer at higher %.
pub fn grab_hold_secs(target_percent: f32) -> f32 {
    (1.2 + target_percent.max(0.0) * 0.01).min(2.5)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThrowKind {
    Forward,
    Back,
    Up,
    Down,
}

impl ThrowKind {
    pub fn attack_kind(self) -> AttackKind {
        match self {
            ThrowKind::Forward => AttackKind::ForwardThrow,
            ThrowKind::Back => AttackKind::BackThrow,
            ThrowKind::Up => AttackKind::UpThrow,
            ThrowKind::Down => AttackKind::DownThrow,
        }
    }

    /// Reads a throw direction from the stick relative to Levy's facing.
    pub fn from_axis(axis: Vec2, facing: f32) -> Option<Self> {
        let forward = axis.x * facing;
        if axis.y > 0.5 && axis.y >= forward.abs() {
            Some(ThrowKind::Up)
        } else if axis.y < -0.5 && -axis.y >= forward.abs() {
            Some(ThrowKind::Down)
        } else if forward > 0.5 {
            Some(ThrowKind::Forward)
        } else if forward < -0.5 {
            Some(ThrowKind::Back)
        } else {
            None
        }
    }
}

enum ThrowLaunch {
    /// %-scaled Smash knockback.
    Scaled {
        base_kb: f32,
        kb_scale: f32,
        angle_deg: f32,
    },
    /// Fixed launch (`x` along the throw direction).
    Set { launch: Vec2, hitstun_secs: f32 },
}

struct ThrowSpec {
    damage: f32,
    launch: ThrowLaunch,
}

fn throw_spec(kind: ThrowKind) -> ThrowSpec {
    match kind {
        ThrowKind::Forward => ThrowSpec {
            damage: 7.0,
            launch: ThrowLaunch::Scaled {
                base_kb: 300.0,
                kb_scale: 2.6,
                angle_deg: 20.0,
            },
        },
        ThrowKind::Back => ThrowSpec {
            damage: 10.0,
            launch: ThrowLaunch::Scaled {
                base_kb: 340.0,
                kb_scale: 3.4,
                angle_deg: 38.0,
            },
        },
        ThrowKind::Up => ThrowSpec {
            damage: 6.0,
            launch: ThrowLaunch::Set {
                launch: Vec2::new(0.0, 560.0),
                hitstun_secs: 0.80,
            },
        },
        ThrowKind::Down => ThrowSpec {
            damage: 6.0,
            launch: ThrowLaunch::Set {
                launch: Vec2::new(30.0, 380.0),
                hitstun_secs: 0.55,
            },
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum GrabPhase {
    #[default]
    Idle,
    Reaching {
        elapsed: f32,
    },
    Holding {
        target: Entity,
        held_secs: f32,
        remaining: f32,
        pummel_cooldown: f32,
    },
    /// Throw animation playing after the enemy has been released.
    Throwing {
        remaining: f32,
    },
    /// Lag after a whiff, a "too heavy" grab or an escape.
    Recovering {
        remaining: f32,
    },
}

/// Levy's grab state machine.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GrabState {
    pub phase: GrabPhase,
}

impl GrabState {
    pub fn is_busy(&self) -> bool {
        self.phase != GrabPhase::Idle
    }

    pub fn held_target(&self) -> Option<Entity> {
        match self.phase {
            GrabPhase::Holding { target, .. } => Some(target),
            _ => None,
        }
    }
}

/// Marks an enemy held in a grab.
#[derive(Component, Debug, Clone, Copy)]
pub struct Grabbed {
    pub by: Entity,
}

/// An enemy flying from a Frontier Hurl; it hits any other enemy it touches.
#[derive(Component, Debug, Clone)]
pub struct ThrownBody {
    pub thrower: Entity,
    pub remaining: f32,
    pub hit: HashSet<Entity>,
}

fn hold_point(body: &KinematicBody) -> Vec2 {
    body.position + Vec2::new(GRAB_HOLD_POINT.x * body.facing, GRAB_HOLD_POINT.y)
}

/// Clears every action input on a busy player so no other system acts on it this tick.
fn suppress_player_actions(intent: &mut PlayerIntent) {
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
}

fn freeze_horizontal(body: &mut KinematicBody) {
    body.ground_speed = 0.0;
    body.velocity.x = 0.0;
}

type GrabPlayerQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut PlayerIntent,
        &'static mut KinematicBody,
        &'static mut GrabState,
        &'static mut AttackState,
        (
            Option<&'static Hitstop>,
            Option<&'static Hitstun>,
            Option<&'static SnowmobileRider>,
            Option<&'static PlayerRespawnState>,
            Option<&'static BreakerArtState>,
        ),
    ),
    With<Player>,
>;

type GrabTargetQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static Hurtbox,
        &'static mut KinematicBody,
        &'static mut DamagePercent,
        Option<&'static Invulnerable>,
        Option<&'static KnockbackWeight>,
        Has<SuperArmor>,
        Has<BreakableWall>,
    ),
    Without<Player>,
>;

/// Grab (Guard + Melee on the ground), pummel, four throws, and escapes.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_player_grab(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut gauge: ResMut<BreakerGauge>,
    mut combo: ResMut<ComboTracker>,
    mut callout: ResMut<LastMoveCallout>,
    mut players: GrabPlayerQuery,
    mut targets: GrabTargetQuery,
    mut hit_events: MessageWriter<CombatHitEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    for (player, mut intent, mut body, mut grab, mut attack, status) in &mut players {
        let (hitstop, hitstun, rider, respawn, art) = status;

        // Getting hit, dying, mounting the snowmobile or starting a super ends any grab.
        let interrupted = hitstun.is_some_and(Hitstun::is_active)
            || respawn.is_some_and(|r| r.active)
            || rider.is_some_and(|r| r.mounted)
            || art.is_some_and(|a| a.active);
        if interrupted {
            if let Some(target) = grab.held_target()
                && let Ok(mut ec) = commands.get_entity(target)
            {
                ec.remove::<Grabbed>();
            }
            grab.phase = GrabPhase::Idle;
            continue;
        }

        if hitstop.is_some_and(Hitstop::is_active) {
            if grab.is_busy() {
                suppress_player_actions(&mut intent);
            }
            continue;
        }

        match grab.phase {
            GrabPhase::Idle => {
                let can_act = attack.cooldown <= 0.0 || attack.hit_confirm_timer > 0.0;
                let wants_grab = intent.guard_held
                    && intent.melee_just_pressed
                    && body.state == MovementState::Grounded
                    && can_act;
                if !wants_grab {
                    continue;
                }
                grab.phase = GrabPhase::Reaching { elapsed: 0.0 };
                attack.active_move = Some(AttackKind::Grab);
                attack.active_timer = GRAB_REACH_SECS;
                attack.hit_confirm_timer = 0.0;
                attack.hit_confirm_move = None;
                attack.jab_combo_step = 0;
                freeze_horizontal(&mut body);
            }
            GrabPhase::Reaching { elapsed } => {
                let elapsed = elapsed + dt;
                freeze_horizontal(&mut body);
                let mut next = GrabPhase::Reaching { elapsed };

                if elapsed >= GRAB_ACTIVE_FROM_SECS {
                    let reach_center = body.position
                        + Vec2::new(GRAB_REACH_OFFSET.x * body.facing, GRAB_REACH_OFFSET.y);
                    let mut best: Option<(f32, Entity, bool)> = None;
                    for (e, team, hurtbox, t_body, _, invuln, _, armored, breakable) in
                        targets.iter()
                    {
                        if *team != Team::Enemy
                            || breakable
                            || invuln.is_some_and(Invulnerable::is_active)
                        {
                            continue;
                        }
                        let hurt_pos = t_body.position + hurtbox.offset;
                        let reach = GRAB_REACH_RADIUS + hurtbox.radius;
                        let d2 = reach_center.distance_squared(hurt_pos);
                        if d2 <= reach * reach && best.is_none_or(|(bd, _, _)| d2 < bd) {
                            best = Some((d2, e, armored));
                        }
                    }

                    match best {
                        Some((_, _, true)) => {
                            callout.trigger("TOO HEAVY!", false);
                            next = GrabPhase::Recovering {
                                remaining: GRAB_WHIFF_SECS,
                            };
                        }
                        Some((_, target, false)) => {
                            let pct = targets.get(target).map_or(0.0, |t| t.4.0);
                            next = GrabPhase::Holding {
                                target,
                                held_secs: 0.0,
                                remaining: grab_hold_secs(pct),
                                pummel_cooldown: 0.0,
                            };
                            commands
                                .entity(target)
                                .insert((Grabbed { by: player }, Hitstun::new(0.3)));
                            callout.trigger("GRABBED!", false);
                            vis_events.write(CombatVisualEvent::ShockwaveRing {
                                pos: reach_center,
                                max_radius: 22.0,
                                color_rgb: [0.45, 4.2, 5.6],
                            });
                        }
                        None if elapsed >= GRAB_REACH_SECS => {
                            next = GrabPhase::Recovering {
                                remaining: GRAB_WHIFF_SECS,
                            };
                        }
                        None => {}
                    }
                }
                grab.phase = next;
                attack.active_move = Some(AttackKind::Grab);
                attack.active_timer = (GRAB_REACH_SECS - elapsed).max(dt);
            }
            GrabPhase::Holding {
                target,
                held_secs,
                remaining,
                pummel_cooldown,
            } => {
                freeze_horizontal(&mut body);
                let Ok((_, _, _, mut t_body, mut pct, _, kb_weight, _, _)) =
                    targets.get_mut(target)
                else {
                    // The held enemy is gone (despawned or KO'd).
                    grab.phase = GrabPhase::Idle;
                    attack.active_move = None;
                    continue;
                };
                let held_secs = held_secs + dt;
                let remaining = remaining - dt;
                let pummel_cooldown = (pummel_cooldown - dt).max(0.0);

                let pin = hold_point(&body);
                t_body.position = pin;
                t_body.velocity = Vec2::ZERO;
                t_body.ground_speed = 0.0;
                commands.entity(target).insert(Hitstun::new(0.3));

                let throw = if held_secs >= THROW_HOLD_DELAY_SECS {
                    ThrowKind::from_axis(intent.move_axis, body.facing)
                } else {
                    None
                };

                if let Some(kind) = throw {
                    let weight = kb_weight.map_or(1.0, |w| w.0);
                    apply_throw(
                        kind,
                        player,
                        &mut body,
                        target,
                        &mut t_body,
                        &mut pct,
                        weight,
                        &mut commands,
                        &mut hit_events,
                        &mut vis_events,
                    );
                    combo.register_hit(throw_spec(kind).damage);
                    gauge.add(GAUGE_PER_MELEE_HIT);
                    callout.trigger(kind.attack_kind().display_name(), true);
                    grab.phase = GrabPhase::Throwing {
                        remaining: THROW_RECOVERY_SECS,
                    };
                    attack.active_move = Some(kind.attack_kind());
                    attack.active_timer = THROW_RECOVERY_SECS;
                } else if intent.melee_just_pressed && pummel_cooldown <= 0.0 {
                    pct.0 += PUMMEL_DAMAGE;
                    combo.register_hit(PUMMEL_DAMAGE);
                    gauge.add(GAUGE_PER_PUMMEL);
                    commands.entity(target).insert(Hitstop::from_frames(3));
                    commands.entity(player).insert(Hitstop::from_frames(3));
                    hit_events.write(CombatHitEvent {
                        attacker: player,
                        target,
                        hit_pos: pin,
                        damage: PUMMEL_DAMAGE,
                        target_percent_after: pct.0,
                        knockback_mag: 0.0,
                        knockback_vec: Vec2::ZERO,
                        hitstop_frames: 3,
                        is_charged: false,
                    });
                    grab.phase = GrabPhase::Holding {
                        target,
                        held_secs,
                        remaining,
                        pummel_cooldown: PUMMEL_COOLDOWN_SECS,
                    };
                    attack.active_move = Some(AttackKind::Pummel);
                    attack.active_timer = PUMMEL_COOLDOWN_SECS;
                } else if remaining <= 0.0 {
                    // The enemy breaks free: both get pushed apart.
                    let dir = body.facing;
                    t_body.velocity = Vec2::new(dir * 180.0, 120.0);
                    t_body.ground_speed = t_body.velocity.x;
                    t_body.state = MovementState::Airborne;
                    t_body.position.y += 2.0;
                    body.ground_speed = -dir * 140.0;
                    body.velocity.x = body.ground_speed;
                    commands.entity(target).remove::<Grabbed>();
                    callout.trigger("BROKE FREE!", false);
                    grab.phase = GrabPhase::Recovering {
                        remaining: GRAB_WHIFF_SECS,
                    };
                    attack.active_move = None;
                } else {
                    grab.phase = GrabPhase::Holding {
                        target,
                        held_secs,
                        remaining,
                        pummel_cooldown,
                    };
                    if attack.active_move != Some(AttackKind::Pummel) || attack.active_timer <= dt {
                        attack.active_move = Some(AttackKind::GrabHold);
                        attack.active_timer = 0.1;
                    }
                }
            }
            GrabPhase::Throwing { remaining } => {
                let remaining = remaining - dt;
                grab.phase = if remaining <= 0.0 {
                    GrabPhase::Idle
                } else {
                    GrabPhase::Throwing { remaining }
                };
            }
            GrabPhase::Recovering { remaining } => {
                let remaining = remaining - dt;
                freeze_horizontal(&mut body);
                grab.phase = if remaining <= 0.0 {
                    GrabPhase::Idle
                } else {
                    GrabPhase::Recovering { remaining }
                };
            }
        }

        if grab.is_busy() {
            suppress_player_actions(&mut intent);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_throw(
    kind: ThrowKind,
    thrower: Entity,
    thrower_body: &mut KinematicBody,
    target: Entity,
    target_body: &mut KinematicBody,
    percent: &mut DamagePercent,
    weight: f32,
    commands: &mut Commands,
    hit_events: &mut MessageWriter<CombatHitEvent>,
    vis_events: &mut MessageWriter<CombatVisualEvent>,
) {
    let spec = throw_spec(kind);
    if kind == ThrowKind::Back {
        // Cavalry Suplex: Levy turns around and slams the enemy down behind him.
        thrower_body.facing = -thrower_body.facing;
        target_body.position = hold_point(thrower_body);
    }
    let dir = thrower_body.facing;
    percent.0 += spec.damage;

    let (kb_vec, hitstun_secs) = match spec.launch {
        ThrowLaunch::Scaled {
            base_kb,
            kb_scale,
            angle_deg,
        } => {
            let kb = compute_smash_knockback(base_kb, percent.0, kb_scale, 0.0, 0.0) * weight;
            (
                knockback_vector(kb, angle_deg, dir),
                (0.14 + kb / 1180.0).clamp(0.14, 0.96),
            )
        }
        ThrowLaunch::Set {
            launch,
            hitstun_secs,
        } => (Vec2::new(launch.x * dir, launch.y), hitstun_secs),
    };

    target_body.velocity = kb_vec;
    target_body.ground_speed = kb_vec.x;
    target_body.position.y += 3.0;
    target_body.state = MovementState::Airborne;
    target_body.on_one_way = false;
    target_body.coyote_timer = 0.0;
    target_body.ground_normal = Vec2::Y;
    target_body.visual_angle = 0.0;

    let kb_mag = kb_vec.length();
    let hitstop_frames = super::compute_hitstop_frames(kb_mag).clamp(4, 7);
    let mut ec = commands.entity(target);
    ec.remove::<Grabbed>().insert((
        Hitstun::new(hitstun_secs),
        Hitstop::from_frames(hitstop_frames),
    ));
    match kind {
        ThrowKind::Forward => {
            ec.insert((
                ThrownBody {
                    thrower,
                    remaining: THROWN_BODY_SECS,
                    hit: HashSet::new(),
                },
                LaunchTumble {
                    spin_speed: -dir * 16.0,
                    angle: 0.0,
                },
            ));
        }
        ThrowKind::Back => {
            ec.insert(LaunchTumble {
                spin_speed: -dir * 18.0,
                angle: 0.0,
            });
        }
        ThrowKind::Up | ThrowKind::Down => {}
    }
    commands
        .entity(thrower)
        .insert(Hitstop::from_frames(hitstop_frames));

    let hit_pos = target_body.position;
    hit_events.write(CombatHitEvent {
        attacker: thrower,
        target,
        hit_pos,
        damage: spec.damage,
        target_percent_after: percent.0,
        knockback_mag: kb_mag,
        knockback_vec: kb_vec,
        hitstop_frames,
        is_charged: false,
    });
    match kind {
        ThrowKind::Down => {
            vis_events.write(CombatVisualEvent::GroundSlam { pos: hit_pos });
        }
        _ => {
            vis_events.write(CombatVisualEvent::SlashArc {
                pos: hit_pos,
                facing: dir,
                angle_rad: if kind == ThrowKind::Up {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.2
                },
                radius: 30.0,
                heavy: true,
                color_rgb: [0.45, 4.2, 5.6],
            });
        }
    }
}

/// Keeps grabbed enemies pinned after physics, and frees any enemy whose grabber let go.
pub(super) fn pin_grabbed_targets(
    mut commands: Commands,
    grabbers: Query<(&KinematicBody, &GrabState), With<Player>>,
    mut grabbed: Query<(Entity, &Grabbed, &mut KinematicBody), Without<Player>>,
) {
    for (entity, held, mut body) in &mut grabbed {
        match grabbers.get(held.by) {
            Ok((g_body, grab)) if grab.held_target() == Some(entity) => {
                body.position = hold_point(g_body);
                body.velocity = Vec2::ZERO;
                body.ground_speed = 0.0;
            }
            _ => {
                commands.entity(entity).remove::<Grabbed>();
            }
        }
    }
}

/// Frontier Hurl victims fly as projectiles and hit any other enemy they touch.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn advance_thrown_bodies(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    mut gauge: ResMut<BreakerGauge>,
    mut combo: ResMut<ComboTracker>,
    mut callout: ResMut<LastMoveCallout>,
    mut thrown: Query<(Entity, &mut ThrownBody)>,
    mut bodies: Query<
        (
            Entity,
            &Team,
            &Hurtbox,
            &mut KinematicBody,
            &mut DamagePercent,
            Option<&Invulnerable>,
            Option<&KnockbackWeight>,
            Has<BreakableWall>,
        ),
        Without<Player>,
    >,
    mut hit_events: MessageWriter<CombatHitEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    for (thrown_e, mut thrown_body) in &mut thrown {
        thrown_body.remaining -= dt;
        if thrown_body.remaining <= 0.0 {
            commands.entity(thrown_e).remove::<ThrownBody>();
            continue;
        }
        let Ok((_, _, t_hurt, t_body, _, _, _, _)) = bodies.get(thrown_e) else {
            continue;
        };
        let t_pos = t_body.position + t_hurt.offset;
        let t_radius = t_hurt.radius;
        let t_vel = t_body.velocity;

        let mut victims: Vec<(Entity, Vec2)> = Vec::new();
        for (e, team, hurt, body, _, invuln, _, breakable) in bodies.iter() {
            if e == thrown_e
                || *team != Team::Enemy
                || breakable
                || thrown_body.hit.contains(&e)
                || invuln.is_some_and(Invulnerable::is_active)
            {
                continue;
            }
            let pos = body.position + hurt.offset;
            let r = t_radius + hurt.radius;
            if pos.distance_squared(t_pos) <= r * r {
                victims.push((e, pos));
            }
        }

        for (victim, victim_pos) in victims {
            thrown_body.hit.insert(victim);
            let Ok((_, _, _, mut v_body, mut v_pct, _, kb_weight, _)) = bodies.get_mut(victim)
            else {
                continue;
            };
            v_pct.0 += THROWN_BODY_IMPACT_DAMAGE;
            let dir = if t_vel.x.abs() > 1.0 {
                t_vel.x.signum()
            } else if victim_pos.x >= t_pos.x {
                1.0
            } else {
                -1.0
            };
            let kb = compute_smash_knockback(260.0, v_pct.0, 2.4, 0.0, 0.0)
                * kb_weight.map_or(1.0, |w| w.0);
            let kb_vec = knockback_vector(kb, 35.0, dir);
            v_body.velocity = kb_vec;
            v_body.ground_speed = kb_vec.x;
            v_body.position.y += 3.0;
            v_body.state = MovementState::Airborne;
            v_body.on_one_way = false;
            v_body.coyote_timer = 0.0;
            let pct_after = v_pct.0;
            commands.entity(victim).insert((
                Hitstun::new((0.14 + kb / 1180.0).clamp(0.14, 0.9)),
                Hitstop::from_frames(5),
            ));
            commands.entity(thrown_e).insert(Hitstop::from_frames(5));
            combo.register_hit(THROWN_BODY_IMPACT_DAMAGE);
            gauge.add(GAUGE_PER_MELEE_HIT);
            callout.trigger("CHAIN REACTION!", true);
            let hit_pos = victim_pos.lerp(t_pos, 0.5);
            hit_events.write(CombatHitEvent {
                attacker: thrown_body.thrower,
                target: victim,
                hit_pos,
                damage: THROWN_BODY_IMPACT_DAMAGE,
                target_percent_after: pct_after,
                knockback_mag: kb,
                knockback_vec: kb_vec,
                hitstop_frames: 5,
                is_charged: false,
            });
            vis_events.write(CombatVisualEvent::ShockwaveRing {
                pos: hit_pos,
                max_radius: 46.0,
                color_rgb: [5.0, 2.8, 0.4],
            });
        }
    }
}

// -----------------------------------------------------------------------------
// BREAKER ART (super)
// -----------------------------------------------------------------------------

pub const BREAKER_ART_RANGE: f32 = 320.0;
pub const BREAKER_ART_MAX_TARGETS: usize = 5;
/// Draw stance before the first strike.
pub const BREAKER_ART_DRAW_SECS: f32 = 0.30;
/// Time spent on each target (3 strikes).
pub const BREAKER_ART_VISIT_SECS: f32 = 0.16;
pub const BREAKER_ART_STRIKES_PER_TARGET: usize = 3;
pub const BREAKER_ART_STRIKE_DAMAGE: f32 = 4.0;
pub const BREAKER_ART_FINAL_DAMAGE: f32 = 10.0;
pub const BREAKER_ART_FINAL_BASE_KB: f32 = 520.0;
pub const BREAKER_ART_FINAL_KB_SCALE: f32 = 3.8;
pub const BREAKER_ART_FINAL_ANGLE_DEG: f32 = 48.0;
/// Pause between the last strike and the final launch.
pub const BREAKER_ART_FINAL_DELAY_SECS: f32 = 0.06;
/// Hold after the final launch before Levy can act again.
pub const BREAKER_ART_OUTRO_SECS: f32 = 0.30;

/// The super's name for each Diamond (the color comes from [`AspectDiamond::vfx_rgb`]).
pub fn breaker_art_name(aspect: AspectDiamond) -> &'static str {
    match aspect {
        AspectDiamond::Rift => "RIFT REQUIEM",
        AspectDiamond::Forge => "FORGE CATACLYSM",
        AspectDiamond::Stasis => "ABSOLUTE ZERO",
        AspectDiamond::Volt => "THUNDERCLAP",
        AspectDiamond::Core => "EVENT HORIZON",
    }
}

/// Live state of a BREAKER ART sequence on the player.
#[derive(Component, Debug, Clone, Default)]
pub struct BreakerArtState {
    pub active: bool,
    pub elapsed: f32,
    /// Where Levy's physics body stays for the whole sequence.
    pub origin: Vec2,
    pub targets: Vec<Entity>,
    pub strikes_done: usize,
    pub final_done: bool,
    pub aspect: AspectDiamond,
    /// Where the renderer draws Levy this tick; he blinks from target to target.
    pub visual_pos: Vec2,
}

impl BreakerArtState {
    pub fn strike_time(strike: usize) -> f32 {
        let visit = strike / BREAKER_ART_STRIKES_PER_TARGET;
        let within = strike % BREAKER_ART_STRIKES_PER_TARGET;
        BREAKER_ART_DRAW_SECS
            + visit as f32 * BREAKER_ART_VISIT_SECS
            + within as f32 * (BREAKER_ART_VISIT_SECS / BREAKER_ART_STRIKES_PER_TARGET as f32)
    }

    pub fn final_time(target_count: usize) -> f32 {
        BREAKER_ART_DRAW_SECS
            + target_count as f32 * BREAKER_ART_VISIT_SECS
            + BREAKER_ART_FINAL_DELAY_SECS
    }

    pub fn end_time(target_count: usize) -> f32 {
        Self::final_time(target_count) + BREAKER_ART_OUTRO_SECS
    }
}

type ArtPlayerQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut PlayerIntent,
        &'static mut KinematicBody,
        &'static mut BreakerArtState,
        &'static mut AttackState,
        (
            Option<&'static GrabState>,
            Option<&'static Hitstun>,
            Option<&'static SnowmobileRider>,
            Option<&'static PlayerRespawnState>,
        ),
    ),
    With<Player>,
>;

type ArtTargetQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Team,
        &'static mut KinematicBody,
        &'static mut DamagePercent,
        Option<&'static KnockbackWeight>,
        Option<&'static Invulnerable>,
        Has<SuperArmor>,
        Has<BreakableWall>,
    ),
    Without<Player>,
>;

/// BREAKER ART: Guard + Special with a full gauge.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_breaker_art(
    mut commands: Commands,
    fixed_time: Res<Time<Fixed>>,
    campaign: Res<CampaignState>,
    mut gauge: ResMut<BreakerGauge>,
    mut combo: ResMut<ComboTracker>,
    mut callout: ResMut<LastMoveCallout>,
    mut players: ArtPlayerQuery,
    mut targets: ArtTargetQuery,
    mut hit_events: MessageWriter<CombatHitEvent>,
    mut vis_events: MessageWriter<CombatVisualEvent>,
) {
    let dt = fixed_time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    for (player, mut intent, mut body, mut art, mut attack, status) in &mut players {
        let (grab, hitstun, rider, respawn) = status;

        if !art.active {
            let wants = intent.guard_held && intent.special_just_pressed && gauge.is_full();
            let blocked = grab.is_some_and(GrabState::is_busy)
                || hitstun.is_some_and(Hitstun::is_active)
                || rider.is_some_and(|r| r.mounted)
                || respawn.is_some_and(|r| r.active);
            if !wants || blocked {
                continue;
            }

            let origin = body.position;
            let mut in_range: Vec<(f32, Entity)> = targets
                .iter()
                .filter_map(|(e, team, t_body, _, _, invuln, _, breakable)| {
                    if *team != Team::Enemy
                        || breakable
                        || invuln.is_some_and(Invulnerable::is_active)
                    {
                        return None;
                    }
                    let d2 = t_body.position.distance_squared(origin);
                    (d2 <= BREAKER_ART_RANGE * BREAKER_ART_RANGE).then_some((d2, e))
                })
                .collect();
            if in_range.is_empty() {
                callout.trigger("NO TARGET IN RANGE", false);
                suppress_player_actions(&mut intent);
                continue;
            }
            in_range.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            in_range.truncate(BREAKER_ART_MAX_TARGETS);

            gauge.value = 0.0;
            let aspect = campaign.active_diamond;
            *art = BreakerArtState {
                active: true,
                elapsed: 0.0,
                origin,
                targets: in_range.into_iter().map(|(_, e)| e).collect(),
                strikes_done: 0,
                final_done: false,
                aspect,
                visual_pos: origin,
            };
            let end = BreakerArtState::end_time(art.targets.len());
            body.velocity = Vec2::ZERO;
            body.ground_speed = 0.0;
            body.levitating = true;
            commands.entity(player).insert(Invulnerable::new(end + 0.3));
            attack.active_move = Some(AttackKind::BreakerArt);
            attack.active_timer = end;
            attack.cooldown = end;
            attack.hit_confirm_timer = 0.0;
            attack.hit_confirm_move = None;
            callout.trigger(format!("BREAKER ART: {}!", breaker_art_name(aspect)), true);
            vis_events.write(CombatVisualEvent::BreakerArtStart {
                pos: origin,
                color_rgb: aspect.vfx_rgb(),
            });
            suppress_player_actions(&mut intent);
            continue;
        }

        // A death or respawn during the super cancels it cleanly.
        if respawn.is_some_and(|r| r.active) {
            end_breaker_art(&mut art, &mut body, &mut attack);
            continue;
        }

        art.elapsed += dt;
        body.position = art.origin;
        body.velocity = Vec2::ZERO;
        body.ground_speed = 0.0;
        body.levitating = true;
        suppress_player_actions(&mut intent);

        let color_rgb = art.aspect.vfx_rgb();
        let target_count = art.targets.len();

        // Freeze every target in hitstop until the final launch (hitstop pauses their physics
        // and AI, so airborne targets don't sink under gravity).
        if !art.final_done {
            for &target in &art.targets {
                if let Ok((_, _, mut t_body, _, _, _, _, _)) = targets.get_mut(target) {
                    t_body.velocity = Vec2::ZERO;
                    t_body.ground_speed = 0.0;
                    commands
                        .entity(target)
                        .insert((Hitstun::new(0.3), Hitstop::from_frames(2)));
                }
            }
        }

        let total_strikes = target_count * BREAKER_ART_STRIKES_PER_TARGET;
        while art.strikes_done < total_strikes
            && art.elapsed >= BreakerArtState::strike_time(art.strikes_done)
        {
            let target = art.targets[art.strikes_done / BREAKER_ART_STRIKES_PER_TARGET];
            art.strikes_done += 1;
            let Ok((_, _, t_body, mut pct, _, _, _, _)) = targets.get_mut(target) else {
                continue;
            };
            pct.0 += BREAKER_ART_STRIKE_DAMAGE;
            let side = if t_body.position.x >= art.origin.x {
                1.0
            } else {
                -1.0
            };
            let from = art.visual_pos;
            let to = t_body.position + Vec2::new(-side * 26.0, 0.0);
            art.visual_pos = to;
            body.facing = side;
            combo.register_hit(BREAKER_ART_STRIKE_DAMAGE);
            hit_events.write(CombatHitEvent {
                attacker: player,
                target,
                hit_pos: t_body.position,
                damage: BREAKER_ART_STRIKE_DAMAGE,
                target_percent_after: pct.0,
                knockback_mag: 0.0,
                knockback_vec: Vec2::ZERO,
                hitstop_frames: 2,
                is_charged: false,
            });
            vis_events.write(CombatVisualEvent::BreakerArtStrike {
                from,
                to: t_body.position,
                color_rgb,
            });
        }

        if !art.final_done && art.elapsed >= BreakerArtState::final_time(target_count) {
            art.final_done = true;
            art.visual_pos = art.origin;
            for &target in &art.targets {
                let Ok((_, _, mut t_body, mut pct, kb_weight, _, armored, _)) =
                    targets.get_mut(target)
                else {
                    continue;
                };
                pct.0 += BREAKER_ART_FINAL_DAMAGE;
                let dir = if t_body.position.x >= art.origin.x {
                    1.0
                } else {
                    -1.0
                };
                let (kb_mag, kb_vec) = if armored {
                    (0.0, Vec2::ZERO)
                } else {
                    let kb = compute_smash_knockback(
                        BREAKER_ART_FINAL_BASE_KB,
                        pct.0,
                        BREAKER_ART_FINAL_KB_SCALE,
                        0.0,
                        0.0,
                    ) * kb_weight.map_or(1.0, |w| w.0);
                    (kb, knockback_vector(kb, BREAKER_ART_FINAL_ANGLE_DEG, dir))
                };
                if !armored {
                    t_body.velocity = kb_vec;
                    t_body.ground_speed = kb_vec.x;
                    t_body.position.y += 3.0;
                    t_body.state = MovementState::Airborne;
                    t_body.on_one_way = false;
                    t_body.coyote_timer = 0.0;
                    commands.entity(target).insert((
                        Hitstun::new((0.14 + kb_mag / 1180.0).clamp(0.3, 0.96)),
                        Hitstop::from_frames(8),
                        LaunchTumble {
                            spin_speed: -dir * 20.0,
                            angle: 0.0,
                        },
                    ));
                }
                combo.register_hit(BREAKER_ART_FINAL_DAMAGE);
                hit_events.write(CombatHitEvent {
                    attacker: player,
                    target,
                    hit_pos: t_body.position,
                    damage: BREAKER_ART_FINAL_DAMAGE,
                    target_percent_after: pct.0,
                    knockback_mag: kb_mag,
                    knockback_vec: kb_vec,
                    hitstop_frames: 8,
                    is_charged: true,
                });
                vis_events.write(CombatVisualEvent::KillSpark {
                    pos: t_body.position,
                    knockback_dir: kb_vec.normalize_or(Vec2::new(dir, 1.0).normalize()),
                });
            }
            vis_events.write(CombatVisualEvent::BreakerArtFinish {
                pos: art.origin,
                color_rgb,
            });
        }

        if art.elapsed >= BreakerArtState::end_time(target_count) {
            end_breaker_art(&mut art, &mut body, &mut attack);
        }
    }
}

fn end_breaker_art(art: &mut BreakerArtState, body: &mut KinematicBody, attack: &mut AttackState) {
    let origin = art.origin;
    *art = BreakerArtState {
        visual_pos: origin,
        ..default()
    };
    body.levitating = false;
    if attack.active_move == Some(AttackKind::BreakerArt) {
        attack.active_move = None;
        attack.active_timer = 0.0;
    }
    attack.cooldown = 0.0;
}

/// Clears grabs, thrown bodies, supers, the gauge and the stale queue when a stage restarts or
/// switches, and clears grabs and supers on a checkpoint retry.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn reset_moveset_on_stage_events(
    mut commands: Commands,
    mut restarts: MessageReader<StageRestartEvent>,
    mut switches: MessageReader<StageSwitchEvent>,
    mut retries: MessageReader<CheckpointRetryEvent>,
    mut gauge: ResMut<BreakerGauge>,
    mut stale: ResMut<StaleMoveQueue>,
    mut players: Query<(&mut GrabState, &mut BreakerArtState, &mut KinematicBody), With<Player>>,
    held: Query<Entity, Or<(With<Grabbed>, With<ThrownBody>)>>,
) {
    let full_reset = restarts.read().count() + switches.read().count() > 0;
    let retried = retries.read().count() > 0;
    if !full_reset && !retried {
        return;
    }
    if full_reset {
        *gauge = BreakerGauge::default();
        stale.clear();
    }
    for (mut grab, mut art, mut body) in &mut players {
        grab.phase = GrabPhase::Idle;
        if art.active {
            body.levitating = false;
        }
        *art = BreakerArtState::default();
    }
    for e in &held {
        commands.entity(e).remove::<(Grabbed, ThrownBody)>();
    }
}
