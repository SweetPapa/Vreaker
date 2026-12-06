//! Paired Rift Gate visuals.
//!
//! - Each [`RiftGate`] is a swirling cyan portal with a bright gold-white core and a crisp gold rim
//!   (the [`palette::rift`] colours: never the violet / magenta of hazard singularities).
//! - Two gold chevrons march out of the rim on the gate's exit side, pointing where Levy will be
//!   fired when he comes out of it.
//! - A faint dotted cyan tether joins the two gates of a pair, with a bright pulse running back and
//!   forth along it, so the player can read which gates connect.
//! - Levy shrinks and spins into the gate during the transit and pops back to size as he is fired
//!   out; both gates of the pair flash when they are used.
//!
//! Everything is procedural (the chevron is drawn at startup), so no texture file can be missing.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite_render::MeshMaterial2d;

use super::palette::{self, rift};
use super::{
    AnimatedVfxEnergy, CameraShake, HitSpark, PointLight2d, SharedVfxQuadMesh, ShockwaveRingSeg,
    VfxArtAssets, VfxEnergyMaterial, VfxEnergyUniform, WORLD_RENDER_LAYER, vfx_mode,
};
use crate::physics::{
    KinematicBody, MovementEvent, MovementFxKind, RIFT_REENTRY_COOLDOWN_SECS, RiftGate,
};
use crate::player::{Player, PlayerFeetPivot};
use crate::state::AppState;

/// Spacing between tether dots (`px`).
const TETHER_DOT_SPACING: f32 = 8.0;
/// How long a gate (and its tether) flashes after it is used (`s`).
const FLASH_SECS: f32 = 0.45;
/// How long Levy takes to pop back to full size after being fired out (`s`).
const POP_OUT_SECS: f32 = 0.12;

/// The 7x7 chevron image (pointing right), drawn at startup so no file is needed.
#[derive(Resource, Debug, Clone)]
pub struct RiftGateArt {
    chevron: Handle<Image>,
}

/// Render-side state of a gate (the physics [`RiftGate`] itself stays read-only).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RiftGateGlow {
    /// Remaining use flash (`s`).
    pub flash: f32,
}

/// The crisp gold rim ring of a gate.
#[derive(Component, Debug, Clone, Copy)]
pub struct RiftGateRim {
    owner: Entity,
}

/// The swirling cyan vortex of a gate.
#[derive(Component, Debug, Clone, Copy)]
pub struct RiftGateVortex {
    owner: Entity,
    diameter: f32,
}

/// One of the chevrons marching out of a gate's exit side.
#[derive(Component, Debug, Clone, Copy)]
pub struct RiftExitChevron {
    owner: Entity,
    index: u32,
}

/// One dot of the tether between the two gates of a pair (a child of the first gate).
#[derive(Component, Debug, Clone, Copy)]
pub struct RiftTetherDot {
    gates: (Entity, Entity),
    /// Position along the tether, `0.0` at the first gate and `1.0` at its partner.
    along: f32,
}

/// Marks a gate whose pair already has its tether.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RiftTetherDone;

pub(crate) fn register(app: &mut App) {
    app.add_systems(Startup, build_rift_gate_art)
        .add_systems(
            Update,
            (
                decorate_added_rift_gates,
                spawn_rift_tethers,
                flash_rift_gates_on_use,
                animate_rift_gates,
            )
                .chain(),
        )
        .add_systems(
            Update,
            shrink_player_in_rift.after(super::drive_player_visuals_and_animations),
        );
}

/// A right-pointing chevron with a dark outline, 7x7.
fn chevron_pixels() -> Vec<u8> {
    const ROWS: [&str; 7] = [
        "##.....", "#O#....", ".#O#...", "..#O#..", ".#O#...", "#O#....", "##.....",
    ];
    let mut data = Vec::with_capacity(7 * 7 * 4);
    for row in ROWS {
        for ch in row.chars() {
            let px = match ch {
                'O' => [255, 255, 255, 255],
                '#' => [8, 14, 24, 220],
                _ => [0, 0, 0, 0],
            };
            data.extend_from_slice(&px);
        }
    }
    data
}

fn build_rift_gate_art(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new(
        Extent3d {
            width: 7,
            height: 7,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        chevron_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    commands.insert_resource(RiftGateArt {
        chevron: images.add(image),
    });
}

/// Whole-pixel diameter (even, so the pixel-snapped rim lands on the world pixel grid).
fn gate_diameter(gate: &RiftGate) -> f32 {
    ((gate.radius * 2.0) * 0.5).round().max(8.0) * 2.0
}

/// Where chevron `index` sits along the exit side at animation phase `t` (`px`, gate-local).
fn chevron_offset(gate: &RiftGate, index: u32, t: f32) -> Vec2 {
    let march = (t * 1.6 + index as f32 * 0.5).fract();
    gate.exit_dir * (gate.radius + 3.0 + march * 12.0)
}

fn decorate_added_rift_gates(
    mut commands: Commands,
    shared_quad: Res<SharedVfxQuadMesh>,
    art: Option<Res<RiftGateArt>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
    added: Query<(Entity, &RiftGate), Added<RiftGate>>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, gate) in &added {
        let diam = gate_diameter(gate);
        let vortex_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 0.85, 1.2),
                params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                color_a: rift::VORTEX_BODY,
                color_b: rift::VORTEX_CORE,
            },
        });
        let rim_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CRISP_RING, 0.0, 1.0, 1.0),
                params1: Vec4::new(diam, rift::RIM_THICKNESS_PX, 0.0, 1.0),
                color_a: rift::RIM,
                color_b: rift::KEYLINE,
            },
        });
        let phase_offset = gate.center.x * 0.013 + gate.link_id as f32;
        let exit_rot = Quat::from_rotation_z(gate.exit_dir.y.atan2(gate.exit_dir.x));
        commands
            .entity(entity)
            .insert((
                RiftGateGlow::default(),
                Transform::from_xyz(gate.center.x.round(), gate.center.y.round(), -1.4),
                Visibility::default(),
                PointLight2d {
                    color: palette::linear_light(rift::LIGHT),
                    intensity: 2.2,
                    radius: (gate.radius * 5.0).clamp(90.0, 180.0),
                    height: 24.0,
                    falloff: 1.4,
                },
            ))
            .with_children(|parent| {
                // Bright open-portal core (a hazard well's core is near-black).
                parent.spawn((
                    Sprite {
                        color: rift::CORE,
                        custom_size: Some(Vec2::splat(8.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.3)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
                    world_layer.clone(),
                ));
                parent.spawn((
                    RiftGateVortex {
                        owner: entity,
                        diameter: diam,
                    },
                    AnimatedVfxEnergy { phase_offset },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(vortex_mat),
                    Transform::from_xyz(0.0, 0.0, 0.1).with_scale(Vec3::new(diam, diam, 1.0)),
                    world_layer.clone(),
                ));
                parent.spawn((
                    RiftGateRim { owner: entity },
                    AnimatedVfxEnergy { phase_offset },
                    Mesh2d(shared_quad.0.clone()),
                    MeshMaterial2d(rim_mat),
                    Transform::from_xyz(0.0, 0.0, 0.35).with_scale(Vec3::new(diam, diam, 1.0)),
                    world_layer.clone(),
                ));
                for index in 0..2u32 {
                    let sprite = match art.as_deref() {
                        Some(art) => Sprite {
                            image: art.chevron.clone(),
                            color: palette::linear_color(rift::CHEVRON),
                            custom_size: Some(Vec2::splat(7.0)),
                            ..default()
                        },
                        None => Sprite {
                            color: palette::linear_color(rift::CHEVRON),
                            custom_size: Some(Vec2::new(3.0, 5.0)),
                            ..default()
                        },
                    };
                    let off = chevron_offset(gate, index, 0.0).round();
                    parent.spawn((
                        RiftExitChevron {
                            owner: entity,
                            index,
                        },
                        sprite,
                        Transform::from_xyz(off.x, off.y, 0.4).with_rotation(exit_rot),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

/// Spawns the dotted tether of each complete pair once both of its gates exist.
fn spawn_rift_tethers(
    mut commands: Commands,
    untethered: Query<(Entity, &RiftGate), Without<RiftTetherDone>>,
    all_gates: Query<(Entity, &RiftGate)>,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    for (entity, gate) in &untethered {
        let Some((partner_e, partner)) = all_gates
            .iter()
            .find(|&(e, g)| e != entity && g.link_id == gate.link_id)
        else {
            continue;
        };
        // The lower entity of the pair owns the tether; the other is marked done with it.
        if partner_e < entity {
            continue;
        }
        let span = partner.center - gate.center;
        let len = span.length();
        let count = ((len / TETHER_DOT_SPACING) as usize).clamp(2, 200);
        commands.entity(entity).with_children(|parent| {
            for i in 1..count {
                let along = i as f32 / count as f32;
                let dist = along * len;
                // Run rim to rim, not through the portals.
                if dist < gate.radius + 4.0 || len - dist < partner.radius + 4.0 {
                    continue;
                }
                let off = (span * along).round();
                parent.spawn((
                    RiftTetherDot {
                        gates: (entity, partner_e),
                        along,
                    },
                    Sprite {
                        color: palette::linear_color(rift::TETHER),
                        custom_size: Some(Vec2::splat(2.0)),
                        ..default()
                    },
                    Transform::from_xyz(off.x, off.y, -0.4),
                    world_layer.clone(),
                ));
            }
        });
        commands.entity(entity).insert(RiftTetherDone);
        commands.entity(partner_e).insert(RiftTetherDone);
    }
}

/// Both gates of a pair flash when Levy goes in one and comes out of the other.
fn flash_rift_gates_on_use(
    mut events: MessageReader<MovementEvent>,
    mut gates: Query<(&RiftGate, &mut RiftGateGlow)>,
) {
    for ev in events.read() {
        if !matches!(
            ev.kind,
            MovementFxKind::RiftEnter | MovementFxKind::RiftExit
        ) {
            continue;
        }
        for (gate, mut glow) in &mut gates {
            if gate.center.distance_squared(ev.pos) < 1.0 {
                glow.flash = FLASH_SECS;
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn animate_rift_gates(
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut gates: Query<(&RiftGate, &mut RiftGateGlow, Option<&mut PointLight2d>)>,
    rims: Query<(&RiftGateRim, &MeshMaterial2d<VfxEnergyMaterial>)>,
    mut vortices: Query<(&RiftGateVortex, &mut Transform), Without<RiftExitChevron>>,
    mut chevrons: Query<
        (&RiftExitChevron, &mut Transform, &mut Sprite),
        (Without<RiftGateVortex>, Without<RiftTetherDot>),
    >,
    mut tether: Query<(&RiftTetherDot, &mut Sprite), Without<RiftExitChevron>>,
    mut vfx_materials: ResMut<Assets<VfxEnergyMaterial>>,
) {
    if *state.get() == AppState::Paused {
        return;
    }
    let t = time.elapsed_secs();
    let dt = time.delta_secs();

    for (gate, mut glow, light) in &mut gates {
        glow.flash = (glow.flash - dt).max(0.0);
        if let Some(mut light) = light {
            let flash = glow.flash / FLASH_SECS;
            light.intensity = 2.2 + 0.35 * (t * 3.1 + gate.center.x * 0.01).sin() + 3.0 * flash;
        }
    }
    let flash_of = |e: Entity| {
        gates
            .get(e)
            .map(|(_, glow, _)| glow.flash / FLASH_SECS)
            .unwrap_or(0.0)
    };

    for (rim, mat_handle) in &rims {
        let flash = flash_of(rim.owner);
        if let Some(mut mat) = vfx_materials.get_mut(&mat_handle.0) {
            mat.data.color_a = rift::RIM.lerp(rift::RIM_FLASH, flash);
            mat.data.params0.w = 1.0 + 0.4 * flash;
        }
    }

    for (vortex, mut tf) in &mut vortices {
        let flash = flash_of(vortex.owner);
        let breathe = 1.0 + 0.04 * (t * 4.2).sin() + 0.22 * flash;
        let d = (vortex.diameter * breathe).round();
        tf.scale = Vec3::new(d, d, 1.0);
    }

    for (chev, mut tf, mut sprite) in &mut chevrons {
        let Ok((gate, _, _)) = gates.get(chev.owner) else {
            continue;
        };
        let off = chevron_offset(gate, chev.index, t).round();
        tf.translation.x = off.x;
        tf.translation.y = off.y;
        let march = (t * 1.6 + chev.index as f32 * 0.5).fract();
        let fade = (1.0 - march).clamp(0.0, 1.0);
        sprite
            .color
            .set_alpha((0.35 + 0.65 * fade).max(flash_of(chev.owner)));
    }

    // A bright pulse runs back and forth along each tether.
    let pulse_at = 1.0 - (2.0 * (t * 0.55).fract() - 1.0).abs();
    for (dot, mut sprite) in &mut tether {
        let flash = flash_of(dot.gates.0).max(flash_of(dot.gates.1));
        let near = ((dot.along - pulse_at) / 0.07).powi(2);
        let pulse = (-near).exp().max(flash);
        sprite.color = palette::linear_color(rift::TETHER.lerp(rift::TETHER_PULSE, pulse));
    }
}

/// Levy shrinks and spins into the gate during the transit, then pops back to size as he is
/// fired out. Runs after the player visual driver has set the pivot for this frame.
fn shrink_player_in_rift(
    players: Query<&KinematicBody, With<Player>>,
    mut pivots: Query<&mut Transform, With<PlayerFeetPivot>>,
) {
    let Ok(body) = players.single() else {
        return;
    };
    let (scale, spin) = if let Some(transit) = body.rift_transit {
        let p = transit.progress();
        ((1.0 - p).max(0.06), p * std::f32::consts::TAU * 1.5)
    } else {
        let since_exit = RIFT_REENTRY_COOLDOWN_SECS - body.rift_cooldown;
        if body.rift_cooldown > 0.0 && since_exit < POP_OUT_SECS {
            (0.45 + 0.55 * (since_exit / POP_OUT_SECS), 0.0)
        } else {
            return;
        }
    };
    for mut tf in &mut pivots {
        tf.scale.x *= scale;
        tf.scale.y *= scale;
        // Shrink toward the body center rather than the feet.
        tf.translation.y *= scale;
        tf.rotation *= Quat::from_rotation_z(spin);
    }
}

/// Enter / exit spark bursts for [`MovementFxKind::RiftEnter`] and [`MovementFxKind::RiftExit`].
pub(super) fn spawn_rift_burst(
    commands: &mut Commands,
    ev: &MovementEvent,
    vfx: &VfxArtAssets,
    shake: &mut CameraShake,
) {
    let world_layer = RenderLayers::layer(WORLD_RENDER_LAYER);
    let spark_sprite = |i: usize| {
        let color = palette::linear_color(rift::SPARKS[i % 2]);
        match vfx.star_spark {
            Some(ref img) => Sprite {
                image: img.clone(),
                color,
                custom_size: Some(Vec2::splat(9.0)),
                ..default()
            },
            None => Sprite {
                color,
                custom_size: Some(Vec2::new(6.0, 2.0)),
                ..default()
            },
        }
    };

    if ev.kind == MovementFxKind::RiftEnter {
        // Sparks streak inward and vanish into the gate.
        for i in 0..12 {
            let a = (i as f32 / 12.0) * std::f32::consts::TAU;
            let dir = Vec2::new(a.cos(), a.sin());
            let start = (ev.pos + dir * 30.0).round();
            commands.spawn((
                HitSpark {
                    velocity: -dir * 150.0,
                    lifetime: 0.2,
                    max_lifetime: 0.2,
                },
                spark_sprite(i),
                Transform::from_xyz(start.x, start.y, 8.4).with_rotation(Quat::from_rotation_z(a)),
                world_layer.clone(),
            ));
        }
        return;
    }

    // Exit: a cone of sparks along the launch direction and a ring bursting off the rim.
    shake.add_impulse(0.22, ev.dir);
    let launch_angle = ev.dir.y.atan2(ev.dir.x);
    for i in 0..14 {
        let spread = (i as f32 / 13.0 - 0.5) * 1.4;
        let a = launch_angle + spread;
        let speed = 170.0 + (i % 4) as f32 * 45.0;
        commands.spawn((
            HitSpark {
                velocity: Vec2::new(a.cos(), a.sin()) * speed,
                lifetime: 0.28,
                max_lifetime: 0.28,
            },
            spark_sprite(i),
            Transform::from_xyz(ev.pos.x.round(), ev.pos.y.round(), 8.4)
                .with_rotation(Quat::from_rotation_z(a)),
            world_layer.clone(),
        ));
    }
    for i in 0..12 {
        let a = (i as f32 / 12.0) * std::f32::consts::TAU;
        commands.spawn((
            ShockwaveRingSeg {
                center: ev.pos,
                angle: a,
                max_radius: 40.0,
                lifetime: 0.22,
                max_lifetime: 0.22,
            },
            Sprite {
                color: palette::linear_color(if i % 2 == 0 {
                    rift::RIM_FLASH
                } else {
                    rift::RIM
                }),
                custom_size: Some(Vec2::new(8.0, 2.0)),
                ..default()
            },
            Transform::from_xyz(ev.pos.x, ev.pos.y, 8.3)
                .with_rotation(Quat::from_rotation_z(a + std::f32::consts::FRAC_PI_2)),
            world_layer.clone(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Magenta-ish": red and blue both strong, green far below them (the hazard rim's look).
    fn magenta_ish(c: Vec4) -> bool {
        c.y < 0.5 * c.x.min(c.z)
    }

    #[test]
    fn test_rift_palette_never_reads_as_a_hazard() {
        assert!(
            magenta_ish(palette::hazard::RIM),
            "sanity: the hazard rim is magenta"
        );
        assert!(magenta_ish(palette::hazard::VORTEX_BODY));
        for c in [
            rift::VORTEX_BODY,
            rift::VORTEX_CORE,
            rift::RIM,
            rift::RIM_FLASH,
            rift::CHEVRON,
            rift::TETHER,
            rift::TETHER_PULSE,
            rift::LIGHT,
            rift::SPARKS[0],
            rift::SPARKS[1],
        ] {
            assert!(
                !magenta_ish(c),
                "rift colour {c:?} must not be violet / magenta"
            );
        }
        // The open portal core is bright, the hazard event horizon is near-black.
        let core = rift::CORE.to_srgba();
        let horizon = palette::hazard::EVENT_HORIZON.to_srgba();
        assert!(core.red + core.green + core.blue > 2.0);
        assert!(horizon.red + horizon.green + horizon.blue < 0.3);
    }

    #[test]
    fn test_chevrons_sit_outside_the_rim_on_the_exit_side() {
        let gate = RiftGate::new(1, Vec2::new(100.0, 50.0), 24.0, 30.0, 500.0);
        for i in 0..2 {
            for step in 0..20 {
                let off = chevron_offset(&gate, i, step as f32 * 0.07);
                assert!(
                    off.length() > gate.radius,
                    "chevron {off:?} is outside the rim"
                );
                assert!(
                    off.normalize().dot(gate.exit_dir) > 0.99,
                    "and on the exit side"
                );
            }
        }
        assert_eq!(gate_diameter(&gate), 48.0);
    }
}
