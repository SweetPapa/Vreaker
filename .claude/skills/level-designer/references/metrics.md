# Metrics

Movement numbers for VELOCITY // BREAKER, from `PhysicsConfig::default()` in
`src/physics/mod.rs`. **Run `python3 tools/level_designer/vbl.py metrics` for the live values**;
it reads the Rust source, so it stays right when the physics is retuned. The tables below were
true when this skill was written.

```
Movement metrics from PhysicsConfig::default() (ballistic; verify in a test room)
  gravity 1180, jump 430, air jump 405, run 250, sprint 540 px/s, coyote 0.09 s
  full jump height        4.9 tiles
  jump + air jump         9.2 tiles
  wall-jump rise          5.0 tiles
  max gap (tiles of air) by rise, at run / sprint:
    rise -4: single  14.8 /  31.9   double  21.8
    rise -2: single  13.9 /  29.9   double  21.1
    rise +0: single  12.8 /  27.6   double  20.3
    rise +1: single  12.2 /  26.3   double  19.8
    rise +2: single  11.5 /  24.8   double  19.4
    rise +3: single  10.6 /  23.0   double  18.9
    rise +4: single   9.5 /  20.6   double  18.4
  design bands: standard gap <= 6, hard 7-8, never 9-11 on the critical path; single-jump ledges <= 3 (4 is hard)
```


The screen is 640x360 at 16 px, which is **40 x 22.5 tiles**. That is the same tile grid per screen as Celeste, which runs at 320x180 with 8 px tiles `[Celeste-F]`, so Celeste-style single-screen rooms map directly onto this game. The player collider is 20x36 px, or 1.25 x 2.25 tiles (`PLAYER_FOOT_HALF_EXTENTS`). The figures below are ballistic arithmetic from the `PhysicsConfig` defaults in `src/physics/mod.rs`, using gravity 1180, jump 430, air jump 405, wall-jump 435, run 250 and sprint 540 px/s, with the jump-cut multiplier at 0.5.

| Metric | px | tiles |
|---|---|---|
| Full jump height | 78 | 4.9 |
| Minimum hop (jump released at once) | 20 | 1.2 |
| Jump, then air jump at the apex | 148 | 9.2 |
| Wall-jump rise | 80 | 5.0 |
| Flat jump distance at run speed (0.73 s airtime) | 182 | 11.4 |
| Flat jump distance at sprint | 394 | 24.6 |
| Jump plus air jump distance at run speed | 302 | 18.9 |
| Longest run-jump onto a ledge 3 tiles up | 148 | 9.2 |
| Time to cross half a screen (320 px), run / sprint | 1.28 s / 0.59 s | — |

These numbers ignore the acceleration ramp, coyote time (0.09 s), the collider width (which adds about one tile to any crossable gap), dash/boost and Up-B. Build a "metrics zoo" test room and treat it as the authority over this table `[LDB-metrics]`.

**Design bands *(heuristic)*.** These are scaled from Shovel Knight's "3–4 of 5 tiles" and Super Mario Bros.' "rarely more than 2 or 3" required tiles out of a 4–10 tile maximum `[YCG-5]`:
- **Standard required gap:** 6 tiles or less at run speed.
- **Hard required gap:** 7–8 tiles.
- **The 9–11 tile band:** never on the critical path. It is only for optional, signposted skill jumps.
- **Single-jump ledges:** 3 tiles or less is comfortable and 4 is hard. Avoid 5. Ledges that need the air jump or a wall-jump should be 6 tiles or more, so they read clearly as "not a single jump."
- **Corridors:** at least 3 tiles tall. A 3-tile ceiling stops the player hopping over a 2-tile enemy, which is the basis of P3 below.
- **Narrow gaps:** a 1-tile gap is narrower than the collider, so real pits should be 2 tiles wide or more. Verify this against the collision code.


## How the solver uses them

`vbl.py` sweeps a 3-tile-tall body along each jump arc, with coyote time, and classes every move
it finds: walk, jump (gap <= 6 and rise <= 3), hard jump (gap <= 8, rise <= 4), double jump,
wall climb (a wall 3 or more tiles tall), sprint jump (needs 8 tiles of runway or a boost pad),
and skill jump (anything else a single jump can just about make). It then finds the easiest route
from `P` to the far end of the last room and reports the hardest move each room requires.

It does **not** model dashes, Up-B (the air-brake gives about 4 more tiles of height), moving
platforms, wind, low gravity or enemies. Treat its verdict as a floor: if it says a route exists,
one does. If a section relies on something it can't see, check it in a playtest and say so in the
room's `notes`.
