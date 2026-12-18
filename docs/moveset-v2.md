# Moveset v2 — Levy

**Status:** gameplay implemented (2026-12-06), with 11 headless tests in `src/tests/moveset_v2.rs`. Dedicated hero clips are being baked; until then each new move plays its fallback clip. Part of P0/P3 in `PRODUCTION_PLAN.md`.

**Where the code lives**
- `src/combat/moveset.rs`: rules, grab and throw state machine, BREAKER ART, the lethal-launch predictor.
- `src/combat/mod.rs`: cancel window, hitstop input buffer, launcher, juggle and stale-move hooks in hit resolution.
- `src/rendering/moveset_fx.rs`: super visuals, screen dim, slow-motion, lethal-hit flash.
- `src/ui/mod.rs`: Breaker Gauge HUD bar and moveset guide rows.

**Goals**
- Deeper melee, with real combos.
- Grabs and throws.
- A super move.
- Hits that read clearly as a poke, a launch or a KO.

**Constraints**
- All gameplay stays inside the deterministic 60 Hz `FixedUpdate`.
- Every new rule has a headless test.

---

## 1. Combo engine

### Hit-confirm cancel
When one of Levy's melee hits connects, a cancel window opens for **0.22 s**. The window starts counting after hitstop ends. While it's open, the attack cooldown is skipped for:
- a **different** move,
- the next jab step,
- any special,
- a grab.

You can't cancel into the move you just used, except for jab steps. A whiff (no hit) never opens the window. This rule turns the existing moves into combo routes without new inputs:
- Jab → Jab → **Up** + Melee: a launcher (Up-tilt).
- Jab → Jab → **Down** + Melee: a sweep (Down-tilt).
- Jab → Jab → Melee: the Breaker Cleave finisher.

### Jump-cancel on launch
A hit from Up-tilt opens the same cancel window for **jump**, so Levy can chase the launched enemy into the air.

*Implementation note:* attacks never lock out jumping in this engine, so this needed no new code.

### Hitstop input buffer
An attack pressed during hitstop is buffered (0.12 s, counted after hitstop ends). Before this change, presses made during the impact freeze were dropped.

### Up-tilt becomes the launcher
- Up-tilt applies a **set** vertical launch (it doesn't scale with %): about 520 px/s up.
- The launch carries 0.70 s of hitstun.
- Grounded, non-boss targets only.

### Air combo (juggle) aerials
Neutral-air and Up-air are the juggle moves. They only behave this way when they hit an **airborne enemy that is already in hitstun**. In that case:
- The enemy gets a small set "pop": about 260 px/s up and 60 px/s along Levy's facing, with 0.5 s of hitstun.
- Levy gets a small air-stall: his vertical speed is raised to at least 120 px/s, so the string stays airborne.

Forward-air, Back-air, Down-air and Up-B stay %-scaled launchers. They act as combo finishers.

### Stale-move decay
Levy's last 6 hits are kept in a queue, Smash-style. Each repeat of the same move in the queue cuts that move's hitstun by 12% and its knockback by 6%. This stops infinite combos and rewards variety. The queue clears once the combo counter decays.

---

## 2. Grab and throws

| Input | Move | Effect |
|---|---|---|
| Guard + Melee (grounded) | **Grab** | Short reach in front. Holds the enemy for 1.2 s plus 0.01 s per % (max 2.5 s). Bosses can't be grabbed: "TOO HEAVY!" |
| Melee while holding | **Pummel** | 2.5% per strike, 0.22 s each |
| Forward while holding | **Frontier Hurl** (F-throw) | The enemy flies as a projectile and hits any other enemy it touches (chain reaction) |
| Back while holding | **Cavalry Suplex** (B-throw) | Turns and slams the enemy behind Levy. The strongest throw for KOs |
| Up while holding | **Skyward Heave** (U-throw) | Set vertical launch, sets up juggles |
| Down while holding | **Anvil Slam** (D-throw) | Ground bounce up into combo range |

**Why grabs matter**
- They beat shields, so the shielded enemies planned for later get a clean counter.
- Throwing enemies into hazards and into each other is a way to show skill.

---

## 3. Breaker Gauge and BREAKER ART (super)

**The gauge** fills from 0 to 100:
- +3.5 per melee hit
- +1.5 per Buster hit
- +12 per enemy KO

It doesn't drain. The HUD bar sits under the % card and pulses when the gauge is full.

**BREAKER ART** costs the full gauge. The input is **Guard + Special**, and it works on the ground or in the air.

**The sequence, about 1.6 s:**
1. Levy is invulnerable for the whole sequence. The screen dims, and a cut-in banner shows the move's name.
2. Levy blinks to up to 5 enemies within 320 px. Each takes 3 slash hits.
3. A final strike launches every target hard (base knockback 520, scale 3.8), followed by a short slow-motion and a KO zoom.

**Bosses** take the damage but not the launch.

**The name and color follow the active Diamond:**

| Diamond | Name |
|---|---|
| Rift | RIFT REQUIEM |
| Forge | FORGE CATACLYSM |
| Stasis | ABSOLUTE ZERO |
| Volt | THUNDERCLAP |
| Core | EVENT HORIZON |

---

## 4. Hit tiers and lethal hits

Each hit is classified as a **Poke**, a **Launch** or a **Lethal** hit, using its knockback and the target's resulting launch speed. Each tier has:
- its own spark size and color,
- its own amount of hitstop (this is the existing scaling),
- its own SFX layer,
- its own amount of screen shake.

**A Lethal hit** is one whose launch will carry the target out of the blast zone. It triggers a Smash-style KO zoom:
- a short slow-motion (time scale 0.35 for 0.25 s),
- a camera punch-in,
- a white-red impact frame.

The slow-motion is a presentation-layer effect. It never changes the simulation tick, so tests stay deterministic.

*Implementation notes:*
- `launch_exits_blast_zone` projects the launch with the same gravity and drag as hitstun physics. It ignores terrain and downward exits.
- The camera punch-in is left out because zooming breaks integer pixel scaling (`CLAUDE.md` rule 5). The shake and impact frame stand in for it.
- Poke and Launch tiers use the existing knockback-scaled sparks, hitstop and shake. Only the Lethal tier is new.

---

## 5. New hero animation clips

These are baked with `tools/combat_anim_author.py` and the sprite baker. Until a clip exists, the game falls back to an existing clip, so gameplay never waits on art.

| Clip key | Frames | Loop | Description | Fallback |
|---|---|---|---|---|
| `n_air` | 6 | no | Rift Wheel: forward somersault, blade extended | `sword_spin` |
| `b_air` | 5 | no | Reverse Heel Cleave: twist and slash behind | `f_air` |
| `u_air` | 6 | no | Overhead Flip Slash: arc over the head | `up_tilt` |
| `grab` | 4 | no | Left Rift Gauntlet lunges out and grabs | `buster` |
| `grab_hold` | 2 | yes | Holding the enemy by the collar, gauntlet glowing | `guard` |
| `pummel` | 3 | no | Pommel strike | `jab` |
| `f_throw` | 6 | no | Spin and hurl forward | `side_special` |
| `b_throw` | 7 | no | Turn and suplex behind | `f_smash` |
| `u_throw` | 6 | no | Heave overhead | `up_smash` |
| `d_throw` | 6 | no | Slam down | `d_air` |
| `breaker_art` | 8 | no | Super: draw stance → blur dash slash → final rising cleave | `sword_spin` |
