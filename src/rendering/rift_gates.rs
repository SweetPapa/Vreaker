//! Paired Rift Gate visuals.
//!
//! - A gate that can take Levy somewhere (the ENTRY of a one-way pair, or either gate of a
//!   two-way pair) is a swirling cyan portal with a bright gold-white core and a crisp gold rim
//!   (the [`palette::rift`] colours: never the violet / magenta of hazard singularities).
//! - The EXIT of a one-way pair (`exit_only`) is an arrival ring instead: compact, hollow and
//!   still (a mint double ring, no swirl, no core, no gold), which Levy just passes through.
//! - Two chevrons march out of every gate Levy can come *out* of, on its exit side, pointing where
//!   he will be fired (gold on a two-way gate, mint on an arrival ring). A one-way entry has none.
//! - A faint dotted cyan tether joins the two gates of a pair. Its bright pulse runs back and
//!   forth on a two-way pair, and only from the entry to the exit on a one-way pair.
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
use crate::physics::{KinematicBody, MovementEvent, MovementFxKind, RiftGate, RiftGateRole};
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
    /// Resting point-light intensity.
    pub light_base: f32,
    /// The entry of a one-way pair: Levy never comes out of it, so it shows no exit chevrons.
    /// Set once both gates of the pair exist.
    pub entry_only: bool,
}

/// Resting point-light intensity of a portal (an entry or a two-way gate).
const PORTAL_LIGHT: f32 = 2.2;
/// Resting point-light intensity of a one-way pair's arrival ring.
const EXIT_RING_LIGHT: f32 = 1.1;
/// Gap between the arrival ring's outer and inner rings (`px`).
const EXIT_RING_GAP_PX: f32 = 5.0;

/// Exit chevron colour: mint out of an arrival ring, gold out of a two-way portal.
fn chevron_color(gate: &RiftGate) -> Vec4 {
    if gate.exit_only {
        rift::EXIT_CHEVRON
    } else {
        rift::CHEVRON
    }
}

/// Which way the tether pulse runs, from `gate` toward `partner` (see [`RiftTetherDot::flow`]).
fn tether_flow(gate: &RiftGate, partner: &RiftGate) -> f32 {
    match gate.role(Some(partner)) {
        RiftGateRole::Entry => 1.0,
        RiftGateRole::Exit => -1.0,
        RiftGateRole::TwoWay | RiftGateRole::Inert => 0.0,
    }
}

/// Where the pulse is along a tether at time `t`, `0.0` at the first gate and `1.0` at its partner.
fn tether_pulse_at(flow: f32, t: f32) -> f32 {
    let sweep = (t * 0.55).fract();
    if flow > 0.0 {
        sweep
    } else if flow < 0.0 {
        1.0 - sweep
    } else {
        1.0 - (2.0 * sweep - 1.0).abs()
    }
}

/// The crisp rim ring of a gate (gold on a portal, mint on an arrival ring).
#[derive(Component, Debug, Clone, Copy)]
pub struct RiftGateRim {
    owner: Entity,
    color: Vec4,
    flash_color: Vec4,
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
    /// Pulse direction: `0.0` back and forth (two-way), `1.0` from the first gate to its partner,
    /// `-1.0` from the partner to the first gate (one-way, always entry to exit).
    flow: f32,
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
        let arrival_ring = gate.exit_only;
        let (rim_color, rim_flash) = if arrival_ring {
            (rift::EXIT_RING, rift::EXIT_RING_FLASH)
        } else {
            (rift::RIM, rift::RIM_FLASH)
        };
        let rim_mat = vfx_materials.add(VfxEnergyMaterial {
            data: VfxEnergyUniform {
                params0: Vec4::new(vfx_mode::CRISP_RING, 0.0, 1.0, 1.0),
                params1: Vec4::new(diam, rift::RIM_THICKNESS_PX, 0.0, 1.0),
                color_a: rim_color,
                color_b: rift::KEYLINE,
            },
        });
        let phase_offset = gate.center.x * 0.013 + gate.link_id as f32;
        let exit_rot = Quat::from_rotation_z(gate.exit_dir.y.atan2(gate.exit_dir.x));
        let (light_color, light_base) = if arrival_ring {
            (rift::EXIT_LIGHT, EXIT_RING_LIGHT)
        } else {
            (rift::LIGHT, PORTAL_LIGHT)
        };
        commands
            .entity(entity)
            .insert((
                RiftGateGlow {
                    light_base,
                    ..default()
                },
                Transform::from_xyz(gate.center.x.round(), gate.center.y.round(), -1.4),
                Visibility::default(),
                PointLight2d {
                    color: palette::linear_light(light_color),
                    intensity: light_base,
                    radius: (gate.radius * 5.0).clamp(if arrival_ring { 60.0 } else { 90.0 }, 180.0),
                    height: 24.0,
                    falloff: 1.4,
                },
            ))
            .with_children(|parent| {
                let rim = RiftGateRim {
                    owner: entity,
                    color: rim_color,
                    flash_color: rim_flash,
                };
                if arrival_ring {
                    // A still, hollow receptor ring: outer rim plus a thin inner ring, nothing
                    // inside, no swirl and no pull. Without `AnimatedVfxEnergy` the rim's dashes
                    // stay put.
                    parent.spawn((
                        rim,
                        Mesh2d(shared_quad.0.clone()),
                        MeshMaterial2d(rim_mat),
                        Transform::from_xyz(0.0, 0.0, 0.35).with_scale(Vec3::new(diam, diam, 1.0)),
                        world_layer.clone(),
                    ));
                    let inner = (diam - 2.0 * EXIT_RING_GAP_PX).max(8.0);
                    let inner_mat = vfx_materials.add(VfxEnergyMaterial {
                        data: VfxEnergyUniform {
                            params0: Vec4::new(vfx_mode::CRISP_RING, 0.0, 1.0, 1.0),
                            params1: Vec4::new(inner, 1.0, 0.0, 1.0),
                            color_a: rift::EXIT_RING_INNER,
                            color_b: Vec4::ZERO,
                        },
                    });
                    parent.spawn((
                        Mesh2d(shared_quad.0.clone()),
                        MeshMaterial2d(inner_mat),
                        Transform::from_xyz(0.0, 0.0, 0.3).with_scale(Vec3::new(inner, inner, 1.0)),
                        world_layer.clone(),
                    ));
                } else {
                    let vortex_mat = vfx_materials.add(VfxEnergyMaterial {
                        data: VfxEnergyUniform {
                            params0: Vec4::new(vfx_mode::CHARGE_VORTEX, 0.0, 0.85, 1.2),
                            params1: Vec4::new(1.0, 1.0, 0.0, 1.0),
                            color_a: rift::VORTEX_BODY,
                            color_b: rift::VORTEX_CORE,
                        },
                    });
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
                        rim,
                        AnimatedVfxEnergy { phase_offset },
                        Mesh2d(shared_quad.0.clone()),
                        MeshMaterial2d(rim_mat),
                        Transform::from_xyz(0.0, 0.0, 0.35).with_scale(Vec3::new(diam, diam, 1.0)),
                        world_layer.clone(),
                    ));
                }
                let chevron = palette::linear_color(chevron_color(gate));
                for index in 0..2u32 {
                    let sprite = match art.as_deref() {
                        Some(art) => Sprite {
                            image: art.chevron.clone(),
                            color: chevron,
                            custom_size: Some(Vec2::splat(7.0)),
                            ..default()
                        },
                        None => Sprite {
                            color: chevron,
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
                        Visibility::default(),
                        world_layer.clone(),
                    ));
                }
            });
    }
}

/// Spawns the dotted tether of each complete pair once both of its gates exist, and marks the
/// entry of a one-way pair so it drops its exit chevrons.
fn spawn_rift_tethers(
    mut commands: Commands,
    untethered: Query<(Entity, &RiftGate), Without<RiftTetherDone>>,
    all_gates: Query<(Entity, &RiftGate)>,
    mut glows: Query<&mut RiftGateGlow>,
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
        for (e, g, other) in [(entity, gate, partner), (partner_e, partner, gate)] {
            if let Ok(mut glow) = glows.get_mut(e) {
                glow.entry_only = g.role(Some(other)) == RiftGateRole::Entry;
            }
        }
        let flow = tether_flow(gate, partner);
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
                        flow,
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
        (
            &RiftExitChevron,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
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
            // The arrival ring holds a steady glow; a portal's light flickers with its swirl.
            let flicker = if gate.exit_only {
                0.0
            } else {
                0.35 * (t * 3.1 + gate.center.x * 0.01).sin()
            };
            light.intensity = glow.light_base + flicker + 3.0 * flash;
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
            mat.data.color_a = rim.color.lerp(rim.flash_color, flash);
            mat.data.params0.w = 1.0 + 0.4 * flash;
        }
    }

    for (vortex, mut tf) in &mut vortices {
        let flash = flash_of(vortex.owner);
        let breathe = 1.0 + 0.04 * (t * 4.2).sin() + 0.22 * flash;
        let d = (vortex.diameter * breathe).round();
        tf.scale = Vec3::new(d, d, 1.0);
    }

    for (chev, mut tf, mut sprite, mut visibility) in &mut chevrons {
        let Ok((gate, glow, _)) = gates.get(chev.owner) else {
            continue;
        };
        // Levy never comes out of a one-way entry, so it shows no exit arrows.
        let shown = if glow.entry_only {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(shown);
        let off = chevron_offset(gate, chev.index, t).round();
        tf.translation.x = off.x;
        tf.translation.y = off.y;
        let march = (t * 1.6 + chev.index as f32 * 0.5).fract();
        let fade = (1.0 - march).clamp(0.0, 1.0);
        sprite
            .color
            .set_alpha((0.35 + 0.65 * fade).max(flash_of(chev.owner)));
    }

    // A bright pulse runs along each tether: back and forth on a two-way pair, entry to exit on a
    // one-way pair.
    for (dot, mut sprite) in &mut tether {
        let flash = flash_of(dot.gates.0).max(flash_of(dot.gates.1));
        let near = ((dot.along - tether_pulse_at(dot.flow, t)) / 0.07).powi(2);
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
    } else if body.rift_since_exit < POP_OUT_SECS {
        (0.45 + 0.55 * (body.rift_since_exit / POP_OUT_SECS), 0.0)
    } else {
        return;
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
            rift::EXIT_RING,
            rift::EXIT_RING_INNER,
            rift::EXIT_RING_FLASH,
            rift::EXIT_CHEVRON,
            rift::EXIT_LIGHT,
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

    /// Green clearly leads both red and blue: the mint of an arrival ring.
    fn mint(c: Vec4) -> bool {
        c.y > 1.5 * c.x && c.y > 1.15 * c.z
    }

    /// Red and green both strong, blue far below them: the gold of a portal.
    fn gold(c: Vec4) -> bool {
        c.z < 0.5 * c.x.min(c.y)
    }

    #[test]
    fn test_arrival_ring_reads_differently_from_a_portal() {
        // A portal's rim and chevrons are gold; an arrival ring's are mint, never gold.
        assert!(gold(rift::RIM) && gold(rift::CHEVRON));
        for c in [
            rift::EXIT_RING,
            rift::EXIT_RING_INNER,
            rift::EXIT_CHEVRON,
            rift::EXIT_LIGHT,
        ] {
            assert!(mint(c), "arrival-ring colour {c:?} must read as mint");
            assert!(!gold(c), "arrival-ring colour {c:?} must not read as gold");
        }
        let portal = RiftGate::new(4, Vec2::ZERO, 24.0, 0.0, 300.0);
        let exit = RiftGate::new(4, Vec2::new(400.0, 0.0), 16.0, 0.0, 300.0).as_exit_only();
        assert_eq!(chevron_color(&portal), rift::CHEVRON);
        assert_eq!(chevron_color(&exit), rift::EXIT_CHEVRON);
        assert!(gate_diameter(&exit) < gate_diameter(&portal), "the ring is compact");
        const { assert!(EXIT_RING_LIGHT < PORTAL_LIGHT, "and glows less") };
    }

    #[test]
    fn test_one_way_tether_pulse_runs_from_entry_to_exit_only() {
        let entry = RiftGate::new(4, Vec2::ZERO, 24.0, 0.0, 300.0);
        let exit = RiftGate::new(4, Vec2::new(400.0, 0.0), 16.0, 0.0, 300.0).as_exit_only();
        let other = RiftGate::new(4, Vec2::new(400.0, 0.0), 24.0, 0.0, 300.0);
        // Seen from either end, the pulse heads for the exit.
        for (first, partner, entry_at, exit_at) in
            [(&entry, &exit, 0.0, 1.0), (&exit, &entry, 1.0, 0.0)]
        {
            let flow = tether_flow(first, partner);
            let mut last = tether_pulse_at(flow, 0.0);
            assert!((last - entry_at).abs() < 1e-4, "starts at the entry");
            for step in 1..30 {
                let at = tether_pulse_at(flow, step as f32 * 0.06);
                assert!(
                    (at - exit_at).abs() < (last - exit_at).abs(),
                    "moves only toward the exit"
                );
                last = at;
            }
        }
        // A two-way pair keeps the back-and-forth pulse.
        let flow = tether_flow(&entry, &other);
        assert_eq!(flow, 0.0);
        let there = tether_pulse_at(flow, 0.5 / 0.55);
        let back = tether_pulse_at(flow, 0.95 / 0.55);
        assert!(there > 0.95 && back < 0.15);
    }
}
