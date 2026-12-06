# Pattern catalog

Twenty-three reusable room patterns, sketched in this project's legend (see `format.md`), so a
sketch can be pasted into a map and adjusted. Source tags refer to `principles.md`. "Lint" names
the rule in `vbl.py` that checks the pattern, where there is one.

Legend reminder: `#` solid, `=` one-way, `^` spikes, `X` death-pit marker (air), `>` boost pad,
`P` spawn, `C` checkpoint, `H` heal, `o` core, `K` relic, `B` breakable, `T` turret firing left,
`s` light, `b` heavy, `a` assassin, `m` mage, `1`-`9` wave slots, `!` note.

---

### P1. Safe Introduction
A new hazard, enemy or verb appears first where a mistake costs a little health and never a
life. It comes back later with real stakes.
*When:* the first use of every enemy, hazard and verb in a level.
```
first contact (cheap)            later (costly)
P.....s..............C           P......s.s.......s.....
#########^^###########           #######.......####...##
######################           #######^^^^^^^####XXX##
```
`[YCG-2] [Kotaku-SK]`

### P2. Four-Beat Arc
Spread the level's idea over four beats: introduce, develop, twist, test. Leave space between
the twist and the test. Set `arc` in `[level]`; lint S4/S5 check it.
`[Hayashida] [LDB-pace] [Wonder-1]`

### P3. Ceiling Blocks the Wrong Answer
A low ceiling stops the player jumping over an enemy or hazard they're meant to deal with.
*When:* forcing engagement with a newly introduced enemy or verb.
```
#########################
#........................
#.........###############
P..........s.............
#########################
```
The ceiling is 3 tiles above the floor: room for Levy, not for hopping a 2-tile enemy. `[YCG-2]`

### P4. Forced-Verb Pit
The floor drops the player into a shaft whose only exit uses the new verb (wall-jump, air jump).
The bottom is safe the first time.
```
####....######
P.......######
####....######
####....######
####....######
##############   safe floor on first use; spikes in a later shaft
```
`[NL-MMX] [Messenger]`. The solver counts wall climbs (purple in the preview).

### P5. Rhythm Group + Rest Ledge
5-20 s of jumps with a defined beat (regular, swung or irregular), ending on a wider safe
platform. Vary length, density and beat type between groups.
```
.......o.......o...........o..............
P####.....##.......##..........##....####C
#####XXXXX##XXXXXXX##XXXXXXXXXX##XXXX#####
```
`[Smith09] [Smith08]`

### P6. Gap With Enemy Above
An enemy covers a gap, so the jump and the fight overlap. *When:* develop beat, once both have
been taught separately. This game has no flyers yet: use a mage `m` on a ledge past the gap, or
a turret.
```
...............m
...........#####
P######....#####
#######XXXX#####
```
`[Dahlskog]`

### P7. Breadcrumb Arc and Safe-Drop Marker
Cores trace the ideal arc, with one at the apex. A core at the bottom of a drop says the drop is
safe. Over death pits, give no pickups (and let the art fade to black).
```
....o..o....        ...P......
..o......o..        ###.......#
P#........##        ###...o...#
##XXXXXXXX##        ###########
```
Thin the breadcrumbs out as the game goes on. `[Smith09] [YCG-3] [YCG-4]`

### P8. Clearly Reachable or Clearly Not
Gaps and ledges are either comfortably makeable or obviously impossible. Never near the limit
on the critical path. Lint R4 and R7 flag skill jumps and the 9-11 tile band.
```
P#####......####        P####..............####
######XXXXXX####        #####XXXXXXXXXXXXXX####
 6 tiles: fine                 14 tiles: clearly needs another tool
```
`[YCG-5]`

### P9. Offbeat Hazard Timing
Timed hazards in sync, plus a second set in opposite phase, give the player an offbeat to read.
Timed elements start in their ideal state when the player enters. Use `[[room.entity]]` with
`TimedHazardBeam` (`phase`) or `LightningStrikeHazard`.
`[YCG-5] [YCG-4]`

### P10. Speed Runway into Stop
A boost pad or slope feeds a long clear runway. An upslope or long flat landing bleeds off speed
before any precision section. At sprint half a screen passes in 0.59 s, so hazards on a speed
stretch must be about 34 tiles ahead or sit after the slow-down. Lint V1 checks it.
```
..........................................=..=...
P>>......................//####................C
#########################//#####XXXXXXXX########
```
The Prologue's Runway breaks this on purpose to teach the air-brake (it `allow`s V1). `[ScrollBack] [Koncewicz]`

### P11. High Road / Low Road
The upper route asks for skill and pays in pickups and speed; the lower route is safe and slower,
with more grounded combat. One-way platforms let the player drop down without going back.
```
....o...o..=====....o....=====....o..K...
P.....=====...........................==.
####.....................................
####..s.........s.........s...........C##
#########################################
```
`[Sonic-paths] [Smith08]`

### P12. Risk-and-Reward Pocket
An optional reward hangs over danger beside a safe default path.
```
.......K.......
......===......
....^^^^^^^....
...............
P#############C
```
`[Dahlskog] [YCG-3]`

### P13. Lockdown Arena
One screen, mostly flat floor, gates on both sides until it's clear. Waves arrive from visible
spots, never right behind the player. Composition: 1 type (teach), 2 (regular), 3 at most
(exam). Lint A1-A3.
```
..........................................
..........=======.........................
P..............1........1.........2.....2.
##########################################
```
```toml
[room.encounter]
title = "SMELTER CAGE"
waves = ["light,light", "heavy,mage"]
```
`[Vossen-1] [DeadCells] [LDB-enc]`

### P14. Ring-Out Arena
An arena with one lethal edge (spikes, or a pit that leaves the blast zone). Launching enemies
into it is the skill. Give the player a ledge to Up-B back to.
```
..................................
^...........====..........====....
^...1.......1..........2..........
#######################.......####
#######################XXXXXXX####
```
`[Vossen-2] [SSB-blast]`

### P15. Enforcer
An enemy you beat by launching it into a hazard. This game's version: a heavy `b` on a bridge or
ledge over a pit, with a boost pad behind the player so momentum knockback sends it out (the
Prologue's Momentum room). `[Vossen-2]`

### P16. Vantage Turret
A ranged threat the Buster answers: a turret behind spikes, or a mage on a ledge the player can
reach quickly. It gives the Buster a job and breaks up flat melee.
```
...................
...........====...m
P..................
....^^^^^T#########
###################
```
`[Vossen-1]`

### P17. Entry Buffer
Clear space at every room entrance: at least 4 tiles with no threat. Lint E1.
```
|<- clear ->|
P...........s.........
######################
```
`[YCG-2] [YCG-4]`

### P18. Reward Checkpoint
A visible checkpoint just after a challenge, on wide floor, with health nearby and no threat
within 6 tiles. Every 60-90 s of play. Lint C1-C5.
```
.....=.....=..............
P###.............###C...H#
####XXXXXXXXXXXXX#########
```
`[YCG-2] [YCG-3] [YCG-CP]`

### P19. Lock Before Key
Show the gate (a cracked wall, an unreachable ledge) before the player has what opens it, and
remind them when they get it.
```
.....B.......K
.....B########
P.............
##############
```
`[LDB-gates] [Strahl] [Bycer]`

### P20. Off-Axis Secret
In horizontal sections secrets branch up or down; the main path keeps going right. A secret is
at most a screen wide and has a subtle tell. Lint K1 flags relics on the critical path.
```
..K...#####################
######B####################
P..........................
###########################
```
`[YCG-5] [YCG-3] [LDB-way]`

### P21. Vista Breather
Low intensity, no enemies, health, and the destination visible in the background. After every
peak and before a (mini)boss. Lint P1 wants one after two intense rooms.
```
..........................
P.......H.................
##########################
```
`[LDB-way] [Bauer] [Yasuhara]`

### P22. Boss Rehearsal + Single-Screen Arena
The level rehearses the boss's hazards and the verbs needed to beat it. The arena is one
non-scrolling screen (40 tiles); each phase has 3-4 telegraphed attacks.
```
#......................................#
#.....====.....................====....#
#P....................................M#
########################################
```
`[YCG-1] [YCG-boss] [Koncewicz] [Stout] [Birkhead]`

### P23. Vehicle Lane
A one-direction lane (snowmobile, rail) where every obstacle is telegraphed at least 1 s ahead,
landings are wide and the rules stay consistent. Use it as an accent, not the default.
```
P>.........!.......^^.........!........./....
###########################################/#
```
`[LDB-pace] [ScrollBack]`
