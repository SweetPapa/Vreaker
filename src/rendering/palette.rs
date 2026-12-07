//! Readability palette: the one named home for colours that must never be confused in play.
//!
//! * [`hazard`]: environmental and boss gravity wells (Stage 4 `SingularityWell` orbs and
//!   THE ARCHITECT's center / twin / Phase 3 singularities) are deep violet-to-crimson with a
//!   crisp, bright magenta rim ring, so they read as "danger zone" at a glance.
//! * [`rift`]: paired Rift Gate portals (Levy's movement tech) are cyan with a gold rim and a
//!   bright core, so they never read as a violet / magenta hazard.
//! * [`nova`]: Levy's own Core Diamond **Singularity Nova** keeps its crimson-orange / gold
//!   palette, so the player's attack never looks like a hazard.
//! * [`outline`]: team colours for the crisp 1-texel silhouette outline drawn by
//!   `sprite_lit.wgsl` around every character sprite.
//!
//! All `Vec4` values are linear HDR RGBA (`a` = opacity), matching `VfxEnergyUniform` colours.

use bevy::prelude::*;

/// Converts a linear HDR RGBA palette entry into a sprite [`Color`].
pub fn linear_color(rgba: Vec4) -> Color {
    Color::linear_rgba(rgba.x, rgba.y, rgba.z, rgba.w)
}

/// Converts a linear HDR RGBA palette entry into a [`LinearRgba`] light colour (alpha forced to 1).
pub fn linear_light(rgba: Vec4) -> LinearRgba {
    LinearRgba::new(rgba.x, rgba.y, rgba.z, 1.0)
}

/// Hazard singularity / gravity-well palette (environment and bosses, never the player).
pub mod hazard {
    use bevy::prelude::*;

    /// Deep violet accretion body of the swirling vortex (`VfxEnergyUniform::color_a`).
    pub const VORTEX_BODY: Vec4 = Vec4::new(2.9, 0.30, 5.6, 0.90);
    /// Crimson-magenta inner swirl and core highlight (`VfxEnergyUniform::color_b`).
    pub const VORTEX_CORE: Vec4 = Vec4::new(5.4, 0.30, 2.4, 1.0);
    /// Crisp, bright outer rim ring: the "danger zone" edge.
    pub const RIM: Vec4 = Vec4::new(4.6, 1.1, 4.4, 1.0);
    /// Rim colour while a struck orb flares (Levy's Rift Overcharge cyan = "you activated it").
    pub const RIM_FLARE: Vec4 = Vec4::new(1.2, 5.4, 6.4, 1.0);
    /// One-pixel dark keyline on both sides of the rim so it pops off dark violet skies.
    pub const KEYLINE: Vec4 = Vec4::new(0.03, 0.0, 0.06, 0.92);
    /// Rim ring thickness in world pixels (the keylines add one pixel each side).
    pub const RIM_THICKNESS_PX: f32 = 2.0;
    /// Near-black violet event-horizon core (sRGB sprite colour).
    pub const EVENT_HORIZON: Color = Color::srgba(0.04, 0.01, 0.07, 0.96);

    /// Orbiting shard ring, inner ring (`ring_idx == 0`).
    pub const RING_CRIMSON: Vec4 = Vec4::new(5.6, 0.45, 2.4, 0.74);
    /// Orbiting shard rings, outer rings.
    pub const RING_VIOLET: Vec4 = Vec4::new(3.2, 0.55, 6.0, 0.58);
    /// Orbiting shard rings while an orb surges its pull on enemies.
    pub const RING_SURGE: Vec4 = Vec4::new(6.0, 1.2, 5.4, 0.84);
    /// Outer shard rings while a struck orb flares (inner ring uses [`RIM`]).
    pub const RING_FLARE_CYAN: Vec4 = Vec4::new(0.85, 5.2, 6.0, 0.88);

    /// Idle 2D point light colour.
    pub const LIGHT: Vec4 = Vec4::new(0.70, 0.22, 1.0, 1.0);
    /// Point light while surging (pulses toward [`LIGHT_HOT`]).
    pub const LIGHT_SURGE: Vec4 = Vec4::new(0.82, 0.26, 1.0, 1.0);
    /// Hot magenta-white light peak during a flare / surge pulse.
    pub const LIGHT_HOT: Vec4 = Vec4::new(1.0, 0.62, 1.0, 1.0);

    /// Boss singularity cast sparks (`MovementFxKind::SingularityPulse`), alternating.
    pub const PULSE_SPARKS: [Vec4; 2] = [
        Vec4::new(5.4, 0.40, 2.6, 1.0),
        Vec4::new(3.4, 0.55, 6.0, 1.0),
    ];
}

/// Paired **Rift Gate** portal palette (Levy's movement tech, never a hazard): a cyan swirl with
/// a bright gold-white core and a crisp gold rim. Nothing here is violet or magenta, so a gate can
/// never be mistaken for a [`hazard`] singularity, whose core is near-black and rim magenta.
pub mod rift {
    use bevy::prelude::*;

    /// Swirling cyan portal body (`VfxEnergyUniform::color_a`).
    pub const VORTEX_BODY: Vec4 = Vec4::new(0.20, 3.4, 4.6, 0.88);
    /// Gold-white core highlight of the swirl (`VfxEnergyUniform::color_b`).
    pub const VORTEX_CORE: Vec4 = Vec4::new(5.6, 4.7, 1.9, 1.0);
    /// Crisp gold rim ring.
    pub const RIM: Vec4 = Vec4::new(5.0, 3.7, 0.85, 1.0);
    /// Rim while the gate swallows or fires Levy.
    pub const RIM_FLASH: Vec4 = Vec4::new(4.6, 6.0, 6.4, 1.0);
    /// One-pixel dark keyline on both sides of the rim.
    pub const KEYLINE: Vec4 = Vec4::new(0.0, 0.03, 0.06, 0.92);
    /// Rim ring thickness in world pixels (the keylines add one pixel each side).
    pub const RIM_THICKNESS_PX: f32 = 2.0;
    /// Bright open-portal core (sRGB sprite colour); a hazard well's core is near-black.
    pub const CORE: Color = Color::srgba(1.0, 0.95, 0.78, 0.95);
    /// Chevrons marching out of the rim on the exit side.
    pub const CHEVRON: Vec4 = Vec4::new(5.4, 4.6, 1.6, 1.0);
    /// Faint dotted tether between the two gates of a pair.
    pub const TETHER: Vec4 = Vec4::new(0.35, 2.4, 3.2, 0.30);
    /// The bright pulse that runs along the tether.
    pub const TETHER_PULSE: Vec4 = Vec4::new(3.6, 4.4, 3.0, 0.85);
    /// 2D point light colour.
    pub const LIGHT: Vec4 = Vec4::new(0.30, 0.90, 1.0, 1.0);
    /// Enter / exit burst sparks, alternating cyan and gold.
    pub const SPARKS: [Vec4; 2] = [
        Vec4::new(0.45, 4.6, 5.8, 1.0),
        Vec4::new(5.6, 4.4, 1.2, 1.0),
    ];

    /// The arrival ring of a one-way pair (the `exit_only` gate): a compact, hollow, still mint
    /// receptor ring with no swirl, no core and no gold, so it never reads as a portal that will
    /// take Levy anywhere.
    pub const EXIT_RING: Vec4 = Vec4::new(0.85, 5.2, 2.5, 1.0);
    /// Thin inner ring of the arrival ring.
    pub const EXIT_RING_INNER: Vec4 = Vec4::new(2.2, 5.4, 4.0, 0.7);
    /// Arrival ring while Levy is fired out of it.
    pub const EXIT_RING_FLASH: Vec4 = Vec4::new(4.2, 6.4, 5.0, 1.0);
    /// Chevrons marching out of the arrival ring along its launch direction.
    pub const EXIT_CHEVRON: Vec4 = Vec4::new(1.3, 5.4, 2.8, 1.0);
    /// 2D point light of the arrival ring (dimmer than an entry's).
    pub const EXIT_LIGHT: Vec4 = Vec4::new(0.35, 1.0, 0.6, 1.0);
}

/// Levy's Core Diamond **Singularity Nova** palette (player attack: stays orange / gold).
pub mod nova {
    use bevy::prelude::*;

    /// Swirling orb body (`VfxEnergyUniform::color_a`).
    pub const ORB_BODY: Vec4 = Vec4::new(5.8, 1.35, 0.42, 0.96);
    /// Orb core highlight (`VfxEnergyUniform::color_b`).
    pub const ORB_CORE: Vec4 = Vec4::new(6.0, 4.8, 1.8, 1.0);
    /// Dark orb nucleus (sRGB sprite colour).
    pub const NUCLEUS: Color = Color::srgba(0.06, 0.01, 0.08, 0.95);
    /// Orb point light.
    pub const LIGHT: Vec4 = Vec4::new(1.0, 0.40, 0.20, 1.0);
    /// Detonation outer shockwave ring.
    pub const BURST_OUTER: Vec4 = Vec4::new(5.8, 1.45, 0.45, 1.0);
    /// Detonation inner shockwave ring.
    pub const BURST_INNER: Vec4 = Vec4::new(6.0, 4.6, 1.4, 1.0);
    /// Detonation sparks, alternating crimson-orange / gold.
    pub const BURST_SPARKS: [Vec4; 2] = [
        Vec4::new(5.8, 1.5, 0.45, 1.0),
        Vec4::new(6.0, 4.5, 1.2, 1.0),
    ];
}

/// Boss Super-Armor **strain** telegraph (the build-up to a Combo-Breakout): pale white-gold,
/// the colour of the breakout flash it leads into. Deliberately desaturated so it never reads
/// as the saturated red / orange attack telegraphs or the amber-red boss outline.
pub mod armor {
    use bevy::prelude::*;

    /// Boss outline / rim while the armor strains (warning band, steady). About as luminous
    /// as the stock boss outline: only the hue changes. Brighter outlines bloom a pale haze over
    /// the whole sprite and the boss reads as a translucent hologram (seen in capture).
    pub const STRAIN: Vec4 = Vec4::new(0.95, 0.84, 0.55, 1.0);
    /// Peak of the critical pulse (brighter, whiter; only ever a brief throb).
    pub const STRAIN_HOT: Vec4 = Vec4::new(1.35, 1.2, 0.82, 1.0);
    /// Contracting crack ring around the boss (`VfxEnergyUniform::color_a`).
    pub const RING: Vec4 = Vec4::new(4.2, 3.7, 2.3, 0.95);
    /// One-pixel dark keyline on both sides of the crack ring, so it reads on every arena.
    pub const RING_KEYLINE: Vec4 = Vec4::new(0.05, 0.03, 0.0, 0.92);
    /// Crack ring thickness in world pixels (warning band; one more at critical).
    pub const RING_THICKNESS_PX: f32 = 2.0;
}

/// Team colours for the 1-texel character silhouette outline (`SpriteLitUniform::outline`)
/// and the Fresnel rim light (`SpriteLitUniform::rim_tint`).
pub mod outline {
    use bevy::prelude::*;

    /// Levy: a dark cyan keyline, matching his saber and Rift cyan. Kept dark on purpose: a
    /// bright line around his dark coat read as a wireframe hologram (2026-12 playtest: "Levy
    /// looks faded"). It separates him from dark stages without outshining his own colours.
    pub const PLAYER: Vec4 = Vec4::new(0.17, 0.36, 0.39, 1.0);
    /// Levy's ambient fill (`rgb` colour, `a` strength): a warm key that shows his true colours
    /// (steel-navy coat, brown boots, skin). Under the stock cool ambient his dark art flattened
    /// to the backdrop's grey-teal and he read as see-through. Enemies keep the stock ambient.
    pub const PLAYER_FILL: Vec4 = Vec4::new(1.0, 0.94, 0.88, 0.80);
    /// Regular enemies: warm red-orange.
    pub const ENEMY: Vec4 = Vec4::new(1.25, 0.34, 0.10, 1.0);
    /// Bosses (and their clones / hologram echoes): stronger, brighter amber-red.
    pub const BOSS: Vec4 = Vec4::new(1.9, 0.46, 0.10, 1.0);
    /// No outline (afterimages, untagged sprites).
    pub const NONE: Vec4 = Vec4::ZERO;

    /// Stock cool-silver Fresnel rim light (`rgb`) at stock strength (`a = 1.0`).
    pub const STOCK_RIM: Vec4 = Vec4::new(0.46, 0.62, 0.78, 1.0);
    /// Levy's slightly brighter, cyan-leaning rim light.
    pub const PLAYER_RIM: Vec4 = Vec4::new(0.56, 0.86, 1.0, 1.2);
}

/// Which side a lit character sprite is on, which picks its outline and rim colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineTeam {
    /// Levy.
    Player,
    /// Regular enemy fighters.
    Enemy,
    /// Bosses, plus boss clones and hologram echoes.
    Boss,
}

impl OutlineTeam {
    /// Picks [`OutlineTeam::Boss`] or [`OutlineTeam::Enemy`] for an enemy fighter.
    pub fn for_enemy(is_boss: bool) -> Self {
        if is_boss { Self::Boss } else { Self::Enemy }
    }

    /// Outline colour (`rgb`, linear) and opacity (`a`).
    pub fn outline(self) -> Vec4 {
        match self {
            Self::Player => outline::PLAYER,
            Self::Enemy => outline::ENEMY,
            Self::Boss => outline::BOSS,
        }
    }

    /// Fresnel rim light colour (`rgb`) and strength multiplier (`a`).
    pub fn rim(self) -> Vec4 {
        match self {
            Self::Player => outline::PLAYER_RIM,
            Self::Enemy | Self::Boss => outline::STOCK_RIM,
        }
    }
}
