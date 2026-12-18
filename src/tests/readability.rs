//! Headless tests for the playtest readability pass: hazard singularities must never look like
//! Levy's own Singularity Nova, and character outlines must tell the teams apart.
//! Pure palette / uniform checks: no GPU, window or render plugins.

use bevy::prelude::*;

use crate::rendering::palette::{OutlineTeam, hazard, nova, outline};
use crate::rendering::{SpriteLitUniform, vfx_mode};

/// HSV hue in degrees `[0, 360)` of an RGB triple (linear HDR values are fine: hue is
/// scale-invariant). Returns `None` for greys, which have no hue.
fn hue_deg(c: Vec4) -> Option<f32> {
    let (r, g, b) = (c.x, c.y, c.z);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d <= 1e-6 {
        return None;
    }
    let h = if max == r {
        60.0 * ((g - b) / d)
    } else if max == g {
        60.0 * ((b - r) / d) + 120.0
    } else {
        60.0 * ((r - g) / d) + 240.0
    };
    Some(h.rem_euclid(360.0))
}

/// Shortest distance between two hues around the colour wheel (`0..=180`).
fn hue_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

fn luminance(c: Vec4) -> f32 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

/// Every bright, coloured hazard singularity entry (environment + boss wells).
fn hazard_colours() -> Vec<(&'static str, Vec4)> {
    vec![
        ("VORTEX_BODY", hazard::VORTEX_BODY),
        ("VORTEX_CORE", hazard::VORTEX_CORE),
        ("RIM", hazard::RIM),
        ("RIM_FLARE", hazard::RIM_FLARE),
        ("RING_CRIMSON", hazard::RING_CRIMSON),
        ("RING_VIOLET", hazard::RING_VIOLET),
        ("RING_SURGE", hazard::RING_SURGE),
        ("RING_FLARE_CYAN", hazard::RING_FLARE_CYAN),
        ("LIGHT", hazard::LIGHT),
        ("LIGHT_SURGE", hazard::LIGHT_SURGE),
        ("LIGHT_HOT", hazard::LIGHT_HOT),
        ("PULSE_SPARKS[0]", hazard::PULSE_SPARKS[0]),
        ("PULSE_SPARKS[1]", hazard::PULSE_SPARKS[1]),
    ]
}

/// Every entry of Levy's Core Diamond Singularity Nova.
fn nova_colours() -> Vec<(&'static str, Vec4)> {
    vec![
        ("ORB_BODY", nova::ORB_BODY),
        ("ORB_CORE", nova::ORB_CORE),
        ("LIGHT", nova::LIGHT),
        ("BURST_OUTER", nova::BURST_OUTER),
        ("BURST_INNER", nova::BURST_INNER),
        ("BURST_SPARKS[0]", nova::BURST_SPARKS[0]),
        ("BURST_SPARKS[1]", nova::BURST_SPARKS[1]),
    ]
}

#[test]
fn test_hazard_singularity_hue_is_far_from_player_nova() {
    // No hazard colour may sit within 30 degrees of any Nova colour.
    for (hn, hc) in hazard_colours() {
        let h = hue_deg(hc).unwrap_or_else(|| panic!("hazard {hn} must have a hue"));
        for (nn, nc) in nova_colours() {
            let n = hue_deg(nc).unwrap_or_else(|| panic!("nova {nn} must have a hue"));
            assert!(
                hue_dist(h, n) >= 30.0,
                "hazard {hn} (hue {h:.1}) is too close to Nova {nn} (hue {n:.1})"
            );
        }
    }

    // The colours that dominate each effect are far apart at a glance.
    let nova_body = hue_deg(nova::ORB_BODY).unwrap();
    let hazard_body = hue_deg(hazard::VORTEX_BODY).unwrap();
    let hazard_rim = hue_deg(hazard::RIM).unwrap();
    assert!(
        hue_dist(hazard_body, nova_body) >= 90.0,
        "hazard body hue {hazard_body:.1} must be >= 90 deg from Nova body hue {nova_body:.1}"
    );
    assert!(
        hue_dist(hazard_rim, nova_body) >= 60.0,
        "hazard rim hue {hazard_rim:.1} must be >= 60 deg from Nova body hue {nova_body:.1}"
    );
}

#[test]
fn test_hazard_palette_is_violet_to_crimson_with_bright_rim() {
    // Idle hazard colours stay inside violet (~255 deg) .. crimson (~345 deg).
    for (name, c) in [
        ("VORTEX_BODY", hazard::VORTEX_BODY),
        ("VORTEX_CORE", hazard::VORTEX_CORE),
        ("RIM", hazard::RIM),
        ("RING_CRIMSON", hazard::RING_CRIMSON),
        ("RING_VIOLET", hazard::RING_VIOLET),
        ("LIGHT", hazard::LIGHT),
    ] {
        let h = hue_deg(c).unwrap();
        assert!(
            (255.0..=345.0).contains(&h),
            "hazard {name} hue {h:.1} must be violet-to-crimson (255..=345)"
        );
    }

    // The rim is the brightest, crispest read: HDR-bright and brighter than the vortex body,
    // with a near-black keyline behind it for contrast against dark violet skies.
    assert!(hazard::RIM.max_element() >= 1.0, "rim must be HDR-bright");
    assert!(
        luminance(hazard::RIM) > luminance(hazard::VORTEX_BODY),
        "rim must out-shine the vortex body"
    );
    assert!(
        luminance(hazard::KEYLINE) < 0.05,
        "keyline must be near-black"
    );
    assert!(hazard::RIM.w >= 0.99, "rim must be fully opaque (crisp)");
    assert!(
        hazard::RIM_THICKNESS_PX >= 1.0 && hazard::RIM_THICKNESS_PX.fract() == 0.0,
        "rim thickness must be a whole number of pixels"
    );
    assert_eq!(
        vfx_mode::CRISP_RING,
        7.0,
        "rim ring uses vfx_energy.wgsl mode 7"
    );
}

#[test]
fn test_outline_team_colours_differ() {
    let player = OutlineTeam::Player.outline();
    let enemy = OutlineTeam::Enemy.outline();
    let boss = OutlineTeam::Boss.outline();

    assert_ne!(player, enemy, "player and enemy outlines must differ");
    assert_ne!(enemy, boss, "boss outline must differ from regular enemies");
    for (name, c) in [("player", player), ("enemy", enemy), ("boss", boss)] {
        assert!(c.w > 0.99, "{name} outline must be enabled and opaque");
    }

    let hp = hue_deg(player).unwrap();
    let he = hue_deg(enemy).unwrap();
    let hb = hue_deg(boss).unwrap();
    assert!(
        (170.0..=205.0).contains(&hp),
        "Levy's outline is cyan, got hue {hp:.1}"
    );
    assert!(
        he <= 40.0,
        "enemy outline is warm red-orange, got hue {he:.1}"
    );
    assert!(hb <= 40.0, "boss outline is warm, got hue {hb:.1}");
    assert!(
        hue_dist(hp, he) >= 120.0,
        "player ({hp:.1}) and enemy ({he:.1}) outline hues must be far apart"
    );
    assert!(
        luminance(boss) > luminance(enemy) * 1.3,
        "boss outline must be a clearly stronger / brighter variant"
    );

    assert_eq!(OutlineTeam::for_enemy(true), OutlineTeam::Boss);
    assert_eq!(OutlineTeam::for_enemy(false), OutlineTeam::Enemy);
}

#[test]
fn test_sprite_lit_uniform_outline_defaults_and_team() {
    // Default = no outline (afterimage ghosts) and the stock rim light, unchanged.
    let stock = SpriteLitUniform::default();
    assert_eq!(stock.outline.w, 0.0, "default sprites draw no outline");
    assert_eq!(stock.rim_tint, outline::STOCK_RIM);
    assert_eq!(outline::STOCK_RIM, Vec4::new(0.46, 0.62, 0.78, 1.0));

    let levy = SpriteLitUniform::default().with_team(OutlineTeam::Player);
    assert_eq!(levy.outline, outline::PLAYER);
    assert!(
        levy.rim_tint.w > stock.rim_tint.w,
        "Levy gets a slightly brighter rim light"
    );

    let foe = SpriteLitUniform::default().with_team(OutlineTeam::Enemy);
    assert_eq!(foe.outline, outline::ENEMY);
    assert_eq!(foe.rim_tint, outline::STOCK_RIM);
    assert_eq!(
        foe.atlas_rect, stock.atlas_rect,
        "with_team only touches outline / rim"
    );
    assert_eq!(foe.tint, stock.tint);
}

#[test]
fn test_sprite_lit_shader_uniform_layout_matches_rust() {
    // The WGSL struct must declare the new fields in the same order as `SpriteLitUniform`.
    let wgsl = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/shaders/sprite_lit.wgsl"
    ))
    .expect("sprite_lit.wgsl must exist");
    let order = [
        "atlas_rect: vec4<f32>",
        "ambient: vec4<f32>",
        "transform_params: vec4<f32>",
        "fx_params: vec4<f32>",
        "tint: vec4<f32>",
        "outline: vec4<f32>",
        "rim_tint: vec4<f32>",
        "lights: array<PointLight2dUniform, 16>",
    ];
    let mut last = 0usize;
    for field in order {
        let pos = wgsl[last..]
            .find(field)
            .map(|p| p + last)
            .unwrap_or_else(|| panic!("sprite_lit.wgsl must declare `{field}` in Rust order"));
        last = pos + field.len();
    }
    assert!(
        wgsl.contains("textureLoad(diffuse_texture"),
        "outline must use exact integer texel fetches (nearest, never filtered)"
    );

    let vfx = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/shaders/vfx_energy.wgsl"
    ))
    .expect("vfx_energy.wgsl must exist");
    assert!(
        vfx.contains("if mode == 7"),
        "vfx_energy.wgsl must implement the crisp rim mode"
    );
}

/// 2026-12 playtest: "Levy looks faded". His dark coat under the stock cool ambient flattened
/// to the backdrop's grey-teal, and a bright cyan line around it read as a see-through hologram.
#[test]
fn test_levy_reads_as_a_solid_figure() {
    use crate::rendering::palette::outline::PLAYER_FILL;

    let stock = SpriteLitUniform::default();
    let levy = SpriteLitUniform::default()
        .with_team(OutlineTeam::Player)
        .with_hero_fill();
    let foe = SpriteLitUniform::default().with_team(OutlineTeam::Enemy);

    let fill = |u: &SpriteLitUniform| luminance(u.ambient) * u.ambient.w;
    assert!(
        fill(&levy) >= fill(&stock) * 4.0,
        "Levy's ambient fill shows his own colours: {:.3} vs stock {:.3}",
        fill(&levy),
        fill(&stock)
    );
    assert!(
        PLAYER_FILL.x >= PLAYER_FILL.z,
        "the fill is warm or neutral, never the stage's cool blue"
    );
    assert_eq!(foe.ambient, stock.ambient, "enemies keep the stock ambient");
    assert_eq!(levy.outline, outline::PLAYER, "the fill leaves the outline alone");

    // The keyline stays cyan (checked above) but darker than the fill-lit body, so it frames
    // him instead of reading as a glowing wireframe.
    assert!(
        luminance(outline::PLAYER) < 0.4,
        "Levy's outline is a dark keyline, got luminance {:.3}",
        luminance(outline::PLAYER)
    );
}

