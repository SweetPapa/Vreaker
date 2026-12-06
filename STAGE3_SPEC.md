# `STAGE3_SPEC.md` — Stage 3: *THE ORBITAL SPIRE*

## 1. Theme, Visual Direction & Contrast Rules

* **Setting:** A sky-piercing 2085 Directorate orbital transit elevator and storm-wracked solar collector arrays high above the clouds.
* **Color Separation Rule (Hard Constraint):** To keep foreground readability razor-sharp at 60+ FPS, strictly separate background and foreground hues:
  * **Far/Mid Parallax Background:** Deep storm-indigo, charcoal cloud banks, muted steel superstructure silhouettes, and distant low-opacity sheet-lightning flashes.
  * **Walkable Platforms & Walls:** High-contrast **brushed titanium + safety-gold hazard trim** with crisp top-edge highlights so every ledge and drop-through catwalk pops immediately.
  * **Interactive Hazards & Volt Elements:** Bright **Electric Violet / White-Hot Core** (arc pylons, wind-tunnel chevrons, rail-boost strips, Vex-9's attacks).

---

## 2. Three New Stage 3 Mechanics (60 Hz Deterministic `FixedUpdate`)

1. **`WindZone` (Updrafts & Crosswinds):**
   * Rectangular trigger volume with a normalized direction vector `(dx, dy)`, force magnitude, and optional cyclic on/off timer (e.g., `2.5s ON / 1.5s OFF` with a `0.5s` visual wind-streak telegraph).
   * **Updrafts** lift Levy smoothly across vertical chasms and extend `Up-B` recovery height; **Crosswinds** push Levy across gaps (rewarding Sonic-speed dashes *with* the wind and tight wall-jumps/air-dashes *against* it).
   * Visuals: Fast-scrolling semi-transparent white/cyan wind streaks inside the volume.

2. **`MagRail` (High-Speed Rail-Boost Strips):**
   * Extended high-velocity electrified floor strips that accelerate Levy to `1.45×` max sprint speed with violet spark trails, letting him launch across massive open-air sky chasms and carry huge Smash knockback into enemies at the landing zone.

3. **`ElevatorShaft` (Rising Combat Lift):**
   * A wide, multi-platform vertical transit platform that rises steadily through Sector 6 while spawning 2 compact waves of aerial/mobile bots (Arc Weavers, Strider Drones, Phantom Interceptors) with open side blast zones—so you can Smash enemies *off the moving elevator* into the storm below.

---

## 3. 8-Sector Blueprint (`assets/levels/stage3_orbital_spire.ldtk`, ~9,600+ px)

Built with a programmatic generator (`tools/generate_stage3_ldtk.py`) and custom art generator (`tools/generate_spire_art.py`) mirroring Stage 1's architecture:

| Sector | Focus & Key Features | Secrets / Checkpoints |
| --- | --- | --- |
| **1. Sky-Dock Apron** | Entry landing pad in the storm; warm-up Strider Drones, first **MagRail** gap jump, and a gentle Updraft introduction. | Lower ledge **Breakable Bulkhead** hiding a Heal Canister + Energy Cores. |
| **2. Solar Array Crossing** | Open-air platforming across tilted solar panels with cyclic **Crosswinds** and 2 Wall Turrets; rewards Buster pokes and timed dash-jumps. | **Checkpoint #1**; **Secret Relic #1/3** (*Weathered Tin Cup*) perched on a high wind-boosted solar mast. |
| **3. Lockdown Arena #1: *THE CAPACITOR DECK*** | 3-platform laser-walled Smash arena with **2 side Updraft vents** (letting players recover high or juggle enemies into the upper blast zone). 2 fast waves. | — |
| **4. Mag-Rail Expressway & Storm Fork** | High-speed MagRail chasm chain splitting into **High Route** (chained Updrafts + aerial Phantom Interceptors) and **Low Route** (enclosed maintenance corridor with Timed Arc Beams + Slag Enforcer). | **Checkpoint #2** (entry); **Secret Relic #2/3** (*Hand-Carved Wooden Horse*) behind a Breakable Vault on the High Route; **Checkpoint #3** + Heal at rejoin. |
| **5. Cyclone Turbine Shaft** | Vertical wall-jump climb through a roaring wind-tunnel shaft; alternating crosswind gusts, moving maintenance lifts, and Arc Weaver snipers. | Energy Core breadcrumb arcs guiding safe updraft timing. |
| **6. The Orbital Ascent (Moving Elevator)** | Signature set-piece: Levy rides a wide **3-platform rising `ElevatorShaft`** up the spire exterior while fighting off 2 brisk waves of bots with open left/right sky blast zones. | **Secret Relic #3/3** (*Worn Leather Journal*) on a side maintenance balcony accessible via jump-off + Up-B near the top; **Checkpoint #4** + Heal on disembark. |
| **7. Lockdown Arena #2: *HIGH-VOLTAGE CONCOURSE*** | High-intensity single elite wave (Phantom Interceptor + Arc Weaver + Slag Enforcer) on a 4-platform arena with twin MagRail edges for explosive knockback finishes. | Full `0%` heal on clear. |
| **8. Spire Summit & Vex-9 Sanctum** | Dramatic storm-lit final runway across a lightning bridge into the open-air **Spire Summit** (3 Smash platforms, open-sky blast zones, storm lightning backdrop) for the rival duel against **VEX-9**. | **Checkpoint #5** + Full Heal Canister before the Summit gate. |

---

## 4. Boss Design: Directorate Ace **VEX-9** (Rival Mirror Match)

Unlike Vulcanus (heavy slow tank) or Borealis (zoning controller), **VEX-9** is a sleek, Levy-sized (`112×112`) high-speed Directorate interceptor who fights like a **Smash Bros. rival**:

* **Silhouette & Palette:** Sleek matte-white and gunmetal exo-frame with a glowing **Electric Violet** visor, twin energy thrusters, and a crackling violet volt-blade.
* **Phase 1 (`100% → 50% HP`):**
  * **Volt Dash-Slash:** `0.40s` violet crouch-flash + horizontal sightline, then a blazing dash across the arena (punishable with **Aegis Counter** or jumping over into a Down-Air spike).
  * **Twin Arc Wave:** Fires 2 rapid horizontal crescent waves (jumpable or blockable).
  * **Aerial Juggle & Recovery:** Vex-9 jumps onto platforms, chases Levy in mid-air with a fast rising slash, and uses a violet thruster recovery if knocked near the edge.
* **Phase 2 (`< 50% HP` — *OVERDRIVE*):**
  * Brief invulnerable power-up burst (`OVERDRIVE ENGAGED!`) surrounded by crackling violet lightning.
  * **Storm Call (Telegraphed Lightning Pillars):** `0.55s` vertical warning beams lock onto 3 arena columns before striking downward—forcing Levy onto the safe platforms.
  * **Triple Blink-Strike:** Rapid 3-point violet afterimage dash combo ending in a heavy finisher with a `0.7s` recovery window so the player gets a big Smash punish.

---

## 5. Campaign Reward: **THE VOLT DIAMOND ASPECT**

Clearing Stage 3 permanently unlocks the **Volt Diamond** (cycled on the fly alongside Rift, Forge, and Stasis):

* **Visuals:** Shifts Levy's gauntlet, saber edge, and afterimage trails to **Electric Violet**.
* **Signature Power — Chain-Lightning Buster:** Charged Buster shots (and Neutral-Special) fire a violet lightning bolt that **arcs to up to 2 nearby enemies within `180 px`** for bonus hitstun and `%` damage.
* **Signature Mobility — Volt Blink (Side-Special):** Replaces Plasma Blitz with an instant short-range electric-violet blink-slash that passes through projectiles and leaves a crackling afterimage.

---

## 6. Dialogue Beats (Compact, Skippable)

* **Stage Start (Mina on Comms):** *"Heads up, Levy—the third signal is two miles straight up on the Orbital Spire. Wind shear's nasty up there, and the Directorate's ace unit Vex-9 runs security."*
* **Relic #2 Pickup (*Hand-Carved Wooden Horse*):** **LEVY:** *"Whittled this for Thomas the winter before... Hold on, kiddo. I'm almost done tearing through these tin cans."*
* **Pre-Boss Intro (Vex-9 — combat paused until finished or skipped):**
  * **VEX-9:** `TARGET IDENTIFIED: TEMPORAL ANOMALY "LEVY." YOUR RIFT SIGNATURE IS IMPRESSIVE—FOR AN OBSOLETE MODEL.`
  * **LEVY:** *"Obsolete? You're the one hiding two miles up in a thunderstorm. Hand over that purple stone."*
  * **VEX-9:** `ANALYZING COMBAT STYLE... MATCHING VELOCITY. LET'S SEE IF THE 1700s CAN KEEP UP.`
