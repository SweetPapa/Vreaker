# Level source format (`levels/<id>.toml`)

A level is a TOML file: one `[level]` table and a list of `[[room]]` tables. Rooms are text maps
stitched left to right into one world; `vbl.py build` compiles them into an LDtk project at
`assets/levels/designed/<id>.ldtk` that the game's loader reads unchanged.

## World grid

- One map character is one 16 px tile. A screen is 40 x 22.5 tiles (640 x 360).
- Rows are written top-down. The game's +Y is up: map row `i` of a room `h` rows tall sits at
  world row `base_row + (h - 1 - i)`, and world row `r` spans y in `[r*16, r*16+16)`.
- `vbl.py show levels/<id>.toml --room N` prints a room with column and row rulers plus each
  row's world y. Use it whenever you need an exact position.
- Every row of a map must be the same width. The compiler refuses ragged maps and tells you
  which row is off.
- The whole level must stay inside the LDtk frame, world y from -260 to 980 (about rows -16
  to 61). The compiler reports anything outside it.

## `[level]`

| key | meaning |
|---|---|
| `id` | file stem and output name (`assets/levels/designed/<id>.ldtk`) |
| `title` | shown in previews |
| `idea` | the single idea, in one sentence (principle 1) |
| `theme` | biome label (`slum`, `foundry`, `cryo`, `spire`, `aegis`, ...); informational for now |
| `stage_slot` | which slot `VB_LEVEL_OVERRIDE_STAGE` loads it into for playtests. Default `0`, the Prologue slot: it has no stage-specific scripting (no hard-coded checkpoints or boss triggers), so a designed level plays exactly as compiled. `1`-`4` replace a Diamond stage and inherit its scripting |
| `target_minutes` | planned length; the lint compares it with the rooms' `target_secs` |
| `arc` | beats that must appear, in order. Default `["introduce","develop","twist","test"]`; Act 2 uses `["recap","arena","setpiece","boss"]` |
| `base_row` | world row of the first room's bottom map row. Default `-3`, so a first room with 3 floor rows has its floor top at y = 0 |
| `start_col` | world column of the first room's left edge. Default `-20` (x = -320) |

## `[[room]]`

| key | meaning |
|---|---|
| `name` | short label |
| `beat` | `opening introduce develop twist test speed rest arena setpiece calm miniboss boss secret recap` |
| `intensity` | 1-5; drives the pacing graph and lint P1/P2 |
| `target_secs` | median time a first-time player should spend here; checkpoint spacing is checked from it |
| `rise` | tiles this room's `base_row` moves relative to the previous room's (negative = lower). Work it out so floors meet: see "Joining rooms" |
| `notes` | intent, in a sentence or two. Required when `allow` is used |
| `allow` | lint codes this room breaks on purpose, e.g. `["V1"]`. They print as ALLOW instead of WARN. Errors can't be allowed |
| `map` | the room, as a multi-line string (`"""..."""`) |

### Legend

| char | becomes | notes |
|---|---|---|
| `.` or space | air | |
| `#` | `SolidBlock` | merged into large rectangles |
| `I` | icy `SolidBlock` | Mirror-Ice friction |
| `=` | `OneWayPlatform` | top 6 px of the tile; drop-through |
| `/` `\` | `Slope` | chains of slope tiles. One per row, stepping a row each column, is 45 degrees (the walkable limit). Two per row (`//`) is 26.6 degrees, which is kinder at speed. Fill solid under them |
| `^` | `SpikeHazard` | sits on the floor below it; runs are merged |
| `X` | nothing (air) | marks a death pit in the source so readers see it. Pits are just columns with no floor; anything that falls leaves the blast zone |
| `>` `<` | `BoostPad` | right / left, 500 px/s; place on the row above the floor |
| `J` | `JumpPad` | |
| `-` | `MagRail` | |
| `P` | `PlayerSpawn` | exactly one, on the first air row above a floor |
| `C` | `CheckpointBeacon` | numbered left to right; place on a floor |
| `H` / `F` | heal / full heal (`Collectible`) | |
| `o` | energy core | breadcrumbs |
| `K` | secret relic | off the critical path |
| `B` | `BreakableWall` | |
| `T` / `t` | `WallTurret` firing left / right | fires horizontally at its own height every 2.3 s (range 340 px); 7 % damage disables it for a while |
| `s` `b` `a` `m` | `EnemySpawn`: light striker, heavy brawler, shadow assassin, arcane mage | free-roaming enemies, placed on the air row above a floor |
| `1`-`9` | encounter wave spawn slots | wave N's enemies spawn at the `N` markers of this room (see below) |
| `M` | `BossSpawn` marker | visual only |
| `!` | nothing | a designer note: telegraph, story hook, camera cue |

Custom characters: add a `[legend]` table to map a character to any LDtk entity the loader
reads, with fixed fields. `shape` is `tile` (one entity per tile, the default), `run`
(horizontal runs merged) or `merge` (rectangles merged).

```toml
[legend]
"w" = { type = "WindZone", shape = "merge", fields = { dir_x = 1.0, force = 600.0, on_secs = 2.0, off_secs = 1.0 } }
"~" = { type = "CollapsingPlatform", shape = "run" }
```

### `[room.encounter]`: lockdown arenas

```toml
[room.encounter]
title = "SLUM GATEKEEPER"
waves = ["light,light", "heavy,light"]   # one string per wave
boss = true          # clearing it ends the stage (and plays that stage slot's boss lines)
right_gate = false   # default true; false when the room's right wall already closes it
trigger_col = 5      # room column where the gates slam (default 4)
# preset = "smelter_cage"   # alternatively use a preset roster from src/level (no `waves`)
```

Wave N lists its enemies in order. They are matched to the `N` markers in the map, sorted top to
bottom and then left to right, so the count must match. Archetypes: `light heavy assassin mage`
(and the bosses `boss borealis vex9 architect`). The zone covers the whole room. Gates are
280 px tall walls at its left and right edges, so keep the room's ceiling or platforms from
letting the player jump over them.

### `[[room.entity]]`: anything else

Any LDtk entity the loader reads, at a room-local rectangle or point:

```toml
[[room.entity]]
type = "MovingPlatform"
rect = [10, 14, 13, 14]          # [col0, row0, col1, row1], room-local, inclusive, row 0 at the top
fields = { travel_x = 96.0, travel_y = 0.0, speed = 60.0 }

[[room.entity]]
type = "LowGZone"
at = [20, 8]                     # a point (tile center); `size` in px, default 16
size = 48
fields = { gravity_scale = 0.5 }
```

Field names and types are checked against `hydrate_ldtk_entities` in `src/level/mod.rs`, so a
typo is a compile error that lists the fields the loader actually reads.

With `at`, `size` may also be `[width, height]` in px, for a box that must not snap to whole
tiles (still centred on the tile).

#### Lifts (`ElevatorShaft`)

The entity is the deck (width 220 px or more), with its top where the ride starts; `end_y` is
the world y its top stops at, so make it the landing's floor top. Levy rides when he stands on
it. `title`, `wave1` and `wave2` give the ride its own banner and riders (archetype keys separated
by commas, up to three a wave, boarding at 16 % and 56 % of the climb); without them it plays the
Orbital Spire's ambush. Falling off resets an unfinished lift to its dock. The reach solver
carries the route from the dock to the top, but not the fight.

Leave **16 px** between the deck's edge and a landing beside its stop (size the deck in px with
`at` and `size`): Levy standing on the deck's tip then clears the landing's underside on the way
up, and his feet still bridge the gap at the top. Wider gaps drop a creeping player into the
shaft; narrower ones catch a rider's head. `levels/foundry_act2.toml` room 7 is the example.

```toml
[[room.entity]]
type = "ElevatorShaft"
at = [12, 36]
size = [272, 16]
fields = { shaft_id = 1, end_y = 448.0, speed = 20.0, title = "CORE LIFT", wave1 = "light,light", wave2 = "heavy,assassin,light" }
```

#### Rift Gate pairs

Two `RiftGate`s with the same `link_id` form a portal pair: entering one pulls Levy in (0.2 s)
and fires him out of the other. Each gate's `exit_angle_deg` (counter-clockwise from +X, so 90 is
straight up) and `exit_speed` apply when he comes **out** of that gate. Only Levy uses them;
enemies walk through. Hitstun keeps him out of every gate until he recovers, so a knockback never
flings him through one; once he is pulled in, the trip's i-frames win.

**Make progression pairs one-way.** Set `exit_only = true` on the gate Levy should come out of.
The other gate is then the entry: a swirling portal that takes him (any touch counts, dashes
included) and shows no exit arrows. The `exit_only` gate is a compact, still, mint arrival ring
with no swirl and no pull: touching it, standing in it or dashing through it does nothing. After
a one-way trip no gate takes him for 0.6 s.

```toml
[[room.entity]]
type = "RiftGate"
at = [6, 12]                  # gate center; the box defaults to the 48 px capture disc
fields = { link_id = 1, exit_angle_deg = 90.0, exit_speed = 560.0 }   # optional: radius = 24.0
[[room.entity]]
type = "RiftGate"
at = [30, 20]
fields = { link_id = 1, exit_angle_deg = 0.0, exit_speed = 300.0, exit_only = true, radius = 16.0 }
```

A pair with neither gate `exit_only` is two-way. Keep that for optional loops where both
directions are wanted. Two-way gates are deliberately harder to trigger: Levy's center has to be
inside the disc while he is not moving away from it and not dashing (Plasma Blitz, air or ground
dodge), so a graze or a dash past does nothing. After a trip he faces away from the gate he went
in, no gate takes him for 1.5 s, and the gate he came out of ignores him until he has left it.

The compiler rejects:
- a `link_id` without exactly two gates;
- a pair with both gates `exit_only` (neither would ever teleport);
- a gate buried in solid tiles;
- an exit point (where Levy's body is placed) inside solid tiles, checked only for gates he can
  come out of. A one-way entry's `exit_angle_deg` is never used.

The reach solver doesn't model the trip, so playtest each trip and check that:
- every exit lands on a floor he can walk, hop or drop away from;
- holding a direction after landing doesn't carry him back into the entry (add a wall or a
  one-way canopy over the entry if it does);
- a dead-end cache has a way back down;
- no exit sits just past a checkpoint, facing back the way he came;
- no pair carries him past a lockdown room.

## Joining rooms

Rooms are stitched left to right and floors have to meet. If room A's floor top is at map row
`a` of an `hA`-row room, its world row is `baseA + (hA - 1 - a)`. Pick room B's `rise` so that
`baseB + (hB - 1 - b)` equals that, where `b` is B's floor-top map row. `vbl.py show` prints
world y per row, which is the quickest way to check.

## Generated entities

- `BlastZone`: the content bounds plus margins (96 px at the sides, 140 below, 420 above),
  clamped to the LDtk frame. It is centred on the boss arena when there is one.
- Encounter rectangles, checkpoint ids and enemy positions are all derived from the map.
