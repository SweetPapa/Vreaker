---
name: level-designer
description: Design, build, check and iterate VELOCITY // BREAKER levels as text room maps that compile to LDtk. Use whenever the task is to design, draft, rework, critique, extend or playtest-prep a level, stage, act, room, arena, secret or tutorial for this game, or to turn a zone brief or beat sheet into a playable layout. Carries the research-backed design principles, 23 room patterns, movement metrics, pacing templates and the lint/preview workflow.
---

# Level designer

Levels are written as text maps in `levels/<id>.toml`, one `[[room]]` per beat, and compiled by
`tools/level_designer/vbl.py` into `assets/levels/designed/<id>.ldtk`, which the game loads
unchanged. The compiler also solves reachability, lints the design rules and renders a preview.
The user reviews and playtests; you author.

## The loop

1. **Brief.** Read the zone brief (`PRODUCTION_PLAN.md`, `docs/story-bible.md`) and write the
   level's single idea as one sentence. Every room either uses that idea or rests from it.
2. **Beat sheet before geometry.** `python3 tools/level_designer/vbl.py new <id> --act 1|2`
   scaffolds rooms from the pacing template, each with its beat, intensity and target time.
   Adjust the sheet to the brief (`references/pacing.md`) before drawing anything.
3. **Draw rooms from patterns.** Pick a pattern for each room (`references/patterns.md`), check
   jump distances against `vbl.py metrics`, then draw the map. Put the intent in `notes`.
4. **Build.** `python3 tools/level_designer/vbl.py build levels/<id>.toml`. Fix every ERROR.
   Fix each WARN, or, only if it's deliberate, add its code to the room's `allow` with the
   reason in `notes`.
5. **Look at the preview.** Read `levels/previews/<id>.png`. The critical path is coloured by
   the move it needs (green walk/jump, yellow hard, blue double jump, purple wall climb, pink
   sprint, red skill), and the strip underneath is the intensity graph. Check that the path
   goes where you meant it to, that the hardest moves sit in test rooms, and that the graph
   rises and falls.
6. **Prove it loads.** `cargo test --lib level_designer` hydrates every compiled level through
   the game's real loader and checks the spawn, blast zone, checkpoints and boss lockdown.
7. **Hand it over for a playtest.** Give the user the command
   `VB_LEVEL_OVERRIDE=levels/designed/<id>.ldtk VB_LEVEL_OVERRIDE_STAGE=0 cargo run` (slot 0 is
   the Prologue's, which has no stage-specific scripting; pick PROLOGUE on the title screen),
   plus what to watch for in each room. Then stop and wait for their notes. Behaviour beats
   opinion: ask where they died, hesitated or got lost, not whether they liked it.

`vbl.py check <file>` runs the lint alone. `vbl.py show <file> --room N` prints a room with
column and row rulers and each row's world y; use it to read exact positions instead of
counting characters.

## Rules that matter most

- **One idea, four beats.** The arc's beats must appear in order (default introduce, develop,
  twist, test). Lint S4/S5.
- **First contact is cheap.** Every new enemy, hazard and verb first appears where failing costs
  a little health, never a life (P1). Teach with geometry, never text (P3, P4).
- **Clearly reachable or clearly not.** Required gaps are 6 tiles or less, hard ones 7-8, and the
  9-11 band never appears on the critical path. Single-jump ledges are 3 tiles or less (4 is
  hard). Anything that needs the air jump is 6 or more, so it reads as "not a single jump".
- **Rhythm and rest.** Short challenge phrases ending on a wide safe ledge. Never three intense
  rooms (4-5) in a row. Lint P1.
- **Checkpoints close a challenge.** Every 60-90 s of play, on wide floor, with health nearby
  and no threat in the first 6 tiles. Lint C1-C5.
- **Speed is seasoning.** After a boost pad, either keep threats about 34 tiles away or slow the
  player first. Lint V1.
- **Arenas are flat, bounded, readable.** At most 2 enemy types in the first arena and 3
  after it, at least 30 tiles wide, waves spawning in view. Lint A1-A3.
- **Secrets branch off-axis.** Relics sit up or down from the main path, never on it. Lint K1.
- **Bosses examine what the level taught.** No new verbs in a boss fight.

## This game's verbs (what levels can ask for)

Run 250 px/s, sprint 540, jump 4.9 tiles, air jump to 9.2 total, wall-jump, drop-through
one-ways, Up-B air-brake (kills horizontal speed, adds about 4 tiles of height), the Buster
(horizontal shots; disables turrets), melee with momentum knockback (speed adds launch power,
so hitting an enemy at boost speed can send it out of the blast zone), grabs and throws, and the
Breaker Art super. Hazards: spikes, pits (anything that falls leaves the blast zone), turrets,
timed beams, lightning, wind, low gravity, collapsing platforms, mag rails, boost and jump pads.

## Things to know

- **The solver is a planning aid.** It models walking, jumps, double jumps, wall climbs and
  sprint jumps from the real physics constants. It does not model dashes, Up-B, moving
  platforms, wind or enemies, so a section built around those needs a playtest and a line in
  `notes`.
- **Ending a level.** A stage ends when a lockdown with `boss = true` is cleared, so every level
  needs exactly one (the hydration test enforces it). In slots 1-4 the clear also plays that
  slot's boss lines, until levels get their own story data (PRODUCTION_PLAN P2).
- **Story beats are placed, not timed.** A `StoryTrigger` entity (`[[room.entity]]` with
  `fields = { beat = "<id>" }`) plays a comms beat the first time Levy enters it. Put them in
  rooms of intensity 1-2, never mid-fight: players can't read comms while dodging. Beat ids
  are listed in `LEVEL_PLACED_BEATS` (`src/story.rs`); add a new beat there and to its act's
  `dispatches` in `assets/stages/stages.ron`.
- **Room names show on the HUD.** Every room compiles to a `ZoneLabel` with its `name` in
  capitals, so name rooms the way a player would ("Mina's Roof", not "rest 2").
- **Anything else the loader reads** (moving platforms, wind, low-g zones, beams, loops, gravity
  gates) goes in `[[room.entity]]` or a custom `[legend]` character; fields are checked against
  `src/level/mod.rs`. See `references/format.md`.
- **Keep the source and the build in step.** Commit `levels/<id>.toml`, the compiled
  `assets/levels/designed/<id>.ldtk` and `levels/previews/<id>.png` together, and rebuild after
  every edit.

## References

- `references/format.md`: the source format, legend, encounters, custom entities, joining rooms.
- `references/patterns.md`: 23 room patterns sketched in this legend (P1-P23).
- `references/metrics.md`: jump and speed numbers, design bands, what the solver does.
- `references/pacing.md`: Act 1, Act 2 and Prologue beat sheets and intensity rules.
- `references/checklist.md`: the review checklist, and which items the lint automates.
- `references/principles.md`: the 15 principles and the sources behind them.
- `levels/prologue.toml`: a worked example. Each room's `notes` says which pattern it uses.
