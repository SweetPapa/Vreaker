//! Presentation for moveset v2 (`docs/moveset-v2.md`): BREAKER ART strike streaks and finisher
//! burst, the screen dim while the super plays, Levy blinking between targets, and a short
//! slow-motion on the finisher.
//!
//! Gameplay never depends on anything here: the slow-motion scales `Time<Virtual>`, which only
//! changes how many fixed ticks run per real second, never what a tick does.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use super::{
    CameraShake, HitSpark, SharedVfxQuadMesh, SlashArcSeg, TransientShaderVfx, VfxEnergyMaterial,
    VfxEnergyUniform, WORLD_RENDER_LAYER, vfx_mode,
};
use crate::combat::moveset::launch_exits_blast_zone;
use crate::combat::{BreakerArtState, CombatHitEvent, CombatVisualEvent, SuperArmor, Team};
use crate::enemies::BlastZone;
use crate::physics::{KinematicBody, PhysicsConfig};
use crate::player::{Player, PlayerFeetPivot};
use crate::state::AppState;

/// Speed of virtual time during an impact slow-motion.
const SLOW_MO_SPEED: f32 = 0.35;
/// Real-time length of the BREAKER ART finisher slow-motion.
const FINISHER_SLOW_MO_SECS: f32 = 0.30;
/// Darkness of the screen dim while BREAKER ART plays.
const ART_DIM_ALPHA: f32 = 0.55;
/// Real-time length of the slow-motion on a lethal hit.
const LETHAL_SLOW_MO_SECS: f32 = 0.25;
/// Real-time length of the white-red impact frame on a lethal hit.
const LETHAL_FLASH_SECS: f32 = 0.07;

/// Remaining real-time seconds of impact slow-motion and of the lethal-hit flash.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ImpactSlowMo {
    pub remaining_real_secs: f32,
    pub flash_real_secs: f32,
}

/// Full-canvas dark overlay shown while BREAKER ART plays (child of the world camera).
#[derive(Component, Debug, Default)]
pub struct BreakerArtDimOverlay;

/// Full-canvas white-red impact frame shown on a lethal hit (child of the world camera).
#[derive(Component, Debug, Default)]
pub struct LethalImpactFlashOverlay;

/// Spawns the dim overlay and the lethal-hit flash as children of the pixel world camera.
pub fn spawn_breaker_art_dim_overlay(cam: &mut ChildSpawnerCommands) {
    cam.spawn((
        Name::new("LethalImpactFlashOverlay"),
        LethalImpactFlashOverlay,
        Sprite {
            color: Color::srgba(1.0, 0.82, 0.78, 0.0),
            custom_size: Some(Vec2::new(
                (super::VIRTUAL_WIDTH + 64) as f32,
                (super::VIRTUAL_HEIGHT + 64) as f32,
            )),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 11.9),
        RenderLayers::layer(WORLD_RENDER_LAYER),
    ));
    cam.spawn((
        Name::new("BreakerArtDimOverlay"),
        BreakerArtDimOverlay,
        Sprite {
            color: Color::srgba(0.02, 0.02, 0.05, 0.0),
            custom_size: Some(Vec2::new(
                (super::VIRTUAL_WIDTH + 64) as f32,
                (super::VIRTUAL_HEIGHT + 64) as f32,
            )),
            ..default()
        },
        // Behind the era-shift flash (z 12.0), in front of the world.
        Transform::from_xyz(0.0, 0.0, 11.8),
        RenderLayers::layer(WORLD_RENDER_LAYER),
    ));
}

/// Scales virtual time down while an impact slow-motion is running, then restores it, and
/// fades the lethal-hit flash.
pub fn drive_impact_slow_mo(
    real: Res<Time<Real>>,
    mut virt: ResMut<Time<Virtual>>,
    mut slow_mo: ResMut<ImpactSlowMo>,
    mut flashes: Query<&mut Sprite, With<LethalImpactFlashOverlay>>,
) {
    slow_mo.flash_real_secs = (slow_mo.flash_real_secs - real.delta_secs()).max(0.0);
    let flash_alpha = 0.55 * (slow_mo.flash_real_secs / LETHAL_FLASH_SECS).clamp(0.0, 1.0);
    for mut sprite in &mut flashes {
        sprite.color.set_alpha(flash_alpha);
    }

    if slow_mo.remaining_real_secs > 0.0 {
        slow_mo.remaining_real_secs = (slow_mo.remaining_real_secs - real.delta_secs()).max(0.0);
        let target = if slow_mo.remaining_real_secs > 0.0 {
            SLOW_MO_SPEED
        } else {
            1.0
        };
        if (virt.relative_speed() - target).abs() > f32::EPSILON {
            virt.set_relative_speed(target);
        }
    } else if (virt.relative_speed() - 1.0).abs() > f32::EPSILON {
        virt.set_relative_speed(1.0);
    }
}

/// Fades the dim overlay in while BREAKER ART is active, and draws Levy at the target he is
/// slashing (his physics body stays put for the whole sequence).
#[allow(clippy::type_complexity)]
pub fn update_breaker_art_presentation(
    time: Res<Time>,
    state: Res<State<AppState>>,
    players: Query<(&KinematicBody, Option<&BreakerArtState>), With<Player>>,
    mut pivots: Query<&mut Transform, With<PlayerFeetPivot>>,
    mut overlays: Query<&mut Sprite, With<BreakerArtDimOverlay>>,
) {
    // The pivot's base height is only rewritten while unpaused, so don't offset it while paused.
    if *state.get() == AppState::Paused {
        return;
    }
    let Ok((body, art)) = players.single() else {
        return;
    };
    let active_art = art.filter(|a| a.active);

    let offset = active_art.map_or(Vec2::ZERO, |a| a.visual_pos - body.position);
    for mut pivot in &mut pivots {
        pivot.translation.x = offset.x;
        if active_art.is_some() {
            pivot.translation.y += offset.y;
        }
    }

    let target_alpha = if active_art.is_some() {
        ART_DIM_ALPHA
    } else {
        0.0
    };
    let blend = (time.delta_secs() * 14.0).clamp(0.0, 1.0);
    for mut sprite in &mut overlays {
        let alpha = sprite.color.alpha();
        sprite
            .color
            .set_alpha(alpha + (target_alpha - alpha) * blend);
    }
}

/// Spawns the BREAKER ART visuals and starts the finisher slow-motion.
pub fn handle_moveset_visual_events(
    mut commands: Commands,
    shared_quad: Res<SharedVfxQuadMesh>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    mut vis_events: MessageReader<CombatVisualEvent>,
    mut shake: ResMut<CameraShake>,
    mut slow_mo: ResMut<ImpactSlowMo>,
) {
    let layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for ev in vis_events.read() {
        match *ev {
            CombatVisualEvent::BreakerArtStart { pos, color_rgb } => {
                shake.add_impulse(0.45, Vec2::Y);
                spawn_energy_ring(
                    &mut commands,
                    &shared_quad,
                    &mut vfx_materials,
                    pos,
                    96.0,
                    color_rgb,
                    &layer,
                );
                spawn_energy_ring(
                    &mut commands,
                    &shared_quad,
                    &mut vfx_materials,
                    pos,
                    54.0,
                    [6.0, 6.0, 6.0],
                    &layer,
                );
            }
            CombatVisualEvent::BreakerArtStrike {
                from,
                to,
                color_rgb,
            } => {
                shake.add_impulse(0.22, (to - from).normalize_or(Vec2::X));
                spawn_blink_streak(&mut commands, from, to, color_rgb, &layer);
                spawn_cross_slash(&mut commands, to, color_rgb, &layer);
            }
            CombatVisualEvent::BreakerArtFinish { pos, color_rgb } => {
                shake.add_impulse(1.25, Vec2::Y);
                slow_mo.remaining_real_secs = FINISHER_SLOW_MO_SECS;
                spawn_energy_ring(
                    &mut commands,
                    &shared_quad,
                    &mut vfx_materials,
                    pos,
                    140.0,
                    color_rgb,
                    &layer,
                );
                spawn_energy_ring(
                    &mut commands,
                    &shared_quad,
                    &mut vfx_materials,
                    pos,
                    80.0,
                    [6.4, 6.0, 5.0],
                    &layer,
                );
                spawn_radial_sparks(&mut commands, pos, color_rgb, &layer);
            }
            _ => {}
        }
    }
}

/// A player hit whose launch will carry an enemy out of the blast zone gets a Smash-style KO
/// moment: slow-motion, a hard shake and a white-red impact frame (`docs/moveset-v2.md` §4).
#[allow(clippy::type_complexity)]
pub fn trigger_lethal_hit_ko_moment(
    mut hit_events: MessageReader<CombatHitEvent>,
    teams: Query<(&Team, Has<SuperArmor>)>,
    bodies: Query<&KinematicBody>,
    zones: Query<&BlastZone>,
    config: Res<PhysicsConfig>,
    mut slow_mo: ResMut<ImpactSlowMo>,
    mut shake: ResMut<CameraShake>,
) {
    for ev in hit_events.read() {
        if ev.knockback_mag <= 0.0 || slow_mo.remaining_real_secs > 0.0 {
            continue;
        }
        let attacker_is_player = teams
            .get(ev.attacker)
            .is_ok_and(|(t, _)| *t == Team::Player);
        let target_is_launchable_enemy = teams
            .get(ev.target)
            .is_ok_and(|(t, armored)| *t == Team::Enemy && !armored);
        if !attacker_is_player || !target_is_launchable_enemy {
            continue;
        }
        let Ok(target_body) = bodies.get(ev.target) else {
            continue;
        };
        let lethal = zones.iter().any(|zone| {
            zone.contains(target_body.position)
                && launch_exits_blast_zone(
                    target_body.position,
                    ev.knockback_vec,
                    config.gravity,
                    config.air_drag,
                    zone.min,
                    zone.max,
                )
        });
        if lethal {
            slow_mo.remaining_real_secs = LETHAL_SLOW_MO_SECS;
            slow_mo.flash_real_secs = LETHAL_FLASH_SECS;
            shake.add_impulse(1.1, ev.knockback_vec.normalize_or(Vec2::Y));
        }
    }
}

fn hdr(rgb: [f32; 3]) -> Color {
    Color::linear_rgb(rgb[0], rgb[1], rgb[2])
}

fn spawn_energy_ring(
    commands: &mut Commands,
    shared_quad: &SharedVfxQuadMesh,
    vfx_materials: &mut Assets<VfxEnergyMaterial>,
    center: Vec2,
    max_radius: f32,
    rgb: [f32; 3],
    layer: &RenderLayers,
) {
    let diam = (max_radius * 2.15).max(28.0);
    let material = vfx_materials.add(VfxEnergyMaterial {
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
            lifetime: 0.32,
            max_lifetime: 0.32,
            start_scale: Vec2::splat(diam * 0.5),
            end_scale: Vec2::splat(diam),
            base_intensity: 1.35,
        },
        Mesh2d(shared_quad.0.clone()),
        MeshMaterial2d(material),
        Transform::from_xyz(center.x, center.y, 9.0).with_scale(Vec3::new(
            diam * 0.5,
            diam * 0.5,
            1.0,
        )),
        layer.clone(),
    ));
}

/// A bright afterimage streak along the blink from `from` to `to`.
fn spawn_blink_streak(
    commands: &mut Commands,
    from: Vec2,
    to: Vec2,
    rgb: [f32; 3],
    layer: &RenderLayers,
) {
    let delta = to - from;
    let len = delta.length();
    if len < 2.0 {
        return;
    }
    let angle = delta.y.atan2(delta.x);
    let mid = from + delta * 0.5;
    commands.spawn((
        SlashArcSeg {
            velocity: Vec2::ZERO,
            base_len: len,
            lifetime: 0.16,
            max_lifetime: 0.16,
        },
        Sprite {
            color: hdr(rgb),
            custom_size: Some(Vec2::new(len, 3.0)),
            ..default()
        },
        Transform::from_xyz(mid.x, mid.y, 9.1).with_rotation(Quat::from_rotation_z(angle)),
        layer.clone(),
    ));
}

/// Two crossing slash lines on the struck target.
fn spawn_cross_slash(commands: &mut Commands, pos: Vec2, rgb: [f32; 3], layer: &RenderLayers) {
    for (i, angle) in [0.75_f32, -0.75].into_iter().enumerate() {
        let col = if i == 0 {
            hdr(rgb)
        } else {
            Color::linear_rgb(6.4, 6.2, 5.8)
        };
        commands.spawn((
            SlashArcSeg {
                velocity: Vec2::ZERO,
                base_len: 44.0,
                lifetime: 0.14,
                max_lifetime: 0.14,
            },
            Sprite {
                color: col,
                custom_size: Some(Vec2::new(44.0, 3.5)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, 9.2).with_rotation(Quat::from_rotation_z(angle)),
            layer.clone(),
        ));
    }
}

fn spawn_radial_sparks(commands: &mut Commands, pos: Vec2, rgb: [f32; 3], layer: &RenderLayers) {
    for i in 0..16 {
        let a = (i as f32 / 16.0) * std::f32::consts::TAU;
        let speed = if i % 2 == 0 { 320.0 } else { 210.0 };
        let col = if i % 2 == 0 {
            hdr(rgb)
        } else {
            Color::linear_rgb(6.4, 6.0, 4.6)
        };
        commands.spawn((
            HitSpark {
                velocity: Vec2::new(a.cos(), a.sin()) * speed,
                lifetime: 0.36,
                max_lifetime: 0.36,
            },
            Sprite {
                color: col,
                custom_size: Some(Vec2::new(12.0, 3.0)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, 9.4).with_rotation(Quat::from_rotation_z(a)),
            layer.clone(),
        ));
    }
}
