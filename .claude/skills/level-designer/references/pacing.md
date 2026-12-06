# Pacing

Act templates and intensity rules. `vbl.py new <id> --act 1|2` scaffolds a level from these beat sheets; set each room's `beat`, `intensity` and `target_secs` and the preview draws the intensity graph.


**Sizing.** Mega Man levels ran about 25 screens. Shovel Knight used about 26 rooms plus 6 secret rooms, with about 5 new enemies and 5 new objects per level, and "No unitaskers allowed!" `[YCG-1] [Kotaku-SK]`. Yasuhara's short-distance goals last about 30 s for a normal player `[Yasuhara]`. Rhythm groups run 5–20 s `[Smith09]`. Hayashida capped stage length so a stage fits a short train ride `[Hayashida]`. *(Heuristic synthesis:)* an 8-minute act therefore comes to about 22–28 screens, about 16 short goals, 5–7 checkpoints (one every 3–4 rooms), 2–4 secrets and one signature moment.

**Intensity rules.** Start slow and quiet, alternate highs with lows, and don't make the finale maximum novelty `[LDB-pace]`. Make each room's end harder than its start, then add a relief encounter after a peak `[YCG-2]`. Plot an intensity graph, as Valve did with Explore/Combat/Choreo/Puzzle beats. For this game, use the beat types Traverse, Precision, Speed, Combat, Set-piece and Rest `[LDB-pace]`. *(Heuristic:)* never put more than two beats at intensity 4–5 back-to-back without a beat at 2 or below.

### Act 1: traversal-led, ending in a miniboss (about 8 min)

| Time | Beat | Rooms | Int. | Content | CP |
|---|---|---|---|---|---|
| 0:00–0:30 | Opening | 1 | 1 | A dramatic, safe first room; landmark in the background; nothing cut off at the edges `[YCG-5]` | – |
| 0:30–1:30 | **Introduce** | 3 | 2 | The zone idea in safe form (P1, P4); one enemy type; two short rhythm groups | C1 |
| 1:30–2:45 | **Develop A** | 4 | 3 | The idea plus gaps and enemies (P5, P6, P7); first off-axis secret (P20) | C2 |
| 2:45–3:30 | Speed seasoning | 2 | 3→2 | Runway into precision stop (P10), then a vista breather (P21) | – |
| 3:30–4:45 | **Develop B** | 4 | 3 | High/low road (P11); one small arena with 1–2 types (P13) | C3 |
| 4:45–6:00 | **Twist** | 4 | 3→4 | The idea changes (for example, the platforms start collapsing or the ice reverses), with low stakes first | C4 |
| 6:00–7:15 | **Conclude / test** | 4 | 4–5 | The hardest rhythm groups, combining the idea, enemies and offbeat hazards (P9); risk pocket (P12) | C5 |
| 7:15–7:45 | Calm before | 1 | 1 | Health, a checkpoint, and the miniboss door telegraphed | C6 |
| 7:45–9:00 | Miniboss | 1 | 4 | A single screen that examines the act's idea (P22) | – |

### Act 2: combat and set-piece led, ending in a boss (about 9 min)

| Time | Beat | Content | Int. |
|---|---|---|---|
| 0:00–0:45 | Recap | Act 1's idea at speed; the player already knows it | 2 |
| 0:45–2:00 | Arena 1 | The new enemy introduced safely; one type, then a pair (P13) → C1 | 3 |
| 2:00–3:00 | Connective traversal | Breadcrumbs; ability-gated secret visible (P19) → C2 | 2 |
| 3:00–4:30 | Arena 2 | Two types plus one hazard edge; ring-out introduced (P14) → C3 | 4 |
| 4:30–5:45 | **Set piece** | Vehicle lane, collapse or chase (P23) → C4 | 4 |
| 5:45–6:15 | Breather | Vista; story beat; health (P21) | 1 |
| 6:15–7:30 | Arena 3 (exam) | 2–3 types plus hazards, possibly an enforcer (P15) → C5 | 5 |
| 7:30–8:00 | Calm before | Boss foreshadowed; checkpoint | 1 |
| 8:00–9:30 | Boss | Uses only verbs and hazards from this zone (P22) | 5 |

**Scaling.** For 6 minutes, cut Develop B and one arena. For 10 minutes, add a second twist room and a second secret branch. Keep the four beats in order either way.

## Prologue (about 1.5 min)

A tutorial level runs the same arc in miniature: opening, introduce (one room per verb),
develop (combine two verbs with a real stake), rest, then a short exam that ends the stage.
Keep it to 6-8 rooms, one new thing per room, and no text.

