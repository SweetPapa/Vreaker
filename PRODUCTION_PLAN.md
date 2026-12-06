# PRODUCTION_PLAN.md — VELOCITY // BREAKER

**Status:** DRAFT for review (2026-12-06). Nothing in this plan has been built yet.
Once approved, this plan sits above the per-stage specs (`SPEC.MD`, `STAGE3_SPEC.md`, `STAGE4_SPEC.md`).
The `CLAUDE.md` rules still apply to every phase: check, test and clippy must pass, then stop for approval.

---

## 1. Where the game stands (audit, 2026-12-06)

### What already works
- **Identity.** The game is a Mega Man X-style action-platformer with Smash-style combat. The 360° Sonic loops have been cut: no level uses `LoopSpline`, although the code is still in `src/physics/loop_spline.rs`. Momentum is still part of the game's flavor through slopes, boost pads, MagRails and the snowmobile, but precision and combat define it.
- **Core feel.** The custom kinematics are in place: slopes, loops, wall-jumps and drop-throughs. Combat is Smash-style, with momentum-scaled knockback and hitstop. The Buster and the five Aspect Diamonds change the moveset. This is the hardest part of the game to get right, and it's fun.
- **A complete loop.** Title → 4 stages → 4 bosses → illustrated ending.
  - The Core Diamond is unlocked by the ending, and a test covers it.
  - There's a save file, stage select, S/A ranks, a speedrun timer and keepsakes.
  - The options menu already has separate music and SFX volume sliders.
- **Pipelines.** A headless Blender sprite baker produces diffuse, normal and emission maps. Textures are generated, each stage has its own music, and there are 28 SFX.
- **Tests.** 119 headless tests pass.

### Gap 1: the story is thin and only appears as comms pop-ups
- The whole campaign has **44 lines of dialogue** (`src/story.rs`): a 3-line intro per stage, 1 line per keepsake, a 4-line boss intro and 1 line after each boss.
- **No prologue.** Levy's arrival and his first meeting with Mina and Barnaby exist only in `docs/story-bible.md`. The player never sees them.
- **The villain shows up too late.** The Architect doesn't speak until Stage 4.
- **The bosses have no personality.** They're the same "UNREGISTERED ORGANIC" robot, and their only reason to be there is that they hold a stone.
- **The allies have no arc.** Between Stage 1 and Stage 4, the only thing that changes is the diamond count.
- **The plot never turns.** It's "collect 4 stones, go home", with no midpoint reveal and no cost.
- **Delivery.** Every line is a comms pop-up shown during play. There are no scenes between stages and no room for a quiet moment.
- **Dialogue is hard-coded** as `&'static str` in Rust, so every writing change needs a recompile.

### Gap 2: levels are built from rectangles on one template
- All four stages come from hard-coded coordinates in Python generators (`tools/generate_*_ldtk.py`). None was laid out in a level editor or shaped by playtesting.
- **No tilesets.** Each stage runs 10,000–20,400 px, and its geometry is just 33–51 `SolidBlock` rectangles plus slopes. That's why the terrain reads as big boxes rather than crafted shapes.
- **Every stage is 1,240 px tall**, about 3.4 screens at 640×360. Each is one long horizontal strip, so vertical sections stay short.
- **Every stage follows the same template:** intro → checkpoint → lockdown arena → high/low fork → vertical climb → set-piece → arena → boss. After Stage 1 the player knows the shape of every stage that follows.
- **Gimmicks are introduced, then used unchanged.** No level develops, twists or combines its idea.
- **Little enemy variety.** Four regular enemy types (LightStriker, HeavyBrawler, ArcaneZoner, ShadowAssassin) plus turrets cover all four biomes.

### Gap 2b: progression and enemy design
- **The Diamonds add combat power but never open new paths.** Nothing in an earlier stage needs a later Diamond to reach it, so replaying a stage only offers a better rank.
- **Nothing pushes the player into melee.** No enemy punishes firing the Buster from across the screen, so the Smash combat pillar is optional.
- **No modes after the campaign.** There's no Boss Rush, no Hard mode and no 1-Stock mode.

### Gap 3: length
The save file records **50 minutes** of playtime for a full clear of all 4 stages, with 11/12 keepsakes and ranks S/A/A/A. That is the developer's time, so a new player will take longer, but this is still roughly a 1-hour game.

### Gap 4: engineering debt that makes each new level expensive
- **Stage-specific code is spread across modules.** `src/rendering/mod.rs` alone has 201 `StageId::` references. Light positions are hard-coded world coordinates for each sector (around `src/rendering/mod.rs:1538`), so moving geometry in a level leaves its lights in the wrong place. Adding a stage means editing the rendering, enemies, UI, lib and story code.
- **Very large files:** `rendering/mod.rs` has 10.3k lines, `lib.rs` 8.6k (mostly tests), `enemies/mod.rs` 6.4k and `ui/mod.rs` 4.6k.
- **The save file is in the wrong place.** It lives at `assets/config/campaign_save.ron`, inside the asset folder. A packaged build, especially a signed macOS app, can't write there, so it has to move to the per-user data directory.
- **No button rebinding.** Players can only pick a layout preset or calibrate the D-Pad.
- **No release or packaging pipeline.**

### Risk right now
- **Uncommitted work.** 55 tracked files have about 31k lines of uncommitted changes. All of Stage 3 and Stage 4 is uncommitted too: levels, sprites, music and specs. The whole snowmobile feature is new and uncommitted.
- **Known bug:** the Stage 2 snowmobile section. It still needs a repro.

---

## 2. What "production quality" means for this game

This is the proposed definition of done. It depends on decisions D1 and D2 (section 5).

1. **Campaign.** 3–5 hours for a first clear, and 15+ hours for players chasing ranks and secrets. The campaign has 10 levels: a Prologue, 4 zones with 2 acts each, and a Final Fortress.
   - Act 1 of each zone focuses on traversal and ends with a miniboss.
   - Act 2 focuses on combat and a set-piece, and ends with the zone's multi-phase boss.
2. **Progression, like Mega Man X's armor upgrades.**
   - Each Diamond grants one new way to move, on top of its combat power. Candidates: an air-dash cancel, a meteor slam that breaks floors, a tether or grapple, a short slow-motion parry.
   - Each stage hides 1–2 secrets (stock upgrades, Buster mods, keepsakes) that can only be reached with a later Diamond, so going back to old stages pays off.
3. **Replay.**
   - Ranks factor in clear time, stocks lost and KO style (launches and environmental KOs score higher).
   - Boss Rush, plus a Hard / 1-Stock mode, unlocked after the campaign. Both need almost no new art.
4. **Feel.**
   - Zero unfair deaths: no falling through platforms and no collision snags.
   - Three clearly different tiers of hit feedback (poke, launch, KO), each with its own sound and visual escalation. Losing a stock has real weight.
5. **Story.**
   - A three-act plot with a midpoint turn and an ending that costs Levy something.
   - Every level has a story reason to exist.
   - The villain is present from the Prologue.
   - Allies and the rival have arcs.
   - Dialogue lives in data files.
6. **Levels.**
   - Tile-based and shaped by hand.
   - Each level is built around one idea, developed over four beats.
   - Each zone has its own structure.
   - Levels are playtested with telemetry, and an automated input replay proves each one can be beaten.
7. **Enemies built around the Smash combat pillar.** Each zone gets 2–3 enemies of its own on top of the core four. Where possible, these are variants of existing AI.
   - Enemies push the player into melee range and into launch decisions:
     - shielded units that have to be launched into walls
     - fliers that can be juggled or spiked into pits
     - heavies that set off chain reactions when slammed into other enemies
   - Enemies are placed around each zone's gimmick, so knocking an enemy into a hazard is a way to show skill. Example: launching an enemy up into inverted spikes during Aegis Prime's gravity flips.
8. **Presentation.**
   - Scenes between levels, with portraits and illustrated panels.
   - A consistent tileset for each biome.
   - An art pass on the key sprites.
   - Voice acting is optional (D4).
9. **Ready-to-ship shell.**
   - Save slots in the per-user data folder.
   - Full button rebinding for gamepad and keyboard.
   - A Relaxed setting with extra stocks and checkpoints.
   - Toggles for screen shake and flashing.
   - Credits.
   - Release builds for macOS and Windows, plus Steam Deck if the game goes to Steam.
   - A locked 60 FPS on target hardware.

---

## 3. Strategy

The order of the work matters more than the list. Three rules:

1. **Write the story first, on paper.** The plot decides what each level is for, which mechanics appear where, and which scenes need art. Writing is cheap. Rebuilding levels to fit a story written later is expensive.
2. **Fix the pipeline before making content.** Ten new levels built the current way (rectangles in Python) would give ten more boxy levels. The tile pipeline, data-driven stages and the scene system come first.
3. **Bring one zone to final quality before the rest.** Rebuild the Prologue and Foundry Acts 1–2 to ship quality. Play them, adjust the quality bar, then apply the same method to the other zones.

### 3.1 Story approach

**What gets written:** `docs/story-bible-v2.md`, then a beat sheet for each level, then scripts in `assets/story/*.ron`.

**Draft story outline (not decided; this is for you to react to):**
- **Theme: holding on versus letting time move.**
  - Levy wants to go back to a moment in his life. The Architect wants to freeze 2085 into perfect order. In a sense, both are trying to stop time.
  - Levy learns that he can go home, but he can't go back to the moment he left.
- **Act I: Prologue and Foundry.**
  - The failed ritual drops Levy into Mina's slum, and the Prologue level doubles as the tutorial.
  - The Architect broadcasts a bounty on the "Rift anomaly", so the villain is present from minute one.
  - Vex-9 shows up early as a hunter. Levy drives it off but doesn't beat it.
- **Act II: Cryo and Spire.**
  - Midpoint reveal: Levy's arrival was no accident. One candidate: the gate needs a living anchor from a stable era, and the Directorate chose Levy.
  - Mina gets a personal stake that ties her to the people who built the gate.
  - The Vex-9 rivalry peaks in the Spire duel, which ends with Vex-9 questioning its orders.
- **Act III: Aegis Prime and the Fortress.**
  - The cost: opening the way home needs the Rift Diamond fused into Levy's chest, and closing the gate behind him decides whether 2085 is saved or stranded.
  - The ending is earned rather than handed out.
  - The 12 keepsakes tell his family's story in fragments, and finding them all unlocks a longer epilogue.

**How the story is shown:**
- Short in-engine scenes at the start and end of each level, using portraits and illustrated panels.
- A hub at Mina's garage between levels, with optional conversations.
- Short mid-level lines stay as comms pop-ups, as they are today.
- Every scene can be skipped.

### 3.2 Level design approach

**Authoring pipeline:**
1. **Level brief.** One page per level covering:
   - the level's one idea and its 4 beats: introduce it safely, develop it, twist or combine it, then test it
   - a pacing chart across the three pillars: speed, precision and combat
   - the signature moment, the secrets and the checkpoint spacing
2. **Tile maps.** Geometry is drawn as 16 px IntGrid tiles: solid, one-way, slope types, hazards and ice.
   - Rooms are written as text maps that compile into LDtk. Text maps are easy for me to write and easy to diff, and you can still open the same `.ldtk` file in the LDtk editor and move tiles by hand.
   - Auto-tile rules apply each biome's tileset.
3. **Rooms.** Each level becomes several LDtk levels (rooms) inside one LDtk world, with camera bounds per room. That allows real vertical shafts, Mega Man-style screens and boss gates.
4. **Preview image.** A script renders each level as one full-map PNG, so we can both review the layout before playing it.
5. **Playtest telemetry.** A debug build logs deaths, damage and time per room to a file. A heatmap is drawn over the preview PNG.
6. **Beatability test.** Record an input run through each level, then replay it headlessly in `cargo test`. The simulation runs at a fixed 60 Hz, so replays are deterministic. Any physics or layout change that breaks a level fails the build.

**Design rules for every level:**
- One idea per level, developed across the whole level (not one idea per sector).
- Every hazard is telegraphed, and nothing hits blind at speed. Speed sections leave clear runway ahead at 640×360; the camera look-ahead already exists to support this.
- The pillars are Mega Man X precision and Smash combat. Speed (slopes, boost pads, rails, vehicles) is a seasoning used between them. No loops.
- Alternate the intensity: fast → precise → fight → breather.
- Checkpoints every 60–90 seconds of play.
- Two routes where it fits: a high route that rewards skill and a safe low route.
- Secrets reward mastery and carry story (the keepsakes).
- Each zone has its own structure, not a reskin of the 8-sector template.

### 3.3 Assets and audio

Use the homelab first. Use assetforge only where it is clearly better than the local tools.

| Need | Tool |
|---|---|
| Biome tilesets (16 px) and parallax layers | ComfyUI on WARLOCK, then palette quantizing and a hand-cleanup script, following the existing `build_*_textures.py` pattern |
| Story panels, portraits and key art | ComfyUI; assetforge (Imagen 4 / Gemini edit) for hero shots if local quality falls short |
| New enemies and boss variants | Existing Blender baker (`tools/sprite_baker/`) |
| Hero art pass (Levy is a small, dark-navy figure on dark backgrounds at 96 px) | Changes to the baker: an outline pass, a rim light and more palette contrast |
| Music: Act 1 / Act 2 variants, hub theme, cutscene stingers | Existing `build_stage*_music.py` flow; Lyria via assetforge if needed |
| Voice (optional, D4) | Orpheus or Kokoro TTS on WARLOCK; test a sample before committing |
| Trailer | Veo via assetforge, plus gameplay capture |

---

## 4. Roadmap

Every phase ends with the CLAUDE.md gates (check, test, clippy) and a stop for your approval.

### P0: Secure and stabilize (small)
- Commit the current work on a branch: Stages 2–4, the snowmobile, music and specs.
- Reproduce and fix the snowmobile bug, and add a regression test.
- Add playtest telemetry, then record a baseline run of all 4 current stages.
- **Feel audit.** Hunt for platform fall-throughs and collision snags, and turn each one into a test. Then make the poke / launch / KO feedback tiers unmistakable, and give losing a stock real weight.

### P1: Story Bible v2 and campaign structure (writing; can overlap P2)
- Settle decisions D1–D3.
- Write `story-bible-v2`, the 10-level campaign map, one beat sheet per level and the cast arcs.
- Design how the Diamonds drive progression: each one's new way to move, which secrets it unlocks in earlier stages, and the miniboss and boss lineup.
- **Exit:** you approve the story and the level list.

### P2: Content pipeline (the largest engineering phase)
- **Data-driven stages.**
  - Each level gets a `StageDef` RON file for its music, palette, parallax, lights, boss and rewards.
  - Remove the per-stage `match` arms from rendering, enemies and UI.
  - Lights and decorations become LDtk entities.
- **Tile-based levels in `src/level/`:** IntGrid collision, auto-tiled visuals and multi-room levels.
- **Level tools:** a compiler from text room maps to LDtk, and the full-level PNG preview renderer.
- **Story data:** a dialogue and scene system that reads `assets/story/*.ron` (scenes, mid-level lines, hub conversations), with hot reload.
- **Tests:** the input-replay harness, plus one beatability test for each existing stage.
- **Cleanup:** split the four largest files along module lines.
- **Exit:** the existing Foundry stage runs through the new pipeline with no gameplay regressions.

### P3: Vertical slice — Prologue plus Foundry Acts 1 and 2 (sets the quality bar)
- Build the Foundry tileset.
- Build the Prologue: a 60-second tutorial in Mina's slum with no text walls. It teaches the Buster, the air-brake and momentum knockback by having the player use them.
- Rebuild Foundry Act 1 and Act 2 from their briefs.
- Add 2 Foundry-specific enemies.
- Add the scenes, the hub and Vulcanus's story beats.
- **Exit:** you playtest the slice. We fix what feels off, then lock the quality bar and the level method.

### P4: Production — Cryo, Spire, Aegis Prime and the Final Fortress
- Apply the P3 method to one zone per sub-phase.
- Each sub-phase ends with its own playtest gate.

### P5: Polish and ship
- Tune difficulty from telemetry.
- Add the Relaxed setting, button rebinding, accessibility toggles and credits.
- Add Boss Rush and Hard / 1-Stock mode, and rework rank scoring.
- Move save slots to the per-user data folder.
- Set up release builds and packaging, and do a performance pass.
- Make the store page assets and trailer (if D1 is Steam).

---

## 5. Decisions needed from you

- **D1 — Release target.** The options are Steam (commercial), itch.io or free, or personal.
  - This sets the polish bar and the packaging work.
  - It also decides whether we need Steam's content survey, which requires disclosing AI-generated assets.
- **D2 — Scope.**
  - **(a) Recommended:** the 10-level structure above (4 zones × 2 acts, plus a Prologue and a Final Fortress). It keeps the five-Diamond story and reuses each biome's art across two acts.
  - **(b) Gemini's suggestion:** 6–8 distinct stages, each a different setting. That gives more variety but costs more art, and the Diamond count in the story has to change.
  - **(c)** Keep the 4 stages and only redesign them.
- **D6 — Stage order.** Linear, or Mega Man-style free choice of the three middle zones?
  - Free choice suits the genre and makes it natural for bosses to be weak to particular Diamonds.
  - It also means story beats must trigger on *how many* Diamonds Levy has, not *which* ones.
- **D3 — Story.**
  - Tone: keep the dry-humored frontier dad against robots? (I'd keep it.)
  - Ending: does Levy go home, and at what cost?
- **D4 — Voice.** Text only, TTS voices from the homelab, or human actors.
- **D5 — Your role in level design.** You hand-edit in the LDtk editor, or I author the levels and you review previews and playtest.
