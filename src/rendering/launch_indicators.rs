//! Screen-edge launch warnings, so a screen KO never comes out of nowhere.
//!
//! - A launched enemy that leaves the view gets a gold chevron on the screen edge, pointing at
//!   where it went.
//! - When Levy is launched hard, a red chevron on the edge he's flying toward grows and blinks
//!   faster as the launch nears a screen KO.
//!
//! Both follow [`LaunchTrail`], which the combat code adds to strong launches and removes when the
//! hitstun ends. Chevrons sit on the 640x360 world canvas at whole-pixel positions, pointing in one
//! of four directions, so they stay pixel-crisp.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{PixelWorldCamera, VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::combat::{Hitstun, LaunchTrail};
use crate::enemies::{BlastEdge, PLAYER_SCREEN_KO_SCALE, screen_ko_progress};
use crate::physics::KinematicBody;
use crate::player::Player;

/// Levy's warning appears once a launch is this far toward a screen KO.
pub const PLAYER_WARNING_FROM: f32 = 0.35;
/// Inset of a chevron's center from the screen edge (px).
const EDGE_INSET: f32 = 9.0;
const PLAYER_WARNING_RGB: [f32; 3] = [1.0, 0.22, 0.18];
const ENEMY_MARKER_RGB: [f32; 3] = [1.0, 0.84, 0.32];

/// The 9x9 chevron image (pointing right), made at startup so no file is needed.
#[derive(Resource, Debug, Clone)]
pub struct LaunchIndicatorAssets {
    chevron: Handle<Image>,
}

/// One frame's chevron. All of them are rebuilt every frame.
#[derive(Component, Debug)]
pub struct LaunchIndicator;

pub(crate) fn register(app: &mut App) {
    app.add_systems(Startup, build_launch_indicator_assets)
        .add_systems(Update, update_launch_indicators);
}

/// A right-pointing ">>" chevron with a dark outline, 9x9.
fn chevron_pixels() -> Vec<u8> {
    const ROWS: [&str; 9] = [
        "##.......",
        "#O#......",
        ".#O#.....",
        "..#O#....",
        "...#O#...",
        "..#O#....",
        ".#O#.....",
        "#O#......",
        "##.......",
    ];
    let mut data = Vec::with_capacity(9 * 9 * 4);
    for row in ROWS {
        for ch in row.chars() {
            let px = match ch {
                'O' => [255, 255, 255, 255],
                '#' => [24, 10, 10, 230],
                _ => [0, 0, 0, 0],
            };
            data.extend_from_slice(&px);
        }
    }
    data
}

fn build_launch_indicator_assets(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new(
        Extent3d {
            width: 9,
            height: 9,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        chevron_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    commands.insert_resource(LaunchIndicatorAssets {
        chevron: images.add(image),
    });
}

/// Which screen edge a direction points at (the dominant axis wins).
pub fn edge_for_direction(dir: Vec2) -> BlastEdge {
    if dir.x.abs() >= dir.y.abs() {
        if dir.x >= 0.0 {
            BlastEdge::Right
        } else {
            BlastEdge::Left
        }
    } else if dir.y >= 0.0 {
        BlastEdge::Top
    } else {
        BlastEdge::Bottom
    }
}

/// Where a chevron for something at `pos` sits on `edge` of a view centered on `cam`, in whole
/// pixels, and its rotation (the chevron points right at angle 0).
pub fn edge_marker_placement(cam: Vec2, pos: Vec2, edge: BlastEdge) -> (Vec2, f32) {
    let half = Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32) * 0.5 - Vec2::splat(EDGE_INSET);
    let local = (pos - cam).clamp(-half, half);
    let (local, angle) = match edge {
        BlastEdge::Right => (Vec2::new(half.x, local.y), 0.0),
        BlastEdge::Left => (Vec2::new(-half.x, local.y), std::f32::consts::PI),
        BlastEdge::Top => (Vec2::new(local.x, half.y), std::f32::consts::FRAC_PI_2),
        BlastEdge::Bottom => (Vec2::new(local.x, -half.y), -std::f32::consts::FRAC_PI_2),
    };
    ((cam + local).round(), angle)
}

fn on_screen(cam: Vec2, pos: Vec2) -> bool {
    let half = Vec2::new(VIRTUAL_WIDTH as f32, VIRTUAL_HEIGHT as f32) * 0.5;
    let d = (pos - cam).abs();
    d.x <= half.x && d.y <= half.y
}

#[allow(clippy::type_complexity)]
fn update_launch_indicators(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<LaunchIndicatorAssets>>,
    camera: Query<&Transform, With<PixelWorldCamera>>,
    old: Query<Entity, With<LaunchIndicator>>,
    launched: Query<(&LaunchTrail, &KinematicBody, &Hitstun, Has<Player>)>,
) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (Some(assets), Ok(cam_tf)) = (assets, camera.single()) else {
        return;
    };
    let cam = cam_tf.translation.truncate();
    let t = time.elapsed_secs();

    for (trail, body, stun, is_player) in &launched {
        if !stun.is_active() {
            continue;
        }
        let travel = body.position - trail.origin;
        let (placement, rgb, scale, alpha) = if is_player {
            let progress = screen_ko_progress(trail.origin, body.position, PLAYER_SCREEN_KO_SCALE);
            if progress < PLAYER_WARNING_FROM {
                continue;
            }
            let urgency = (progress - PLAYER_WARNING_FROM) / (1.0 - PLAYER_WARNING_FROM);
            // Blinks from 4 Hz up to 12 Hz as the KO gets closer.
            let blink_hz = 4.0 + urgency * 8.0;
            let lit = (t * blink_hz).fract() < 0.6;
            let scale = if urgency > 0.5 { 2.0 } else { 1.0 };
            let edge = edge_for_direction(body.velocity.normalize_or(travel.normalize_or(Vec2::X)));
            (
                edge_marker_placement(cam, body.position, edge),
                PLAYER_WARNING_RGB,
                scale,
                if lit { 1.0 } else { 0.35 },
            )
        } else {
            if on_screen(cam, body.position) {
                continue;
            }
            let edge = edge_for_direction(body.position - cam);
            (edge_marker_placement(cam, body.position, edge), ENEMY_MARKER_RGB, 1.0, 1.0)
        };
        let (pos, angle) = placement;
        let [r, g, b] = rgb;
        commands.spawn((
            Name::new("LaunchIndicator"),
            LaunchIndicator,
            Sprite {
                image: assets.chevron.clone(),
                color: Color::srgba(r, g, b, alpha),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, 950.0)
                .with_rotation(Quat::from_rotation_z(angle))
                .with_scale(Vec3::new(scale, scale, 1.0)),
        ));
    }
}
