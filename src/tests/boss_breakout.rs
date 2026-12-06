//! Boss Super-Armor Breakout telegraph (playtest review: "players combo a boss and get blasted
//! without seeing it coming").
//!
//! The breakout itself still fires at the same threshold (7 rapid hits or 45 damage inside the
//! rolling 1.2 s combo window); what's new is the build-up before it: [`breakout_pressure`]
//! drives a white-gold strain outline + contracting crack ring on the boss, an "ARMOR" meter
//! under the boss HP bar, and a rising tick when the armor goes critical. All headless: pure
//! functions plus the `FixedUpdate` simulation, no GPU or window.

use std::collections::HashSet;

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::{physics_test_app, step_fixed_ticks};
use crate::audio::{
    ARMOR_STRAIN_TICK_GAIN, ARMOR_STRAIN_TICK_MIN_GAP_SECS, SfxGateState, armor_strain_tick_volume,
};
use crate::combat::{Hitbox, Hitstun, Invulnerable, Team};
use crate::enemies::{
    ArmorStrainBand, BOSS_BREAKOUT_DAMAGE, BOSS_BREAKOUT_HITS, BOSS_COMBO_WINDOW_SECS,
    BREAKOUT_CRITICAL_PRESSURE, BREAKOUT_WARNING_PRESSURE, BossArmorStrainEvent, BossState,
    EnemyArchetype, breakout_pressure, spawn_foundry_boss,
};
use crate::physics::{KinematicBody, SolidRect};
use crate::rendering::armor_strain::{armor_strain_look, strain_pulse_hz, strain_ring_diameter};
use crate::rendering::palette::{armor, hazard, outline};
use crate::ui::boss_armor_meter::{
    ARMOR_LABEL, BREAKOUT_LABEL, BREAKOUT_LABEL_SECS, BossArmorMeterState, armor_meter_look,
};

const FOUNDRY_HALF: Vec2 = Vec2::new(20.0, 30.0);

fn boss_with(hits: u32, damage: f32, window: f32) -> BossState {
    let mut boss = BossState::new(-200.0, 200.0);
    boss.combo_hits = hits;
    boss.combo_damage = damage;
    boss.combo_window_timer = window;
    boss
}

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// `(max - min) / max` of the RGB channels: 0 for white / grey, 1 for a pure hue.
fn saturation(c: Vec4) -> f32 {
    let max = c.x.max(c.y).max(c.z);
    let min = c.x.min(c.y).min(c.z);
    if max <= 1e-6 { 0.0 } else { (max - min) / max }
}

fn luminance(c: Vec4) -> f32 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

/// A floor, Levy, and a Vulcanus boss with its spawn invulnerability removed.
fn boss_arena() -> (App, Entity, Entity) {
    let (mut app, player) = physics_test_app(Vec2::new(60.0, 20.0));
    app.world_mut().spawn(SolidRect::from_min_max(
        Vec2::new(-320.0, -24.0),
        Vec2::new(320.0, 0.0),
    ));
    let boss = {
        let mut cmds = app.world_mut().commands();
        let id = spawn_foundry_boss(&mut cmds, Vec2::new(110.0, 44.0), -260.0, 260.0);
        app.world_mut().flush();
        id
    };
    app.world_mut()
        .entity_mut(boss)
        .remove::<Invulnerable>()
        .insert(Hitstun::new(0.65));
    (app, player, boss)
}

/// One rapid combo hit of `damage` on the boss, then two fixed ticks.
fn hit_boss(app: &mut App, player: Entity, boss: Entity, damage: f32) {
    let pos = app.world().get::<KinematicBody>(boss).unwrap().position;
    app.world_mut().spawn((
        Hitbox {
            owner: player,
            team: Team::Player,
            offset: Vec2::ZERO,
            radius: 42.0,
            damage,
            base_kb: 40.0,
            kb_scale: 0.2,
            momentum_mult: 0.0,
            angle_deg: 20.0,
            attacker_speed: 0.0,
            facing: 1.0,
            lifetime: Timer::from_seconds(0.05, TimerMode::Once),
            piercing: true,
            despawn_on_expire: true,
            recoil_bounce_vy: None,
            hit_entities: HashSet::new(),
            is_charged: false,
            min_hitstop_frames: 0,
        },
        Transform::from_xyz(pos.x, pos.y, 0.0),
    ));
    step_fixed_ticks(app, 2);
}

fn boss_state(app: &App, boss: Entity) -> BossState {
    *app.world().get::<BossState>(boss).unwrap()
}

fn shockwave_count(app: &mut App) -> usize {
    app.world_mut()
        .query::<&Name>()
        .iter(app.world())
        .filter(|n| n.as_str() == "BossBreakoutShockwave")
        .count()
}

fn new_strain_events(
    app: &App,
    cursor: &mut MessageCursor<BossArmorStrainEvent>,
) -> Vec<BossArmorStrainEvent> {
    let messages = app.world().resource::<Messages<BossArmorStrainEvent>>();
    cursor.read(messages).copied().collect()
}

// ---------------------------------------------------------------------------------------------
// breakout_pressure (pure)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_breakout_pressure_rises_with_hits_and_damage() {
    assert_eq!(breakout_pressure(&BossState::new(-200.0, 200.0)), 0.0);

    // Hit share: hits / 7.
    let p3 = breakout_pressure(&boss_with(3, 0.0, 1.0));
    let p5 = breakout_pressure(&boss_with(5, 0.0, 1.0));
    assert!(approx(p3, 3.0 / 7.0), "3 hits -> 3/7, got {p3}");
    assert!(p5 > p3, "more hits must mean more pressure");

    // Damage share: damage / 45.
    let d = breakout_pressure(&boss_with(1, 30.0, 1.0));
    assert!(
        approx(d, 30.0 / 45.0),
        "30 dmg in one hit -> 30/45, got {d}"
    );
    assert!(
        breakout_pressure(&boss_with(1, 40.0, 1.0)) > d,
        "more damage must mean more pressure"
    );

    // Whichever share is closer to its threshold wins.
    let mixed = breakout_pressure(&boss_with(2, 36.0, 1.0));
    assert!(approx(mixed, 36.0 / 45.0), "max(2/7, 36/45), got {mixed}");
    let mixed = breakout_pressure(&boss_with(6, 10.0, 1.0));
    assert!(approx(mixed, 6.0 / 7.0), "max(6/7, 10/45), got {mixed}");

    // 1.0 is exactly the breakout threshold, and never more.
    assert!(approx(breakout_pressure(&boss_with(7, 0.0, 1.0)), 1.0));
    assert!(approx(breakout_pressure(&boss_with(0, 45.0, 1.0)), 1.0));
    assert!(approx(breakout_pressure(&boss_with(12, 300.0, 1.0)), 1.0));
}

#[test]
fn test_breakout_pressure_is_zero_once_the_combo_window_expires() {
    // Stale counters with no window left are a dead combo: no telegraph.
    assert_eq!(breakout_pressure(&boss_with(6, 40.0, 0.0)), 0.0);
    assert_eq!(breakout_pressure(&boss_with(6, 40.0, -0.1)), 0.0);
    assert!(breakout_pressure(&boss_with(6, 40.0, 0.01)) > BREAKOUT_CRITICAL_PRESSURE);
}

// Checked at compile time: warning comes first, both before the breakout itself, and the
// critical tick is a cue that sits under the hit sounds.
const _: () = {
    assert!(BREAKOUT_WARNING_PRESSURE > 0.0);
    assert!(BREAKOUT_WARNING_PRESSURE < BREAKOUT_CRITICAL_PRESSURE);
    assert!(BREAKOUT_CRITICAL_PRESSURE < 1.0);
    assert!(ARMOR_STRAIN_TICK_GAIN < 0.6);
};

#[test]
fn test_armor_strain_bands_split_at_the_thresholds() {
    assert_eq!(ArmorStrainBand::from_pressure(0.0), ArmorStrainBand::Calm);
    assert_eq!(ArmorStrainBand::from_pressure(0.49), ArmorStrainBand::Calm);
    assert_eq!(
        ArmorStrainBand::from_pressure(0.5),
        ArmorStrainBand::Warning
    );
    assert_eq!(
        ArmorStrainBand::from_pressure(0.79),
        ArmorStrainBand::Warning
    );
    assert_eq!(
        ArmorStrainBand::from_pressure(0.8),
        ArmorStrainBand::Critical
    );
    assert_eq!(
        ArmorStrainBand::from_pressure(1.0),
        ArmorStrainBand::Critical
    );
    assert!(ArmorStrainBand::Calm < ArmorStrainBand::Warning);
    assert!(ArmorStrainBand::Warning < ArmorStrainBand::Critical);
}

// ---------------------------------------------------------------------------------------------
// Simulation: the telegraph builds before the (unchanged) breakout
// ---------------------------------------------------------------------------------------------

#[test]
fn test_breakout_threshold_is_unchanged() {
    assert_eq!(BOSS_BREAKOUT_HITS, 7);
    assert_eq!(BOSS_BREAKOUT_DAMAGE, 45.0);
    assert_eq!(BOSS_COMBO_WINDOW_SECS, 1.2);
}

#[test]
fn test_rapid_hits_telegraph_warning_then_critical_before_the_breakout() {
    let (mut app, player, boss) = boss_arena();
    let mut cursor = app
        .world()
        .resource::<Messages<BossArmorStrainEvent>>()
        .get_cursor();

    let mut first_warning_hit = None;
    let mut first_critical_hit = None;
    let mut events = Vec::new();
    let mut last_pressure = 0.0;
    for hit in 1..BOSS_BREAKOUT_HITS {
        hit_boss(&mut app, player, boss, 5.0);
        let state = boss_state(&app, boss);
        let pressure = breakout_pressure(&state);
        assert_eq!(
            state.combo_hits, hit,
            "hit {hit} must count toward the combo"
        );
        assert!(
            pressure > last_pressure,
            "pressure must rise on every hit: hit {hit} gave {pressure} after {last_pressure}"
        );
        assert!(
            approx(pressure, hit as f32 / 7.0),
            "5-damage hits: the hit share (hit/7) leads, got {pressure} on hit {hit}"
        );
        last_pressure = pressure;
        let band = ArmorStrainBand::from_pressure(pressure);
        if band >= ArmorStrainBand::Warning && first_warning_hit.is_none() {
            first_warning_hit = Some(hit);
        }
        if band == ArmorStrainBand::Critical && first_critical_hit.is_none() {
            first_critical_hit = Some(hit);
        }
        assert_eq!(
            shockwave_count(&mut app),
            0,
            "no breakout before hit 7 (hit {hit})"
        );
        assert_eq!(
            state.breakout_flash_timer, 0.0,
            "no breakout flash before hit 7"
        );
        events.extend(new_strain_events(&app, &mut cursor));
    }

    assert_eq!(
        first_warning_hit,
        Some(4),
        "4/7 is the first hit in the warning band"
    );
    assert_eq!(
        first_critical_hit,
        Some(6),
        "6/7 is the first hit in the critical band"
    );

    // One message per band step, in order, from the boss, and only before the break.
    let bands: Vec<ArmorStrainBand> = events.iter().map(|e| e.band).collect();
    assert_eq!(
        bands,
        vec![ArmorStrainBand::Warning, ArmorStrainBand::Critical],
        "strain messages: one for warning, one for critical"
    );
    for ev in &events {
        assert_eq!(ev.boss, boss);
        assert!(ev.pressure < 1.0);
        assert_eq!(ArmorStrainBand::from_pressure(ev.pressure), ev.band);
    }

    // The 7th rapid hit still breaks out exactly as before.
    hit_boss(&mut app, player, boss, 5.0);
    let state = boss_state(&app, boss);
    assert!(
        state.breakout_flash_timer > 0.0,
        "the 7th hit must still break out"
    );
    assert_eq!(
        shockwave_count(&mut app),
        1,
        "one BossBreakoutShockwave on the 7th hit"
    );
    assert!(app.world().get::<Hitstun>(boss).is_none());
    assert!(
        app.world()
            .get::<Invulnerable>(boss)
            .is_some_and(Invulnerable::is_active)
    );
    assert_eq!(
        breakout_pressure(&state),
        0.0,
        "the break spends the pressure"
    );
    assert!(
        new_strain_events(&app, &mut cursor).is_empty(),
        "the breaking hit sends no strain message: the breakout is its own cue"
    );
}

#[test]
fn test_heavy_hits_telegraph_and_break_on_the_damage_threshold() {
    let (mut app, player, boss) = boss_arena();

    // 16 damage: 16/45 calm, 32/45 warning, 48/45 breaks (same as before the telegraph).
    hit_boss(&mut app, player, boss, 16.0);
    let p1 = breakout_pressure(&boss_state(&app, boss));
    assert!(approx(p1, 16.0 / 45.0), "damage share leads, got {p1}");
    assert_eq!(ArmorStrainBand::from_pressure(p1), ArmorStrainBand::Calm);

    hit_boss(&mut app, player, boss, 16.0);
    let p2 = breakout_pressure(&boss_state(&app, boss));
    assert!(approx(p2, 32.0 / 45.0), "got {p2}");
    assert_eq!(ArmorStrainBand::from_pressure(p2), ArmorStrainBand::Warning);
    assert_eq!(shockwave_count(&mut app), 0);

    hit_boss(&mut app, player, boss, 16.0);
    assert!(
        boss_state(&app, boss).breakout_flash_timer > 0.0,
        "48 damage breaks out"
    );
    assert_eq!(shockwave_count(&mut app), 1);
}

#[test]
fn test_breakout_pressure_resets_after_the_combo_window_expires() {
    let (mut app, player, boss) = boss_arena();
    for _ in 0..4 {
        hit_boss(&mut app, player, boss, 5.0);
    }
    let warned = breakout_pressure(&boss_state(&app, boss));
    assert_eq!(
        ArmorStrainBand::from_pressure(warned),
        ArmorStrainBand::Warning,
        "4 rapid hits strain the armor"
    );

    // Just inside the window the telegraph holds...
    step_fixed_ticks(&mut app, 60);
    assert!(approx(breakout_pressure(&boss_state(&app, boss)), warned));

    // ...and once the 1.2 s window runs out it drops back to calm.
    step_fixed_ticks(&mut app, 20);
    let state = boss_state(&app, boss);
    assert_eq!(
        breakout_pressure(&state),
        0.0,
        "expired window: no telegraph"
    );
    assert_eq!(
        state.combo_hits, 0,
        "the combo counters reset with the window"
    );

    // A fresh hit starts a fresh combo (1/7), not a continuation.
    hit_boss(&mut app, player, boss, 5.0);
    let fresh = breakout_pressure(&boss_state(&app, boss));
    assert!(approx(fresh, 1.0 / 7.0), "got {fresh}");
}

#[test]
fn test_sim_pressure_drives_the_boss_visual_and_hud_meter() {
    let (mut app, player, boss) = boss_arena();
    let mut looks = Vec::new();
    for _ in 1..BOSS_BREAKOUT_HITS {
        hit_boss(&mut app, player, boss, 5.0);
        let p = breakout_pressure(&boss_state(&app, boss));
        looks.push((
            p,
            armor_strain_look(p, 0.25, EnemyArchetype::FoundryBoss.half_extents()),
            armor_meter_look(p, 0.0, 0.25),
        ));
    }
    for (p, look, meter) in &looks {
        assert_eq!(look.band, ArmorStrainBand::from_pressure(*p));
        assert_eq!(
            meter.band, look.band,
            "HUD meter and boss visual agree on the band"
        );
        assert!(approx(meter.fill_frac, *p), "meter fill follows pressure");
        assert_eq!(look.ring.is_some(), *p >= BREAKOUT_WARNING_PRESSURE);
    }
    assert!(looks[2].1.ring.is_none(), "3 hits: no ring yet");
    assert!(looks[3].1.ring.is_some(), "4 hits: crack ring up");
    assert_eq!(
        looks[5].1.band,
        ArmorStrainBand::Critical,
        "6 hits: critical"
    );
}

// ---------------------------------------------------------------------------------------------
// Boss visual (pure)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_calm_boss_keeps_its_stock_look() {
    for p in [0.0, 0.2, 0.49] {
        let look = armor_strain_look(p, 1.7, FOUNDRY_HALF);
        assert_eq!(look.band, ArmorStrainBand::Calm);
        assert_eq!(look.glow, 0.0);
        assert_eq!(
            look.outline,
            outline::BOSS,
            "calm bosses keep their amber-red outline"
        );
        assert_eq!(look.rim, outline::STOCK_RIM);
        assert!(look.ring.is_none());
    }
}

#[test]
fn test_warning_strain_is_a_steady_white_gold_rim_and_ring() {
    let a = armor_strain_look(0.6, 0.0, FOUNDRY_HALF);
    let b = armor_strain_look(0.6, 0.37, FOUNDRY_HALF);
    assert_eq!(a.band, ArmorStrainBand::Warning);
    assert_eq!(a, b, "the warning band is steady: no pulse");
    assert_eq!(strain_pulse_hz(0.6), 0.0);

    assert!(a.glow > 0.0);
    assert!(
        saturation(a.outline) < saturation(outline::BOSS) - 0.3,
        "strain outline must be much paler than the amber-red boss outline"
    );
    assert!(luminance(a.outline) > luminance(outline::BOSS));
    assert!(a.rim.w > outline::STOCK_RIM.w, "the rim light strengthens");
    let ring = a.ring.expect("warning shows the crack ring");
    assert_eq!(ring.color, armor::RING);

    // Brighter, but still steady, closer to critical.
    let near = armor_strain_look(0.78, 0.0, FOUNDRY_HALF);
    assert!(near.glow > a.glow);
}

#[test]
fn test_critical_strain_pulses_faster_and_brighter_toward_the_break() {
    assert!(strain_pulse_hz(0.8) > 0.0);
    assert!(
        strain_pulse_hz(0.95) > strain_pulse_hz(0.82),
        "faster toward the break"
    );

    // It pulses: the look changes over time.
    let samples: Vec<f32> = (0..40)
        .map(|i| armor_strain_look(0.9, i as f32 * 0.013, FOUNDRY_HALF).glow)
        .collect();
    let lo = samples.iter().copied().fold(f32::MAX, f32::min);
    let hi = samples.iter().copied().fold(f32::MIN, f32::max);
    assert!(
        hi - lo > 0.3,
        "critical glow must visibly pulse ({lo}..{hi})"
    );

    // Never dimmer than the steady warning look; peaks brighter near the break.
    let warning = armor_strain_look(0.79, 0.0, FOUNDRY_HALF).glow;
    assert!(
        lo >= warning - 1e-4,
        "critical never dips below the warning glow"
    );
    let peak = |p: f32| {
        (0..200)
            .map(|i| armor_strain_look(p, i as f32 * 0.004, FOUNDRY_HALF).glow)
            .fold(f32::MIN, f32::max)
    };
    assert!(peak(0.98) > peak(0.81), "brighter peaks toward the break");

    let crit = armor_strain_look(0.9, 0.0, FOUNDRY_HALF);
    let ring = crit.ring.expect("critical keeps the ring");
    let warn_ring = armor_strain_look(0.6, 0.0, FOUNDRY_HALF).ring.unwrap();
    assert!(
        ring.thickness > warn_ring.thickness,
        "the ring thickens at critical"
    );
}

#[test]
fn test_crack_ring_contracts_with_pressure_on_whole_even_pixels() {
    for half in [
        EnemyArchetype::FoundryBoss.half_extents(),
        EnemyArchetype::CryoBoss.half_extents(),
        EnemyArchetype::VoltBoss.half_extents(),
        EnemyArchetype::ArchitectBoss.half_extents(),
    ] {
        let mut last = f32::MAX;
        for i in 0..=10 {
            let p = 0.5 + 0.05 * i as f32;
            let d = strain_ring_diameter(p, half);
            assert_eq!(
                d % 2.0,
                0.0,
                "diameter {d} must be a whole even pixel count"
            );
            assert!(
                d <= last,
                "ring must contract as pressure rises ({d} after {last})"
            );
            last = d;
        }
        let start = strain_ring_diameter(0.5, half);
        let end = strain_ring_diameter(1.0, half);
        let body = 2.0 * half.x.max(half.y);
        assert!(start > end + 20.0, "visible contraction: {start} -> {end}");
        assert!(
            end > body,
            "even at the break the ring stays outside the body ({end} vs {body})"
        );
        let look = armor_strain_look(0.6, 0.0, half);
        assert_eq!(look.ring.unwrap().diameter, strain_ring_diameter(0.6, half));
    }
}

#[test]
fn test_strain_palette_is_not_an_attack_or_hazard_colour() {
    // Attack telegraphs and boss / enemy outlines are saturated reds and oranges; the strain
    // palette is pale white-gold.
    for (name, c) in [
        ("STRAIN", armor::STRAIN),
        ("STRAIN_HOT", armor::STRAIN_HOT),
        ("RING", armor::RING),
    ] {
        assert!(
            saturation(c) <= 0.5,
            "{name} must be pale, saturation {}",
            saturation(c)
        );
        assert!(
            c.x >= c.y && c.y >= c.z,
            "{name} must lean gold (r >= g >= b)"
        );
        assert!(
            saturation(c) < saturation(outline::BOSS) - 0.3
                && saturation(c) < saturation(outline::ENEMY) - 0.3,
            "{name} must not read as a red/orange team outline"
        );
        assert!(
            saturation(c) < saturation(hazard::RIM) - 0.2 || c.y > hazard::RIM.y * 2.0,
            "{name} must not read as the magenta hazard rim"
        );
    }
    // Dark keylines either side keep the ring readable on bright ice and molten arenas alike.
    assert!(luminance(armor::RING_KEYLINE) < 0.1);
    assert!(armor::RING_KEYLINE.w > 0.8);
    assert!(luminance(armor::RING) > 2.0);
    assert!(luminance(armor::STRAIN_HOT) > luminance(armor::STRAIN));
}

// ---------------------------------------------------------------------------------------------
// HUD meter (pure)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_armor_meter_fills_with_pressure() {
    for p in [0.0, 0.25, 0.5, 0.65, 0.8, 0.93, 1.0] {
        let look = armor_meter_look(p, 0.0, 0.3);
        assert!(
            approx(look.fill_frac, p),
            "fill {} for pressure {p}",
            look.fill_frac
        );
        assert_eq!(look.label, ARMOR_LABEL);
        assert_eq!(look.band, ArmorStrainBand::from_pressure(p));
    }
    assert!(
        approx(armor_meter_look(1.7, 0.0, 0.0).fill_frac, 1.0),
        "clamped"
    );
}

#[test]
fn test_armor_meter_is_steady_until_critical_then_blinks_hot() {
    // Calm and warning: steady (always lit).
    for p in [0.2, 0.6] {
        assert!((0..50).all(|i| armor_meter_look(p, 0.0, i as f32 * 0.011).lit));
    }
    let calm = armor_meter_look(0.2, 0.0, 0.0).fill_color.to_srgba();
    let warn = armor_meter_look(0.6, 0.0, 0.0).fill_color.to_srgba();
    assert!(
        warn.red + warn.green + warn.blue > calm.red + calm.green + calm.blue,
        "warning lights the meter up"
    );

    // Critical: blinks...
    let lit: Vec<bool> = (0..50)
        .map(|i| armor_meter_look(0.9, 0.0, i as f32 * 0.011).lit)
        .collect();
    assert!(
        lit.contains(&true) && lit.contains(&false),
        "critical meter must blink"
    );

    // ...and runs hot: amber at the threshold, red at the break.
    let lit_look = |p: f32| {
        (0..50)
            .map(|i| armor_meter_look(p, 0.0, i as f32 * 0.011))
            .find(|l| l.lit)
            .unwrap()
    };
    let amber = lit_look(0.8).fill_color.to_srgba();
    let red = lit_look(0.99).fill_color.to_srgba();
    assert!(
        amber.red > 0.9 && amber.green > 0.5 && amber.blue < 0.3,
        "amber: {amber:?}"
    );
    assert!(red.red > 0.9 && red.green < 0.25, "red: {red:?}");
    assert!(red.green < amber.green, "hotter toward the break");
    assert!(
        warn.blue > amber.blue,
        "critical is no longer the pale warning colour"
    );
}

#[test]
fn test_armor_meter_flashes_breakout_after_a_breakout() {
    let look = armor_meter_look(0.0, 0.5, 0.0);
    assert_eq!(look.label, BREAKOUT_LABEL);
    assert_eq!(look.fill_frac, 1.0);
    let lit: Vec<bool> = (0..50)
        .map(|i| armor_meter_look(0.0, 0.5, i as f32 * 0.011).lit)
        .collect();
    assert!(
        lit.contains(&true) && lit.contains(&false),
        "BREAKOUT! flashes"
    );

    // The hold starts when the boss's breakout flash timer jumps up, then runs out.
    let mut meter = BossArmorMeterState::default();
    assert_eq!(meter.advance(Some(0.0), 0.016), 0.0);
    assert_eq!(meter.advance(Some(0.55), 0.016), BREAKOUT_LABEL_SECS);
    let mut flash = 0.55;
    let mut t = 0.0;
    while t < BREAKOUT_LABEL_SECS - 0.1 {
        flash = (flash - 0.016_f32).max(0.0);
        assert!(
            meter.advance(Some(flash), 0.016) > 0.0,
            "still up at {t:.2}s"
        );
        t += 0.016;
    }
    for _ in 0..20 {
        meter.advance(Some(0.0), 0.016);
    }
    assert_eq!(meter.breakout_hold, 0.0, "the BREAKOUT! label goes away");
    // A boss leaving (defeated / stage switch) clears it at once.
    meter.advance(Some(0.55), 0.016);
    assert_eq!(meter.advance(None, 0.016), 0.0);
}

#[test]
fn test_hud_meter_shows_breakout_from_the_simulation() {
    let (mut app, player, boss) = boss_arena();
    let mut meter = BossArmorMeterState::default();
    for _ in 0..BOSS_BREAKOUT_HITS {
        hit_boss(&mut app, player, boss, 5.0);
        let state = boss_state(&app, boss);
        let hold = meter.advance(Some(state.breakout_flash_timer), 2.0 / 60.0);
        let look = armor_meter_look(breakout_pressure(&state), hold, 0.0);
        if state.breakout_flash_timer > 0.0 {
            assert_eq!(look.label, BREAKOUT_LABEL);
        } else {
            assert_eq!(look.label, ARMOR_LABEL);
        }
    }
    assert_eq!(
        armor_meter_look(0.0, meter.breakout_hold, 0.0).label,
        BREAKOUT_LABEL,
        "the 7th hit breaks out and the meter says so"
    );
}

// ---------------------------------------------------------------------------------------------
// Audio (pure)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_armor_strain_tick_plays_only_into_critical_and_cannot_spam() {
    assert_eq!(armor_strain_tick_volume(ArmorStrainBand::Calm, 1.0), None);
    assert_eq!(
        armor_strain_tick_volume(ArmorStrainBand::Warning, 1.0),
        None
    );
    let v = armor_strain_tick_volume(ArmorStrainBand::Critical, 0.8).unwrap();
    assert!(approx(v, 0.8 * ARMOR_STRAIN_TICK_GAIN));

    let mut gate = SfxGateState::default();
    assert!(gate.try_acquire_spaced("boss_armor_strain", 1.0, ARMOR_STRAIN_TICK_MIN_GAP_SECS));
    assert!(!gate.try_acquire_spaced("boss_armor_strain", 1.2, ARMOR_STRAIN_TICK_MIN_GAP_SECS));
    assert!(!gate.try_acquire_spaced(
        "boss_armor_strain",
        1.0 + ARMOR_STRAIN_TICK_MIN_GAP_SECS - 0.01,
        ARMOR_STRAIN_TICK_MIN_GAP_SECS
    ));
    assert!(gate.try_acquire_spaced(
        "boss_armor_strain",
        1.0 + ARMOR_STRAIN_TICK_MIN_GAP_SECS + 0.01,
        ARMOR_STRAIN_TICK_MIN_GAP_SECS
    ));
    // Its own key: it doesn't block the laser charge it borrows the sound from.
    assert!(gate.try_acquire("boss_laser_charge", 1.7, false));
}
