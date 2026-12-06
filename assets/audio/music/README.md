# VELOCITY // BREAKER — Soundtrack Files (`assets/audio/music/`)

The looping BGM engine (`src/audio/music.rs`) automatically detects `.ogg` (Vorbis, preferred) or `.mp3` files in this folder and smoothly crossfades over `0.8s` between Stage and Boss encounters. If any track is missing, the game logs a single `INFO` notice and continues silently without panicking.

## Expected Filenames

| Filename | Usage | Playback Mode |
|---|---|---|
| `title_theme.ogg` | Title / Main Menu | Loops continuously |
| `stage1_theme.ogg` | Stage 1: Foundry Citadel | Loops continuously, ducks gently on Pause |
| `boss_theme.ogg` | Stage 1 Boss (*IRON TITAN: VULCANUS*) | Crossfades in over `0.8s` on Boss lockdown, fades out on KO |
| `stage2_theme.ogg` | Stage 2: Cryo Conduit | Loops continuously, ducks gently on Pause |
| `boss_borealis.ogg` | Stage 2 Boss (*SUB-ZERO WARDEN: BOREALIS*) | Crossfades in over `0.8s` on Boss lockdown, fades out on KO |
| `stage3_theme.ogg` | Stage 3: The Orbital Spire | Loops continuously, ducks gently on Pause |
| `boss3_theme.ogg` | Stage 3 Boss (*DIRECTORATE ACE: VEX-9*) | Crossfades in over `0.8s` on Boss lockdown, fades out on KO |
| `stage4_theme.ogg` | Stage 4: Aegis Prime (*The Temporal Fracture*) | Loops continuously, ducks gently on Pause |
| `boss4_theme.ogg` | Stage 4 Final Boss (*THE ARCHITECT* — Phases 1 & 2) | Crossfades in over `0.8s` on Sanctum lockdown |
| `boss4_climax_theme.ogg` | Stage 4 Final Boss (*THE ARCHITECT* — Phase 3 Temporal Breach) | Crossfades in automatically on Phase 3 transition! |
| `ending_theme.ogg` | True Ending Epilogue (*Homecoming — 1778*) | Plays over the 4-beat campaign ending sequence |
| `stage_clear.ogg` | Stage Clear Victory Screen | Plays once triumphantly |

## Converting `.wav` or `.mp3` to `.ogg` (Vorbis)

```bash
ffmpeg -y -i input.wav -c:a libvorbis -q:a 5 assets/audio/music/stage1_theme.ogg
```
