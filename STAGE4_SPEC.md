# `STAGE4_SPEC.md` — Stage 4: *AEGIS PRIME (THE TEMPORAL FRACTURE)*

## 1. Visual Identity & The "Two-Eras" Contrast Hook

* **Setting:** The Directorate's pristine ivory, obsidian, and crimson-gold headquarters housing the unstable **Temporal Gate**. Reality is cracking apart—floating chunks of 1700s colonial wood, brick arches, lanterns, and drifting autumn leaves bleed through the sterile 2085 architecture.
* **Strict Visual Readability Rules:**
  * **Far/Mid Parallax Background:** Deep obsidian-violet void torn open by a massive swirling **Crimson-Gold Singularity Portal** in the sky, framed by towering white-and-gold Directorate monoliths and floating ruined 1700s silhouettes (steeples, wagon wheels, autumn trees suspended in zero-G).
  * **Active Platforms (2085 Mode):** Clean alabaster-white and matte-obsidian slabs with sharp **Crimson-Gold** edge trim.
  * **Active Platforms (1700s Rift Mode):** Warm weathered oak beams and cobblestone ledges lit by glowing **amber-cyan temporal runes**.
  * **Inactive Phase Platforms:** Rendered at `22%` opacity with a dashed wireframe outline so the player can always read the *other* era's layout before shifting.

---

## 2. Three Signature Stage 4 Mechanics (60 Hz Deterministic `FixedUpdate`)

1. **`TemporalPhase` (2085 ↔ 1700s Reality Shifting):**
   * Level geometry and hazards can be tagged `PhaseEra::Both`, `PhaseEra::Era2085`, or `PhaseEra::Era1700`. Only `Both` and the currently active `WorldEra` have solid collision.
   * **How Shifting Works:**
     * **Player-Triggered (Primary):** Shooting or slashing a floating **Chrono Bell** (or firing a Charged Shot / pressing Taunt inside a Resonance Zone) snaps the world between `Era2085` and `Era1700` with a crisp `3-frame` chromatic flash and chime SFX.
     * **Pulse Gauntlet (Sector 5):** A rhythmic `3.0s` Temporal Pulse automatically flips the era (with an audible tick-tick-tick countdown and HUD border pulse during the final `0.8s`), turning platforming into a high-speed rhythm puzzle.
   * **Anti-Crush Safety:** If shifting eras causes Levy to overlap a newly solidified block, cleanly eject him toward the nearest open edge rather than trapping or insta-killing him.

2. **`GravityField` (Ceiling Running & Low-G Singularity):**
   * Extend the custom 2D kinematic controller with `gravity_sign: f32` (`+1.0` normal, `-1.0` inverted) and `gravity_scale: f32` (`1.0` normal, `0.48` Low-G Singularity).
   * Crossing a **Gravity Flip Gate** (crimson-gold horizontal energy ribbon) inverts Levy's gravity, flips his sprite vertically, and lets him run on ceilings, wall-jump upside-down shafts, and Meteor-Spike enemies *upward* into ceiling blast zones.
   * Crossing a **Low-G Singularity Zone** drops gravity to `0.48×` for floaty, extended Smash air-combos across shattered floating debris.

3. **`SingularityWell` (Localized Gravity Pull):**
   * Swirling crimson-gold rift orbs placed near arena centers or over chasms that apply a smooth inverse-distance pull force to Levy and enemies within radius `R`—curving Buster shots, slingshotting jumps into massive leaps, and turning Smash knockback trajectories into wild curved arcs.

---

## 3. 8-Sector Blueprint (`assets/levels/stage4_aegis_prime.ldtk`, ~10,400 px)

Built with `tools/generate_stage4_ldtk.py` and `tools/generate_aegis_art.py` following the same deterministic pipeline as Stages 1–3:

| Sector | Focus & Key Features | Secrets / Checkpoints |
| --- | --- | --- |
| **1. The Fractured Atrium** | Grand ivory-and-gold entrance hall visibly split down the middle by 1700s cobblestones and warm lanterns. Introduces **Chrono Bells** to shift between 2085 laser bridges and 1700s timber walkways; warm-up Strider Drones & Arc Weavers. | Lower 1700s-phase **Breakable Bulkhead** hiding a Heal Canister + Energy Cores. |
| **2. Inverted Spire Gallery** | First **Gravity Flip Gate** sequence: sprint across the floor, flip to the ceiling to dodge floor lasers, wall-jump an upside-down shaft, and Smash enemies upward into open ceiling hazards. | **Checkpoint #1**; **Secret Relic #1/3** (*Wife's Wedding Band* — gleaming gold) tucked in a ceiling alcove reachable only while inverted. |
| **3. Lockdown Arena #1: *THE PARADOX CHAMBER*** | A Smash arena with a **Chrono Bell in the center** and a pulsing **Singularity Well**. Shifting between 2085 (3-platform tech layout) and 1700s (2-tier timber bridge + side pillars) lets Levy drop enemies or change spacing mid-combo. 2 elite waves. | — |
| **4. The Dual-Era Highway (Branching Fork)** | High-speed slope + MagRail entry splitting into **High Route (Low-G Singularity Drift)** across shattered 1700s rooftops floating in zero-G, and **Low Route (Inverted Gravity Gauntlet)** with ceiling-running past Slag Enforcers and Wall Turrets. | **Checkpoint #2** (entry); **Secret Relic #2/3** (*Pressed Wildflower from Home*) on a high Low-G spire rooftop; **Checkpoint #3** + Heal at rejoin. |
| **5. Clockwork Rift Ascent** | Vertical switchback climb where an automatic **`3.0s` Temporal Pulse** flips 2085 and 1700s platforms in rhythm. Forces tight, exhilarating jump timing (rewarding Stasis/Volt Diamond mobility without hard-locking other aspects). | Energy Core arcs marking safe landing blocks in each phase. |
| **6. Hall of Echoes (Mini-Gauntlet)** | Short, dramatic corridor featuring a **Gravity Flip Bridge** guarded by one elite pair from every previous biome's style (heavy enforcer + stealth phantom + ranged arcanist) backed by shifting era cover. | **Secret Relic #3/3** (*Levy's Family Homestead Key*) hidden behind a dual-era breakable vault; **Checkpoint #4** + Full Heal. |
| **7. Lockdown Arena #2: *THE SINGULARITY VAULT*** | Zero-G / Low-G Smash Arena surrounded by open 360° crimson-gold blast zones and twin corner Singularity Wells. 1 intense all-star wave where aerial juggles and spikes shine. | Full `0%` heal on clear. |
| **8. The Temporal Gate & Architect's Throne** | Quiet, haunting 400 px walk up an ivory-and-oak staircase as 1700s autumn leaves drift out of the giant swirling **Temporal Gate** ahead—leading into the 3-phase final showdown against **THE ARCHITECT**. | **Checkpoint #5** + Full Heal before the final gate. |

---

## 4. Final Boss: **THE ARCHITECT** (3-Phase Finale)

The supreme AI consciousness of the Directorate, manifesting in a towering (`144×144`), levitating **ivory, obsidian, and crimson-gold seraphic exo-chassis** with the blazing **Core Diamond** suspended inside a halo behind its shoulders.

* **Phase 1 (`100% → 65% HP`) — *SOVEREIGN ORDER*:**
  * **Singularity Pull + Lance Sweep:** Spawns a brief center-arena Singularity Well to yank Levy inward, followed by a `0.45s` telegraphed golden lance arc (punishable with Aegis Counter or Volt Blink).
  * **Orbital Prism Barrage:** Fires sweeping golden beams that leave clean platform safe-spots.
  * **Phase-Snap Platforms:** Periodically shifts the arena between 2085 and 1700s platform layouts (`0.6s` warning chime).
* **Phase 2 (`65% → 25% HP`) — *ECHOES OF 2085*:**
  * Brief invulnerable transition (`"CONVERGING ALL SECTORS."`) that **flips arena gravity upside-down** for `10s` intervals (with a clear `0.7s` golden wave warning before each flip).
  * **Boss Hologram Echoes:** The Architect channels the Directorate's defeated guardians one at a time—spawning a translucent crimson-gold hologram using existing baked sheets (`boss`, `borealis`, `vex9`) to execute a single signature telegraphed attack before vanishing:
    1. *Vulcanus Echo:* Overhead molten slam shockwave.
    2. *Borealis Echo:* Horizontal sweeping cryo beam.
    3. *Vex-9 Echo:* Fast horizontal dash-slash across mid-stage.
* **Phase 3 (`< 25% HP`) — *TEMPORAL BREACH (CLIMAX)*:**
  * The Temporal Gate behind them shatters wide open. Arena drops into **Low-G Singularity** (`0.55×` gravity), 1700s autumn leaves erupt across the screen, and Levy's four Diamonds resonate—granting **OVERDRIVE RESONANCE** (faster Buster charge + glowing golden-cyan aura + `1.25×` Smash knockback).
  * The Architect unleashes rapid golden shockwaves and dual Singularity Wells while taking real Smash knockback. Reducing The Architect to `0 HP` triggers a massive **slow-motion final Smash KO zoom + blast beam** directly into the collapsing singularity.

---

## 5. Campaign Payoff: **CORE DIAMOND ASPECT** & **TRUE ENDING**

* **The 5th Aspect — Core Diamond (Unlocked on Campaign Clear for New Game+ / Stage Replay):**
  * **Visuals:** Shifts Levy's blade, gauntlet, and afterimages to blazing **Crimson-Gold**.
  * **Signature Power — Singularity Nova (Neutral-Special / Charged Buster):** Fires a miniature gravity orb that pulls nearby enemies inward for `0.6s`, then detonates with massive Smash knockback.
  * **Signature Mobility — Gravity Snap (Down-Special Aerial):** Instant meteor drop that spawns a radial golden shockwave pulling grounded enemies up into combo range.
* **Ending Sequence (`AppState::Ending`):**
  * Clean, illustrated/pixel-styled 4-beat epilogue screen (skippable / advanceable with `A`):
    1. All Five Diamonds orbit Levy and stabilize the Temporal Gate into a calm golden doorway.
    2. Mina & Barnaby sign off over crackling comms (*"Go get 'em, 1700s. We'll clean up the rest of 2085 down here."*).
    3. Key-art beat of Levy stepping out of the fading light onto an autumn dirt road at dusk—his coat tattered, the portal closing behind him, lantern light glowing in a wooden farmhouse window ahead.
    4. **CAMPAIGN COMPLETE** summary card showing Total Playtime, Keepsakes Found (`X / 12`), Stage 1–4 Best Ranks, and an unlock banner for **CORE DIAMOND ASPECT** (usable in any stage via Stage Select).

---

## 6. Dialogue Beats (Compact, Skippable)

* **Stage Start (Mina + Barnaby):**
  * **MINA:** *"This is it, Levy—Aegis Prime. Their temporal rig is redlining so hard reality's splitting in half up there."*
  * **BARNABY:** *"Fascinating! Sensors detect 18th-century lumber floating at 1,400 feet! Do watch your gravity, sir!"*
* **Pre-Boss Intro (The Architect — combat paused until finished or skipped):**
  * **ARCHITECT:** `FOUR ASPECTS RECLAIMED BY A RELIC OF FLESH AND IRON. AN IMPROBABLE OUTLIER.`
  * **LEVY:** *"You stole my life for your little machine, and I just walked through fire, ice, and lightning to take it back."*
  * **ARCHITECT:** `TIME BELONGS TO ORDER—NOT TO ONE MAN'S SENTIMENT. STEP INTO THE SINGULARITY AND BE ERASED.`
  * **LEVY:** *"I'm going home to my family. Get out of my doorway."*

---

## 7. Required Headless Unit Tests

* `test_gravity_inversion_flips_jump_and_ceiling_grounding`
* `test_low_g_singularity_scales_fall_acceleration`
* `test_temporal_phase_toggles_collision_and_ejects_safely`
* `test_singularity_well_pulls_entities_deterministically`
* `test_architect_three_phase_transitions_and_echoes`
* `test_core_diamond_unlock_and_campaign_ending_state`
