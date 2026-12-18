# Checklist for a finished layout

**Teaching**
- [ ] The level's one idea is written as one sentence, and every room either uses it or rests from it.
- [ ] Every new enemy, hazard and verb appears first in a cheap-failure room (P1).
- [ ] Introduce, develop, twist and test are each identifiable, and the twist is not placed right after the test.
- [ ] No text tutorial is needed, because geometry forces each new verb (P3, P4).

**Metrics and readability**
- [ ] No critical-path gap falls in the 9–11 tile band at run speed, and standard gaps are 6 tiles or less (Section 2).
- [ ] Nothing looks reachable that isn't, and nothing reachable looks impossible (P8).
- [ ] Corridors are at least 3 tiles tall. Thin platforms appear only where tension is intended `[YCG-5]`.
- [ ] Death pits are visually distinct from safe drops (P7).
- [ ] Moving platforms are evenly spaced, and timed hazards start in their ideal state on room entry.
- [ ] Every entrance has a buffer, nothing is cut off at the screen edge, and the art extends one tile past each edge for screen shake (P17).

**Speed**
- [ ] On any stretch faster than run speed, each hazard is visible about 1 s ahead or sits after a deceleration feature (P10).
- [ ] Every runway ends in a readable stop before any precision section.
- [ ] The high road rewards skill, the low road is safe, and neither dead-ends without a signal.

**Combat**
- [ ] Arena floors are mostly flat. Each arena uses 3 enemy types or fewer, and the level's first arena uses 2 or fewer.
- [ ] Spawns are telegraphed and never appear close behind the player. Gates close on entry and open visibly on clear.
- [ ] Hazard edges can be reached by launching enemies, enemies never path into them on their own, and the player has a recovery ledge.
- [ ] The buster has a job in at least one encounter (P16), and no arena can be cheesed from the doorway `[LDB-enc]`.

**Secrets and gates**
- [ ] Secrets branch off-axis, have a subtle tell, are one screen wide, and are built as loops so they can't be reset by dying.
- [ ] Each ability gate is seen before its ability, and the visual vocabulary for gates is consistent across the zone.
- [ ] Shortcuts don't bypass a room's core content `[YCG-3]`.

**Checkpoints and fairness**
- [ ] There is a checkpoint every 60–90 s of median play, at a cadence point, visible, with clear floor and health nearby.
- [ ] No checkpoint is followed directly by a blind or lethal hazard.
- [ ] Assist options or a safe low route exist for the hardest beat. Celeste has Assist Mode. Wonder's team watched a playtester keep falling into the first course's pit, and the game offers badges such as one that bounces you out of pits `[Celeste-A] [Wonder-3]`.

**Pacing**
- [ ] A beat sheet and an intensity graph exist, highs alternate with lows, and the opening is safe and memorable.
- [ ] There is at least one signature moment.

**Boss and miniboss**
- [ ] The boss uses only mechanics taught in the zone, and its hazards are foreshadowed in the level.
- [ ] Each phase has 3–4 telegraphed attacks with readable punish windows, and the arena is a single screen.

**Telemetry**
- [ ] Deaths and time are logged per room, with a heatmap drawn over the preview PNG. Flag death clusters outside the intended challenge, and rooms whose median time is more than twice the target *(heuristic)*.
- [ ] At least one blind playtest per level, judged by watching behaviour rather than asking opinions `[LDB-play]`. Expect the first pass to be too hard: "We almost always make the game too difficult, then pull back" `[YCG-3]`.

## What `vbl.py` checks for you

| code | rule | checklist item |
|---|---|---|
| S1-S3 | every room has a beat, an intensity of 1-5 and a target time | pacing |
| S4, S5 | the level's `arc` beats all appear, in order | four beats |
| S6 | room times add up to the level's target length | pacing |
| P1, P2 | at most two intense rooms in a row; a quiet opening | intensity rules |
| R1-R3 | spawn stands on a floor; the end of the level is reachable | (errors) |
| R4, R7 | no skill jumps or 9-11 tile gaps on the critical path | metrics |
| R5, R6 | teaching rooms only require easy moves | teaching |
| R8 | the hardest move each room requires (info) | metrics |
| R9 | checkpoints, relics and health can all be reached | fairness |
| M1-M3 | slopes are walkable and drawn evenly | metrics |
| E1 | 4 clear tiles at each room entrance | entry buffer |
| C1-C5 | checkpoint spacing <= 90 s, health nearby, no threat right after, on a floor | checkpoints |
| V1 | threats after a boost pad are at least ~34 tiles ahead or after a slow-down | speed |
| A1-A3 | arena enemy types (<= 2 in the first, <= 3 after), flat floor, width | combat |
| K1 | relics sit off the critical path | secrets |

Everything else on this list needs your judgement, the preview, and a playtest.

