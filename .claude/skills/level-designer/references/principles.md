# Principles and sources

Fifteen principles distilled from published level-design writing, with the sources they came from. Tags like `[YCG-2]` point to the source list at the end; every tagged source was read. Items marked *(heuristic)* are synthesis, not sourced claims.

## 1. Core principles (15)

1. **One idea per level, carried all the way through.** *Why:* a single concept keeps the level teachable and memorable. Hayashida: "you have a clear concept in the beginning, and that's carried through absolutely all the way." `[Hayashida]`
2. **Run each idea through four beats: introduce, develop, twist, conclude.** *Why:* the third beat "throws them for a loop", and the Wonder team wanted "at least one element in each course that would surprise or delight players." `[Hayashida] [Wonder-1]`
3. **The first contact with any new threat happens where failure is cheap.** *Why:* Yacht Club introduces each enemy in a safe, controlled first room, one lesson at a time, then escalates from sleeping or stationary to awake, moving and cramped. `[YCG-2] [Kotaku-SK]`
4. **Teach with geometry, not text.** *Why:* Mega Man X's intro forces the wall jump "at multiple intervals" by putting ledges out of reach, and The Messenger gates each technique behind a "constrained sandbox" that only that technique passes. `[NL-MMX] [Messenger]`
5. **Legibility first; nothing ever hits blind.** *Why:* "The first thing to keep in mind when designing any room is legibility." Enemies should never appear only when they are already hitting you. `[YCG-2]`
6. **Required jumps sit well inside the player's maximum, and near-max gaps are banned.** *Why:* Specter Knight can clear 5 tiles, but challenges rarely ask for more than 3 or 4, and "If you can't jump there, it shouldn't look like you can." `[YCG-5]`
7. **Build in rhythm groups separated by rest spots.** *Why:* rhythm groups are short challenge phrases that end in a cadence. Long action without pauses "is more likely to result in player error", and the rest spot is a natural place for a save point or reward. `[Smith08] [Smith09]`
8. **Ramp up, then cool down, at every scale.** *Why:* "Every moment of gameplay, big or small, is ramping up then cooling down, cyclically." Yasuhara calls it "a constant cycle of 'fear' and 'relief'." `[YCG-2] [Yasuhara]`
9. **Fudge everything slightly in the player's favour.** *Why:* Celeste's coyote time, jump buffering, corner correction and 2 px wall-jump window exist "so that everything is fudged a tiny bit in the player's favor." Bénard counts 30–40 such tricks in Dead Cells. `[Celeste-F] [DC-tricks]`
10. **Combat rooms are flat, bounded, readable and use few enemy types.** *Why:* waist-high geometry interrupts combos. Vossen suggests about three enemy types, with four as the maximum, and The Level Design Book treats one type as a tutorial or rest beat and two as a "regular" encounter. `[Vossen-1] [LDB-enc]`
11. **Hazards are the player's weapon, not the enemy's suicide.** *Why:* knockback into hazards "works very well with moves which put the enemy somewhere", while AI that walks into hazards on its own breaks the illusion. `[Vossen-2]`
12. **Checkpoints close a challenge, are visible, and come with health.** *Why:* checkpoints at the end of a sequence reward completion. Health placed at checkpoints means players never feel "they should jump in a pit", and visible markers "give you something to strive for". `[YCG-2] [YCG-3] [YCG-CP]`
13. **Show the lock before the key, and branch secrets off-axis.** *Why:* if the key comes first, the solution feels accidental. Secret paths head in a different direction from the main path. `[LDB-gates] [YCG-5]`
14. **Bosses examine what the level taught.** *Why:* "do not introduce new mechanics, abilities, or control inputs in the boss fight." Mega Man X's stages are "constructed to train you", and Shovel Knight's Mole Knight stage contains the lava and dirt he uses. `[Birkhead] [YCG-1]`
15. **Measure behaviour, don't trust opinions.** *Why:* Hayashida avoids questionnaires ("We rely more on the appearance of people actually playing"). Valve's death maps exposed a car jump that "lots and lots" of players failed. `[Hayashida] [LDB-play] [Francis]`

---

## 6. Sources (all opened)

- `[Hayashida]` Christian Nutt, "The Structure of Fun: Learning from Super Mario 3D Land's Director", Game Developer: https://www.gamedeveloper.com/design/the-structure-of-fun-learning-from-i-super-mario-3d-land-i-s-director
- `[Wonder-1]` Nintendo, Ask the Developer Vol. 11, Super Mario Bros. Wonder, part 1: https://www.nintendo.com/sg/interview/aqmx/index.html (part 2 at `.../aqmx/02.html` was also read)
- `[Wonder-3]` Same interview, part 3: https://www.nintendo.com/sg/interview/aqmx/03.html
- `[Celeste-F]` Maddy Thorson, "Celeste & Forgiveness": https://maddymakesgames.com/articles/celeste_and_forgiveness/index.html
- `[Celeste-A]` Vice, Celeste Assist Mode: https://www.vice.com/en_us/article/d3w887/celeste-difficulty-assist-mode
- GDC Vault session page (description only), "Level Design Workshop: Designing Celeste": https://gdcvault.com/play/1024307/Level-Design-Workshop-Designing-Celeste
- `[Smith09]` Smith, Treanor, Whitehead and Mateas, "Rhythm-Based Level Generation for 2D Platformers" (FDG 2009): https://expressiveintelligence.github.io/papers/smith-fdg-09.pdf
- `[Smith08]` Smith, Cha and Whitehead, "A Framework for Analysis of 2D Platformer Levels" (Sandbox 2008): https://expressiveintelligence.github.io/papers/smith-sandbox-08.pdf
- `[Dahlskog]` Dahlskog and Togelius, "Patterns and Procedural Content Generation: Revisiting Mario in World 1 Level 1" (2012): http://julian.togelius.com/Dahlskog2012Patterns.pdf
- `[NL-MMX]` Nintendo Life, "Soapbox: Mega Man X's tutorial is the perfect intro": https://nintendolife.com/features/soapbox-mega-man-xs-tutorial-is-the-perfect-intro-to-capcoms-sublime-sub-series
- `[YCG-1]`–`[YCG-5]` Yacht Club Games, "Specter of Torment Level Design Deep Dive" parts 1–5: https://yachtclubgames.com/blog/specter-of-torment-level-design-deep-dive-1-5 , https://www.yachtclubgames.com/blog/specter-of-torment-level-design-deep-dive-2-5 , https://www.yachtclubgames.com/blog/specter-of-torment-level-design-deep-dive-3-5 , https://www.yachtclubgames.com/blog/specter-of-torment-level-design-deep-dive-4-5 , https://www.yachtclubgames.com/blog/specter-of-torment-level-design-deep-dive-5-of-5
- `[YCG-CP]` Yacht Club Games, "Checkpoint Design": https://www.yachtclubgames.com/blog/check-point-design
- `[Kotaku-SK]` Kotaku, "How Shovel Knight's developers modernized NES game design": https://kotaku.com/how-shovel-knights-developers-modernized-nes-game-desig-1829767941
- `[YCG-boss]` Game Developer, "How Yacht Club Games created Shovel Knight's Baz, Mole Knight and King Knight bosses": https://gamedeveloper.com/design/how-yacht-club-games-created-shovel-knight-s-baz-mole-knight-and-king-knight-bosses
- `[Birkhead]` Mike Birkhead, "Tips from a combat designer: The art of boss design": https://www.gamedeveloper.com/design/tips-from-a-combat-designer-the-art-of-boss-design
- `[Stout]` Mike Stout, "Enemy Attacks and Telegraphing": https://www.gamedeveloper.com/design/enemy-attacks-and-telegraphing
- `[Vossen-1]` Bart Vossen, "Level design for melee combat systems": https://gamedeveloper.com/design/level-design-for-melee-combat-systems
- `[Vossen-2]` Bart Vossen, "Incorporating level design in melee combat systems": https://gamedeveloper.com/design/incorporating-level-design-in-melee-combat-systems-
- `[DeadCells]` Sébastien Bénard, "The Level Design of Dead Cells: a hybrid approach": https://deepnight.net/tutorial/the-level-design-of-dead-cells-a-hybrid-approach/
- `[DC-tricks]` 80.lv, "Dead Cells: hidden tricks that make the game feel fair": https://80.lv/articles/dead-cells-hidden-tricks-that-make-the-game-feel-fair
- `[ScrollBack]` Itay Keren, "Scroll Back: The Theory and Practice of Cameras in Side-Scrollers": https://www.gamedeveloper.com/design/scroll-back-the-theory-and-practice-of-cameras-in-side-scrollers
- `[Yasuhara]` "Game Design Psychology: The Full Hirokazu Yasuhara Interview": https://www.gamedeveloper.com/design/game-design-psychology-the-full-hirokazu-yasuhara-interview
- `[Koncewicz]` Radek Koncewicz, "10 Ways in Which Sonic the Hedgehog Wasn't About Speed": https://www.gamedeveloper.com/design/10-ways-in-which-sonic-the-hedgehog-wasn-t-about-speed
- `[Sonic-paths]` Grim in Pink, "A Quick and Dirty Path Analysis of Sonic the Hedgehog": https://griminpink.substack.com/p/a-quick-and-dirty-path-analysis-of
- `[Bauer]` Adrian Bauer, "Sonic 3 & Knuckles: Design Lessons in Transition, Travel and Pantomime": https://gamedeveloper.com/design/sonic-3-knuckles-design-lessons-in-transition-travel-and-pantomime
- `[Francis]` Tom Francis on Valve's Episode Two death maps: https://www.pentadact.com/?p=229
- `[Strahl]` Phil Strahl, "Staples of Game Design, Part II: The Key": https://www.gamedeveloper.com/design/staples-of-game-design-part-ii-the-key
- `[Bycer]` Josh Bycer, "The Foundation of Metroidvania Design": https://www.gamedeveloper.com/design/the-foundation-of-metroidvania-design
- `[Messenger]` Chris Wilson, "How does The Messenger make you a master?": https://www.gamedeveloper.com/design/how-does-the-messenger-make-you-a-master-
- `[SSB-blast]` SmashWiki, "Blast line": https://www.ssbwiki.com/Blast_line
- `[LDB-metrics]` https://book.leveldesignbook.com/process/blockout/metrics · `[LDB-pace]` https://book.leveldesignbook.com/process/preproduction/pacing · `[LDB-way]` https://book.leveldesignbook.com/process/blockout/wayfinding · `[LDB-enc]` https://book.leveldesignbook.com/process/combat/encounter · `[LDB-gates]` https://book.leveldesignbook.com/process/layout/typology/gates · `[LDB-play]` https://book.leveldesignbook.com/process/blockout/playtesting
- Jump math (v0 = 2h/t_h, g = 2h/t_h², usable for retuning the metrics): Amzy Zarcu, "2D Jump Mathematics": https://amzy55.github.io/assets/JumpMechanics/JumpMechanicsPresentation.pdf

**Could not read (nothing in this digest is attributed to them):**
- **Egoraptor's Sequelitis:** the YouTube page had no transcript, and TV Tropes returned 403. Its content is represented only by `[NL-MMX]` and `[Birkhead]`.
- **GMTK videos:** "Super Mario 3D World's 4 Step Level Design" and "Why Does Celeste Feel So Good to Play?". Amara requires a login to see subtitles.
- **GDC talks:** Thorson's "Designing Celeste" and Kyle Pittman's "Building a Better Jump" are video or login-only.
- **Blocked or missing pages:** Medium (maddythorson.medium.com and the "Antepieces / Mega Man X" article) returned 403. Sonic Retro (the SPG camera page and the Whitehead interview) is bot-protected. The Retro Gamer article on PressReader returned 403. The primedpixel "Celeste lessons" page returned 404.
- **Not found:** I found no primary written sources for Hollow Knight, Katana ZERO or Freedom Planet. Their topics are covered here by the other sources.
