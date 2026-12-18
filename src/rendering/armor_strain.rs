//! Boss **armor strain** telegraph: the visible build-up to a Super-Armor Combo-Breakout.
//!
//! Bosses break out of a combo once it reaches 7 rapid hits or 45 damage inside the rolling
//! combo window ([`breakout_pressure`] reaching `1.0`). Before that happens:
//!
//! - **Warning** ([`BREAKOUT_WARNING_PRESSURE`]): the boss's amber-red silhouette outline and rim
//!   light turn a steady pale white-gold, and a dashed white-gold crack ring with dark keylines
//!   appears around it.
//! - **Critical** ([`BREAKOUT_CRITICAL_PRESSURE`]): the outline pulses, faster and brighter as
//!   pressure climbs, the ring thickens and keeps contracting onto the boss.
//!
//! The breakout itself then bursts the existing white-gold shockwave ring outward. White-gold is
//! kept pale on purpose so it never reads as the saturated red / orange attack telegraphs.
//! Everything here is presentation only: the simulation never reads it.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::sprite_render::MeshMaterial2d;

use super::palette::{armor, outline};
use super::{
    EnemySpriteVisual, SharedVfxQuadMesh, SpriteLitMaterial, VfxEnergyMaterial, VfxEnergyUniform,
    WORLD_RENDER_LAYER, vfx_mode,
};
use crate::enemies::{
    ArmorStrainBand, BREAKOUT_CRITICAL_PRESSURE, BREAKOUT_WARNING_PRESSURE, BossState,
    EnemyFighter, breakout_pressure,
};
use crate::state::AppState;

/// Critical-band pulse rate at [`BREAKOUT_CRITICAL_PRESSURE`] (Hz)...
pub const STRAIN_PULSE_MIN_HZ: f32 = 6.0;
/// ...rising to this just before the breakout.
pub const STRAIN_PULSE_MAX_HZ: f32 = 15.0;
/// Crack ring diameter at the warning threshold, in boss body sizes (`2 * max half-extent`).
pub const RING_START_SIZE: f32 = 2.3;
/// Crack ring diameter right at the breakout, in boss body sizes.
pub const RING_END_SIZE: f32 = 1.25;
/// Crack ring depth: just in front of the boss sprite (local `z = 1.8`).
const RING_LOCAL_Z: f32 = 2.2;

/// The crack ring drawn around a boss while its armor strains.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrainRingLook {
    /// Whole, even pixel diameter, so the pixel-snapped ring lands on the world pixel grid.
    pub diameter: f32,
    /// Ring thickness in world pixels (the keylines add one each side).
    pub thickness: f32,
    /// Ring colour (`VfxEnergyUniform::color_a`).
    pub color: Vec4,
    /// Brightness (`VfxEnergyUniform::params0.w`).
    pub intensity: f32,
}

/// Everything the boss sprite and its crack ring show for one [`breakout_pressure`] value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStrainLook {
    pub band: ArmorStrainBand,
    /// `0` = stock boss look, `1` = full steady white-gold, above `1` = critical pulse peaks.
    pub glow: f32,
    /// Sprite silhouette outline (`SpriteLitUniform::outline`).
    pub outline: Vec4,
    /// Sprite Fresnel rim light (`SpriteLitUniform::rim_tint`).
    pub rim: Vec4,
    /// `None` below the warning threshold.
    pub ring: Option<StrainRingLook>,
}

/// Rounds a length to a whole, even pixel count (at least 6).
fn even_px(v: f32) -> f32 {
    ((v * 0.5).round() * 2.0).max(6.0)
}

/// Pulse rate of the critical telegraph: `0` (steady) below [`BREAKOUT_CRITICAL_PRESSURE`],
/// then rising from [`STRAIN_PULSE_MIN_HZ`] to [`STRAIN_PULSE_MAX_HZ`] at the breakout.
pub fn strain_pulse_hz(pressure: f32) -> f32 {
    if pressure < BREAKOUT_CRITICAL_PRESSURE {
        return 0.0;
    }
    let c = ((pressure - BREAKOUT_CRITICAL_PRESSURE) / (1.0 - BREAKOUT_CRITICAL_PRESSURE))
        .clamp(0.0, 1.0);
    STRAIN_PULSE_MIN_HZ + (STRAIN_PULSE_MAX_HZ - STRAIN_PULSE_MIN_HZ) * c
}

/// Crack ring diameter for `pressure`: contracts from [`RING_START_SIZE`] body sizes at the
/// warning threshold to [`RING_END_SIZE`] at the breakout. Whole even pixels.
pub fn strain_ring_diameter(pressure: f32, boss_half_extents: Vec2) -> f32 {
    let size = 2.0 * boss_half_extents.x.max(boss_half_extents.y).max(8.0);
    let t = ((pressure - BREAKOUT_WARNING_PRESSURE) / (1.0 - BREAKOUT_WARNING_PRESSURE))
        .clamp(0.0, 1.0);
    even_px(size * (RING_START_SIZE + (RING_END_SIZE - RING_START_SIZE) * t))
}

/// The armor-strain look for a boss at `pressure` (see [`breakout_pressure`]) at time `elapsed`
/// (seconds, drives the critical pulse). Pure, so tests can check every band without a GPU.
pub fn armor_strain_look(pressure: f32, elapsed: f32, boss_half_extents: Vec2) -> ArmorStrainLook {
    let pressure = pressure.clamp(0.0, 1.0);
    let band = ArmorStrainBand::from_pressure(pressure);
    match band {
        ArmorStrainBand::Calm => ArmorStrainLook {
            band,
            glow: 0.0,
            outline: outline::BOSS,
            rim: outline::STOCK_RIM,
            ring: None,
        },
        ArmorStrainBand::Warning => {
            // Steady (no pulse): a little brighter the closer it gets to critical.
            let s = (pressure - BREAKOUT_WARNING_PRESSURE)
                / (BREAKOUT_CRITICAL_PRESSURE - BREAKOUT_WARNING_PRESSURE);
            let glow = 0.75 + 0.25 * s.clamp(0.0, 1.0);
            ArmorStrainLook {
                band,
                glow,
                outline: outline::BOSS.lerp(armor::STRAIN, glow).with_w(1.0),
                rim: outline::STOCK_RIM
                    .lerp(armor::STRAIN, glow)
                    .with_w(1.0 + 0.5 * glow),
                ring: Some(StrainRingLook {
                    diameter: strain_ring_diameter(pressure, boss_half_extents),
                    thickness: armor::RING_THICKNESS_PX,
                    color: armor::RING,
                    intensity: 0.85,
                }),
            }
        }
        ArmorStrainBand::Critical => {
            let hz = strain_pulse_hz(pressure);
            let c = ((pressure - BREAKOUT_CRITICAL_PRESSURE) / (1.0 - BREAKOUT_CRITICAL_PRESSURE))
                .clamp(0.0, 1.0);
            let pulse = 0.5 + 0.5 * (elapsed * hz * std::f32::consts::TAU).sin();
            // Brighter toward the break: the pulse peaks climb with pressure.
            let hot = pulse * (0.6 + 0.4 * c);
            ArmorStrainLook {
                band,
                glow: 1.0 + hot,
                outline: armor::STRAIN.lerp(armor::STRAIN_HOT, hot).with_w(1.0),
                rim: armor::STRAIN
                    .lerp(armor::STRAIN_HOT, hot)
                    .with_w(1.5 + 0.5 * hot),
                ring: Some(StrainRingLook {
                    diameter: strain_ring_diameter(pressure, boss_half_extents),
                    thickness: armor::RING_THICKNESS_PX + 1.0,
                    color: armor::RING,
                    intensity: 0.9 + 0.4 * hot,
                }),
            }
        }
    }
}

/// The crack ring quad following one boss (a child of the boss entity).
#[derive(Component, Debug, Clone, Copy)]
pub struct ArmorStrainRing {
    pub owner: Entity,
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(
        Update,
        (attach_armor_strain_rings, update_armor_strain_visuals).chain(),
    );
}

/// Gives every newly spawned boss a (hidden) crack ring child.
fn attach_armor_strain_rings(
    mut commands: Commands,
    shared_quad: Option<Res<SharedVfxQuadMesh>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<Entity, Added<BossState>>,
) {
    let Some(shared_quad) = shared_quad else {
        return;
    };
    for boss in &added {
        let material = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CRISP_RING, 0.0, 1.0, 0.0),
                params1: Vec4::new(64.0, armor::RING_THICKNESS_PX, 0.0, 1.0),
                color_a: armor::RING,
                color_b: armor::RING_KEYLINE,
            },
        });
        commands.entity(boss).with_children(|parent| {
            parent.spawn((
                Name::new("BossArmorStrainRing"),
                ArmorStrainRing { owner: boss },
                Mesh2d(shared_quad.0.clone()),
                MeshMaterial2d(material),
                Transform::from_xyz(0.0, 0.0, RING_LOCAL_Z).with_scale(Vec3::new(64.0, 64.0, 1.0)),
                Visibility::Hidden,
                RenderLayers::layer(WORLD_RENDER_LAYER),
            ));
        });
    }
}

/// Drives each boss's outline / rim light and crack ring from its [`breakout_pressure`].
#[allow(clippy::type_complexity)]
fn update_armor_strain_visuals(
    time: Res<Time>,
    state: Res<State<AppState>>,
    bosses: Query<(&EnemyFighter, &BossState)>,
    sprites: Query<(&EnemySpriteVisual, &MeshMaterial2d<SpriteLitMaterial>)>,
    mut rings: Query<(
        &ArmorStrainRing,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial2d<VfxEnergyMaterial>,
    )>,
    mut sprite_materials: ResMut<Assets<SpriteLitMaterial>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let elapsed = time.elapsed_secs();

    for (vis, mat_handle) in &sprites {
        let Ok((fighter, boss)) = bosses.get(vis.owner) else {
            continue;
        };
        let look = armor_strain_look(
            breakout_pressure(boss),
            elapsed,
            fighter.archetype.half_extents(),
        );
        // Only touch the material when something changes, so calm bosses cost nothing.
        let needs_write = sprite_materials
            .get(&mat_handle.0)
            .is_some_and(|m| m.data.outline != look.outline || m.data.rim_tint != look.rim);
        if needs_write && let Some(mut mat) = sprite_materials.get_mut(&mat_handle.0) {
            mat.data.outline = look.outline;
            mat.data.rim_tint = look.rim;
        }
    }

    for (ring, mut tf, mut visibility, mat_handle) in &mut rings {
        let Ok((fighter, boss)) = bosses.get(ring.owner) else {
            continue;
        };
        let look = armor_strain_look(
            breakout_pressure(boss),
            elapsed,
            fighter.archetype.half_extents(),
        );
        let Some(ring_look) = look.ring else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        tf.scale = Vec3::new(ring_look.diameter, ring_look.diameter, 1.0);
        if let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) {
            mat.data.params0.y = elapsed;
            mat.data.params0.w = ring_look.intensity;
            mat.data.params1.x = ring_look.diameter;
            mat.data.params1.y = ring_look.thickness;
            mat.data.color_a = ring_look.color;
        }
    }
}
