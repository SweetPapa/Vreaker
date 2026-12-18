#!/usr/bin/env python3
"""Generates `assets/levels/stage4_aegis_prime.ldtk` — *STAGE 4: AEGIS PRIME (THE TEMPORAL FRACTURE)*.

8-Sector finale (~10,400px playable) where the unstable Temporal Gate splits 2085 Directorate
ivory-obsidian-gold architecture and 1700s colonial cobblestones, oak bridges, and drifting
autumn leaves into two colliding realities!

Three Deterministic 60 Hz Mechanics (`STAGE4_SPEC.md`):
  1. `TemporalPhase` (`era` = "both" | "era2085" | "era1700", `ChronoBell`, `TemporalPulseZone`)
  2. `GravityField`  (`GravityFlipGate` ceiling-running + `LowGZone` 0.48x floaty combos)
  3. `SingularityWell` (radial inverse-distance gravity pull orbs bending jumps, knockback & shots)
Plus paired `RiftGate` portals (cyan / gold): touching one pulls Levy in and fires him out of the
gate sharing its `link_id`, along that gate's `exit_angle_deg` at its `exit_speed` (see the
RIFT GATES section at the end).

8 Sectors:
  - Sector 1: The Fractured Atrium (-320 .. 980, y=20)
              Introduces ChronoBells toggling 2085 laser bridges <-> 1700s timber walkways,
              lower 1700s Breakable Bulkhead hiding Heal + Cores, Strider & Arc Weaver warm-up.
  - Sector 2: Inverted Spire Gallery (980 .. 2320, y=20 -> 260 -> 140)
              CP #1, GravityFlipGate ceiling run dodging floor hazards, ceiling alcove holding
              SECRET RELIC #1/3 (*WIFE'S WEDDING BAND*), inverted shaft -> return to normal gravity.
  - Sector 3: Lockdown Arena #1 — "THE PARADOX CHAMBER" (2320 .. 3260, y=140)
              Center ChronoBell + pulsing SingularityWell; 2085 3-platform layout vs 1700s
              2-tier timber bridge + side pillars; 2 elite waves -> Heal.
  - Sector 4: The Dual-Era Highway — Branching Fork (3260 .. 5240, y=140)
              CP #2, slope + MagRail launch -> High Route (LowGZone shattered 1700s rooftops
              holding SECRET RELIC #2/3 *PRESSED WILDFLOWER FROM HOME*) vs Low Route (Inverted
              Gravity Gauntlet past Slag Enforcer + Turret + Arc Beams) -> CP #3 + Heal.
  - Sector 5: Clockwork Rift Ascent (5240 .. 6240, y=140 -> 440)
              Vertical switchback climb inside an automatic 3.0s TemporalPulseZone with 0.8s
              telegraph and safe Both-era anchor shelves.
  - Sector 6: Hall of Echoes — Mini-Gauntlet (6240 .. 7620, y=440 -> 300)
              Gravity Flip Bridge guarded by elite trio (Slag Enforcer, Phantom, Arc Weaver)
              + shifting era cover, dual-era Breakable Vault holding SECRET RELIC #3/3
              (*LEVY'S FAMILY HOMESTEAD KEY*), CP #4 + Full Heal.
  - Sector 7: Lockdown Arena #2 — "THE SINGULARITY VAULT" (7620 .. 8620, y=300)
              Low-G Smash Arena with open 360-degree crimson-gold blast zones & twin corner
              SingularityWells, 1 intense all-star wave -> Full Heal.
  - Sector 8: The Temporal Gate & Architect's Throne (8620 .. 10180, y=300 -> 360)
              CP #5 + Full Heal, haunting 400px ivory-and-oak staircase with drifting 1700s
              autumn leaves -> 3-Phase Finale vs **THE ARCHITECT** (with dual-era shifting
              platforms + solid overhead celestial ceiling deck for Phase 2 Gravity Inversion!).
"""

from __future__ import annotations

import json
import math
import uuid
from pathlib import Path
from typing import Any

LEVEL_W = 12800
LEVEL_H = 1240
ORIGIN_X = -360.0
ORIGIN_Y = -260.0
GRID_SIZE = 16


def uid_gen() -> Any:
    n = 1
    while True:
        yield n
        n += 1


UID = uid_gen()


def make_uuid(seed: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_DNS, f"velocity-breaker.aegis-prime.v1.{seed}"))


def bevy_rect_to_ldtk(min_x: float, min_y: float, max_x: float, max_y: float) -> tuple[int, int, int, int]:
    w = int(round(max_x - min_x))
    h = int(round(max_y - min_y))
    lx = int(round(min_x - ORIGIN_X))
    ly = int(round(LEVEL_H - (max_y - ORIGIN_Y)))
    return lx, ly, w, h


def bevy_point_to_ldtk(wx: float, wy: float, size: int = 16) -> tuple[int, int, int, int]:
    half = size * 0.5
    return bevy_rect_to_ldtk(wx - half, wy - half, wx + half, wy + half)


def field_inst(ident: str, ftype: str, value: Any, def_uid: int) -> dict[str, Any]:
    return {
        "__identifier": ident,
        "__type": ftype,
        "__value": value,
        "__tile": None,
        "defUid": def_uid,
        "realEditorValues": [],
    }


def entity_def(ident: str, uid: int, color: str, w: int = 16, h: int = 16) -> dict[str, Any]:
    return {
        "identifier": ident,
        "doc": None,
        "tags": [],
        "exportToToc": False,
        "allowOutOfBounds": True,
        "uid": uid,
        "width": w,
        "height": h,
        "resizableX": True,
        "resizableY": True,
        "minWidth": None,
        "maxWidth": None,
        "minHeight": None,
        "maxHeight": None,
        "keepAspectRatio": False,
        "tileOpacity": 1.0,
        "fillOpacity": 0.45,
        "lineOpacity": 1.0,
        "hollow": False,
        "color": color,
        "renderMode": "Rectangle",
        "showName": True,
        "tilesetId": None,
        "tileRenderMode": "FitInside",
        "tileRect": None,
        "uiTileRect": None,
        "nineSliceBorders": [],
        "maxCount": 0,
        "limitScope": "PerLevel",
        "limitBehavior": "MoveLastOne",
        "pivotX": 0.0,
        "pivotY": 0.0,
        "fieldDefs": [],
    }


def build_aegis_prime() -> dict[str, Any]:
    entity_specs = [
        ("PlayerSpawn", "#33E0FF"),
        ("SolidBlock", "#F5F2EB"),
        ("Slope", "#EAB308"),
        ("BoostPad", "#E11D48"),
        ("JumpPad", "#FACC15"),
        ("MagRail", "#F59E0B"),
        ("ChronoBell", "#22D3EE"),
        ("TemporalPulseZone", "#06B6D4"),
        ("GravityFlipGate", "#F43F5E"),
        ("LowGZone", "#F59E0B"),
        ("SingularityWell", "#DC2626"),
        ("CheckpointBeacon", "#38BDF8"),
        ("Collectible", "#FDE047"),
        ("BreakableWall", "#E11D48"),
        ("TimedHazardBeam", "#F43F5E"),
        ("OneWayPlatform", "#FACC15"),
        ("DynamicBossPlatform", "#F59E0B"),
        ("MovingPlatform", "#94A3B8"),
        ("SpikeHazard", "#E11D48"),
        ("WallTurret", "#F59E0B"),
        ("EnemySpawn", "#FB7185"),
        ("EncounterZone", "#BE123C"),
        ("BossSpawn", "#F59E0B"),
        ("BlastZone", "#9F1239"),
        ("RiftGate", "#FBBF24"),
    ]

    entity_defs = []
    def_uids: dict[str, int] = {}
    def_colors: dict[str, str] = {}
    for ident, color in entity_specs:
        u = next(UID)
        def_uids[ident] = u
        def_colors[ident] = color
        entity_defs.append(entity_def(ident, u, color))

    layer_uid = next(UID)
    level_uid = next(UID)
    entities: list[dict[str, Any]] = []

    def add_entity(ident: str, rect: tuple[int, int, int, int], fields: list[dict[str, Any]], tag: str) -> None:
        lx, ly, w, h = rect
        entities.append(
            {
                "__identifier": ident,
                "__grid": [lx // GRID_SIZE, ly // GRID_SIZE],
                "__pivot": [0.0, 0.0],
                "__tags": [],
                "__tile": None,
                "__smartColor": def_colors[ident],
                "__worldX": lx,
                "__worldY": ly,
                "iid": make_uuid(f"ent.{ident}.{tag}.{len(entities)}"),
                "width": w,
                "height": h,
                "defUid": def_uids[ident],
                "px": [lx, ly],
                "fieldInstances": fields,
            }
        )

    def era_fields(era: str) -> list[dict[str, Any]]:
        return [field_inst("era", "String", era, 800)] if era != "both" else []

    def add_solid(
        x0: float,
        y0: float,
        x1: float,
        y1: float,
        tag: str,
        era: str = "both",
        is_ceiling: bool = False,
    ) -> None:
        assert x1 > x0 and y1 > y0, f"Invalid solid {tag}: ({x0},{y0})..({x1},{y1})"
        fields = era_fields(era)
        if is_ceiling:
            fields.append(field_inst("is_ceiling", "Bool", True, 805))
        add_entity("SolidBlock", bevy_rect_to_ldtk(x0, y0, x1, y1), fields, tag)

    def add_oneway(x0: float, y0: float, x1: float, y1: float, tag: str, era: str = "both") -> None:
        add_entity("OneWayPlatform", bevy_rect_to_ldtk(x0, y0, x1, y1), era_fields(era), tag)

    def add_dynamic_boss_plat(
        slot: int,
        p1: tuple[float, float],
        p2: tuple[float, float],
        p3: tuple[float, float],
        width: float,
        tag: str,
    ) -> None:
        x0 = p1[0] - width * 0.5
        x1 = p1[0] + width * 0.5
        y0 = p1[1] - 4.0
        y1 = p1[1] + 4.0
        add_entity(
            "DynamicBossPlatform",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("slot", "Int", slot, 850),
                field_inst("p1_x", "Float", float(p1[0]), 851),
                field_inst("p1_y", "Float", float(p1[1]), 852),
                field_inst("p2_x", "Float", float(p2[0]), 853),
                field_inst("p2_y", "Float", float(p2[1]), 854),
                field_inst("p3_x", "Float", float(p3[0]), 855),
                field_inst("p3_y", "Float", float(p3[1]), 856),
            ],
            tag,
        )

    def add_chrono_bell(x: float, y: float, tag: str) -> None:
        add_entity("ChronoBell", bevy_point_to_ldtk(x, y, 28), [], tag)

    def add_temporal_pulse(
        x0: float, y0: float, x1: float, y1: float, period_secs: float, telegraph_secs: float, tag: str
    ) -> None:
        add_entity(
            "TemporalPulseZone",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("period_secs", "Float", float(period_secs), 810),
                field_inst("telegraph_secs", "Float", float(telegraph_secs), 811),
            ],
            tag,
        )

    def add_gravity_gate(x0: float, y0: float, x1: float, y1: float, target_sign: float, tag: str) -> None:
        add_entity(
            "GravityFlipGate",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("target_sign", "Float", float(target_sign), 820)],
            tag,
        )

    def add_low_g(x0: float, y0: float, x1: float, y1: float, gravity_scale: float, tag: str) -> None:
        add_entity(
            "LowGZone",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("gravity_scale", "Float", float(gravity_scale), 830)],
            tag,
        )

    def add_singularity(x: float, y: float, radius: float, strength: float, tag: str) -> None:
        add_entity(
            "SingularityWell",
            bevy_point_to_ldtk(x, y, 32),
            [
                field_inst("radius", "Float", float(radius), 840),
                field_inst("strength", "Float", float(strength), 841),
            ],
            tag,
        )

    def add_mag_rail(x0: float, y0: float, x1: float, y1: float, dir_x: float, target_speed: float, tag: str) -> None:
        add_entity(
            "MagRail",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("dir_x", "Float", float(dir_x), 710),
                field_inst("target_speed", "Float", float(target_speed), 711),
            ],
            tag,
        )

    def add_jump_pad(x0: float, y0: float, x1: float, y1: float, launch_vy: float, tag: str) -> None:
        add_entity(
            "JumpPad",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("launch_vy", "Float", float(launch_vy), 615)],
            tag,
        )

    def add_arc_beam(x0: float, y0: float, x1: float, y1: float, phase: float, tag: str, era: str = "both") -> None:
        fields = [field_inst("phase", "Float", float(phase), 645)] + era_fields(era)
        add_entity("TimedHazardBeam", bevy_rect_to_ldtk(x0, y0, x1, y1), fields, tag)

    def add_breakable(x0: float, y0: float, x1: float, y1: float, hp: float, tag: str, era: str = "both") -> None:
        fields = [field_inst("hp", "Float", float(hp), 640)] + era_fields(era)
        add_entity("BreakableWall", bevy_rect_to_ldtk(x0, y0, x1, y1), fields, tag)

    def add_spikes(x0: float, y0: float, x1: float, y1: float, tag: str, era: str = "both") -> None:
        add_entity("SpikeHazard", bevy_rect_to_ldtk(x0, y0, x1, y1), era_fields(era), tag)

    def add_turret(x: float, y: float, facing: float, tag: str) -> None:
        add_entity(
            "WallTurret",
            bevy_point_to_ldtk(x, y, 20),
            [field_inst("facing", "Float", float(facing), 530)],
            tag,
        )

    def add_enemy(x: float, y: float, archetype: str, tag: str, inverted: bool = False) -> None:
        fields = [field_inst("archetype", "String", archetype, 540)]
        if inverted:
            fields.append(field_inst("inverted", "Bool", True, 541))
        add_entity(
            "EnemySpawn",
            bevy_point_to_ldtk(x, y, 24),
            fields,
            tag,
        )

    def add_rift_gate(
        link_id: int,
        x: float,
        y: float,
        exit_angle_deg: float,
        exit_speed: float,
        tag: str,
        radius: float = 24.0,
        exit_only: bool = False,
    ) -> None:
        """One gate of a pair. `exit_angle_deg` (CCW from +X) and `exit_speed` apply when Levy comes
        OUT of this gate, i.e. after entering its partner. `exit_only` marks the arrival ring of a
        one-way pair: Levy is fired out of it but touching it never sends him anywhere, so the
        partner is the only entry (and its own exit settings go unused)."""
        add_entity(
            "RiftGate",
            bevy_point_to_ldtk(x, y, int(round(radius * 2))),
            [
                field_inst("link_id", "Int", int(link_id), 870),
                field_inst("exit_angle_deg", "Float", float(exit_angle_deg), 871),
                field_inst("exit_speed", "Float", float(exit_speed), 872),
                field_inst("radius", "Float", float(radius), 873),
                field_inst("exit_only", "Bool", bool(exit_only), 874),
            ],
            tag,
        )

    def add_core(x: float, y: float, tag: str) -> None:
        add_entity("Collectible", bevy_point_to_ldtk(x, y, 16), [field_inst("kind", "String", "core", 630)], tag)

    def add_relic(x: float, y: float, tag: str) -> None:
        add_entity("Collectible", bevy_point_to_ldtk(x, y, 22), [field_inst("kind", "String", "relic", 630)], tag)

    def add_heal(x: float, y: float, tag: str) -> None:
        add_entity("Collectible", bevy_point_to_ldtk(x, y, 18), [field_inst("kind", "String", "heal", 630)], tag)

    def add_checkpoint(cp_id: int, x: float, floor_y: float, tag: str) -> None:
        add_entity(
            "CheckpointBeacon",
            bevy_rect_to_ldtk(x - 10, floor_y, x + 10, floor_y + 44),
            [field_inst("checkpoint_id", "Int", cp_id, 620)],
            tag,
        )

    def add_slope(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        angle_deg = abs(math.degrees(math.atan2(y1 - y0, x1 - x0)))
        assert angle_deg <= 38.0, f"Slope {tag} too steep ({angle_deg:.1f} deg > 38 deg)"
        min_x, max_x = min(x0, x1), max(x0, x1)
        min_y, max_y = min(y0, y1), max(y0, y1)
        add_entity(
            "Slope",
            bevy_rect_to_ldtk(min_x, min_y, max_x, max(max_y, min_y + 8)),
            [
                field_inst("start_x", "Float", float(x0), 501),
                field_inst("start_y", "Float", float(y0), 502),
                field_inst("end_x", "Float", float(x1), 503),
                field_inst("end_y", "Float", float(y1), 504),
            ],
            tag,
        )

    def add_encounter(
        enc_id: int,
        x0: float,
        y0: float,
        x1: float,
        y1: float,
        title: str,
        preset: str,
        trigger_x: float,
        floor_y: float,
        tag: str,
    ) -> None:
        add_entity(
            "EncounterZone",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("encounter_id", "Int", enc_id, 600),
                field_inst("title", "String", title, 601),
                field_inst("preset", "String", preset, 602),
                field_inst("trigger_x", "Float", float(trigger_x), 603),
                field_inst("floor_y", "Float", float(floor_y), 604),
            ],
            tag,
        )

    # =========================================================================
    # SECTOR 1 — FRACTURED 1700s-MEETS-2085 STREETSCAPE (-320 .. 980)
    # Opens straight on warm 1700s colonial cobblestones with a flickering iron
    # streetlamp visibly splitting mid-stride into floating obsidian-and-gold
    # 2085 Directorate ruins and an immediate Chrono Bell & Singularity Orb!
    # =========================================================================
    add_entity("PlayerSpawn", bevy_point_to_ldtk(-240, 56, 24), [], "spawn")
    # Full height up to the blast ceiling: from the Rift Cache ledge (y = 390) a jump + double jump
    # cleared the old 440 px top and dropped Levy off the west edge of the stage.
    add_solid(-352, 0, -320, 820, "s1_atrium_left_wall", era="both")
    # Warm 1700s colonial cobblestone street entry (-320 .. -30, y = 28)
    add_solid(-320, 4, -30, 28, "s1_colonial_cobble_street", era="both")
    add_oneway(-220, 104, -95, 110, "s1_colonial_balcony_1700", era="era1700")
    add_core(-158, 134, "s1_core_1")
    # Interactive Chrono Bell right ahead on the fractured street!
    add_chrono_bell(-35, 84, "s1_bell_intro_1")

    # Fractured Mid-Stride Streetscape (-30 .. 540): alternating floating 2085 monoliths & 1700s timber!
    add_solid(15, 24, 135, 48, "s1_ruin_pillar_2085_a", era="era2085")
    add_solid(85, 76, 225, 98, "s1_timber_bridge_1700_a", era="era1700")
    add_enemy(155, 122, "light", "s1_atrium_strider")
    add_solid(180, -4, 340, 20, "s1_mid_anchor_both", era="both")
    # Early interactive Singularity Orb so players can feel Rift Overcharge right away!
    add_singularity(270, 118, 145.0, 340.0, "s1_intro_singularity_orb")
    add_core(270, 168, "s1_core_bridge2085")
    add_solid(340, 32, 470, 56, "s1_ruin_deck_2085_b", era="era2085")
    add_solid(355, 92, 495, 114, "s1_timber_roof_1700_b", era="era1700")
    add_chrono_bell(465, 106, "s1_bell_intro_2")
    add_core(425, 142, "s1_core_bridge1700")

    # Atrium East Deck + Lower Breakable Bulkhead hiding Heal + Cores!
    add_solid(540, -4, 980, 20, "s1_atrium_east")
    add_breakable(705, 20, 733, 94, 26.0, "s1_atrium_bulkhead", era="both")
    add_oneway(665, 112, 830, 118, "s1_atrium_upper_bypass", era="both")
    add_heal(775, 44, "s1_atrium_heal")
    add_core(815, 44, "s1_core_vault1")
    add_core(845, 44, "s1_core_vault2")
    add_enemy(900, 44, "mage", "s1_atrium_weaver")

    # =========================================================================
    # SECTOR 2 — EXTENDED INVERTED SPIRE GALLERY (980 .. 3420, 2,060px CEILING RUN!)
    # Full 15-20+ second inverted ceiling-running, inverted wall-jump chimney,
    # upside-down Singularity combat, and Secret Relic #1 ceiling alcove with
    # 100% sealed overhead solid ceiling slabs (is_ceiling=True)!
    # =========================================================================
    add_solid(980, -4, 1620, 20, "s2_gallery_floor_a")
    add_checkpoint(1, 1055, 20, "s2_cp1")
    add_core(1125, 64, "s2_core_entry")

    # Gravity Flip Gate #1: Inverts gravity (-1.0) so Levy rises onto solid ceiling y=260!
    add_gravity_gate(1155, 20, 1225, 170, -1.0, "s2_flip_invert_1")

    # --- STRETCH A: Main Ceiling Runway (1120 .. 1620, y = 260) + Recessed Relic Alcove (y = 336) ---
    add_solid(1120, 260, 1380, 284, "s2_ceiling_run_a", is_ceiling=True)
    add_solid(1380, 336, 1530, 360, "s2_ceiling_relic_alcove", is_ceiling=True)
    add_solid(1368, 260, 1380, 360, "s2_alcove_lip_l", is_ceiling=True)
    add_solid(1530, 260, 1542, 360, "s2_alcove_lip_r", is_ceiling=True)
    add_solid(1530, 260, 1660, 284, "s2_ceiling_run_a2", is_ceiling=True)
    # SECRET RELIC #1/3 (*WIFE'S WEDDING BAND*) tucked in the inverted ceiling alcove!
    add_relic(1455, 310, "s2_relic_1_wedding_band")
    add_core(1425, 310, "s2_core_alcove1")
    add_core(1485, 310, "s2_core_alcove2")
    add_spikes(1290, 20, 1550, 34, "s2_floor_spikes_1")
    add_arc_beam(1390, 20, 1412, 165, 0.0, "s2_floor_beam_1")

    # --- STRETCH B: Inverted Wall-Jump Step & High Ceiling Promenade (1660 .. 2520, y = 372) ---
    # Solid stepped ceiling & wall-jump shaft so upside-down traversal stays 100% bounded overhead!
    add_solid(1648, 260, 1672, 396, "s2_inv_step_wall_l", is_ceiling=True)
    add_solid(1660, 372, 2540, 396, "s2_high_ceiling_promenade", is_ceiling=True)
    add_solid(2516, 260, 2540, 396, "s2_inv_step_wall_r", is_ceiling=True)
    # Inverted ceiling pillar obstacles & hanging ledges for upside-down hopping + wall-jumps!
    add_solid(1860, 312, 1892, 372, "s2_inv_walljump_pillar_1", is_ceiling=True)
    add_solid(2180, 312, 2212, 372, "s2_inv_walljump_pillar_2", is_ceiling=True)
    add_oneway(1755, 290, 1845, 296, "s2_inv_mid_deck_1")
    add_oneway(1975, 298, 2115, 304, "s2_inv_mid_deck_2")
    add_oneway(2295, 290, 2415, 296, "s2_inv_mid_deck_3")
    # Interactive Singularity Orb + Gravity-Inverted Ceiling Enemy Trio along the ceiling promenade!
    add_singularity(2045, 250, 155.0, 340.0, "s2_inv_singularity_orb")
    add_enemy(1735, 352, "light", "s2_ceiling_strider_1", inverted=True)
    add_enemy(2035, 352, "mage", "s2_ceiling_weaver", inverted=True)
    add_enemy(2340, 352, "assassin", "s2_ceiling_phantom", inverted=True)
    add_core(1795, 344, "s2_core_ceil1")
    add_core(2045, 344, "s2_core_ceil2")
    add_core(2265, 344, "s2_core_ceil3")
    add_core(2455, 344, "s2_core_ceil4")
    # Lower safety floor & rhythmic beams beneath the promenade
    add_solid(1620, 44, 2540, 68, "s2_lower_safety_deck")
    add_arc_beam(1940, 68, 1962, 210, 0.8, "s2_inv_beam_1")
    add_arc_beam(2245, 68, 2267, 210, 1.9, "s2_inv_beam_2")

    # --- STRETCH C: Final Inverted Chrono Corridor (2520 .. 3240, y = 260) -> Restore Gate! ---
    add_solid(2520, 260, 3260, 284, "s2_ceiling_run_b", is_ceiling=True)
    add_solid(2540, 44, 3140, 68, "s2_lower_corridor_deck")
    add_chrono_bell(2680, 198, "s2_inv_chrono_bell")
    add_oneway(2760, 174, 2910, 180, "s2_inv_cover_2085", era="era2085")
    add_oneway(2935, 174, 3070, 180, "s2_inv_cover_1700", era="era1700")
    add_enemy(2880, 236, "heavy", "s2_ceiling_enforcer", inverted=True)
    add_arc_beam(2740, 68, 2762, 215, 0.4, "s2_inv_beam_3")
    add_core(2690, 230, "s2_core_ceil5")
    add_core(3010, 230, "s2_core_ceil6")

    # Gravity Flip Gate #2: Restores normal gravity (+1.0) onto Sector 2 exit deck (y=140)!
    add_gravity_gate(3160, 140, 3230, 260, 1.0, "s2_flip_restore_1")
    add_solid(3140, 116, 3420, 140, "s2_gallery_exit_deck")
    add_enemy(3295, 164, "light", "s2_exit_strider")
    add_core(3255, 184, "s2_core_exit")

    # =========================================================================
    # SECTOR 3 — LOCKDOWN ARENA #1: "THE PARADOX CHAMBER" (3420 .. 4360, y=140)
    # Asymmetric floating 1700s timber roofs + 2085 alabaster pillars around the
    # central Chrono Bell & interactive Overcharge Singularity Orb!
    # =========================================================================
    add_solid(3420, 116, 4160, 140, "s3_paradox_deck")
    add_chrono_bell(3790, 206, "s3_arena_chrono_bell")
    add_singularity(3790, 294, 175.0, 410.0, "s3_arena_singularity")

    add_solid(3535, 140, 3575, 224, "s3_2085_alabaster_pillar_l", era="era2085")
    add_oneway(3950, 210, 4130, 216, "s3_2085_alabaster_deck_r", era="era2085")
    add_oneway(3665, 322, 3810, 328, "s3_2085_sky_lintel", era="era2085")

    add_oneway(3455, 232, 3635, 238, "s3_1700_timber_roof_l", era="era1700")
    add_oneway(3865, 286, 4065, 292, "s3_1700_timber_roof_r", era="era1700")

    add_encounter(
        1,
        3420,
        140,
        4160,
        480,
        "THE PARADOX CHAMBER",
        "paradox_chamber",
        3520.0,
        140.0,
        "s3_encounter_paradox",
    )
    add_solid(4160, 116, 4360, 140, "s3_exit_deck")
    add_heal(4280, 164, "s3_exit_heal")

    # =========================================================================
    # SECTOR 4 — EXTENDED DUAL-ERA HIGHWAY: LOW-G & INVERTED FORK (4360 .. 6920)
    # =========================================================================
    add_solid(4360, 116, 4520, 140, "s4_entry_deck")
    add_checkpoint(2, 4430, 140, "s4_cp2")
    add_slope(4520, 140, 4720, 190, "s4_highway_slope")
    add_core(4620, 200, "s4_core_slope")

    add_solid(4720, 166, 5000, 190, "s4_magrail_deck")
    add_mag_rail(4760, 190, 4988, 202, 1.0, 783.0, "s4_highway_magrail")
    # Sky gap (5000 .. 5140) with gentle Singularity slingshot arc!
    add_singularity(5070, 275, 135.0, 320.0, "s4_slingshot_well")
    add_solid(5040, 168, 5100, 192, "s4_gap_safety")
    add_core(5040, 250, "s4_core_gap1")
    add_core(5100, 260, "s4_core_gap2")

    # Fork Hub (5140 .. 5320, y = 190)
    add_solid(5140, 166, 5320, 190, "s4_fork_hub")
    add_enemy(5220, 214, "light", "s4_fork_strider")

    # --- EXTENDED HIGH ROUTE: 1,420px LOW-G SINGULARITY DRIFT (5240 .. 6660) ---
    add_low_g(5220, 195, 6680, 620, 0.46, "s4_high_lowg_zone")
    add_oneway(5350, 304, 5520, 310, "s4_high_rooftop_1", era="both")
    add_core(5435, 342, "s4_core_h1")
    add_enemy(5440, 334, "mage", "s4_high_weaver")
    add_singularity(5640, 392, 165.0, 350.0, "s4_high_orb_1")
    add_oneway(5590, 368, 5770, 374, "s4_high_rooftop_2", era="both")
    add_core(5680, 424, "s4_core_h2")
    add_enemy(5685, 398, "assassin", "s4_high_phantom")
    add_oneway(5850, 412, 6035, 418, "s4_high_rooftop_3", era="both")
    add_enemy(5945, 442, "light", "s4_high_strider")
    add_singularity(6145, 456, 165.0, 360.0, "s4_high_orb_2")
    add_oneway(6095, 386, 6295, 392, "s4_high_rooftop_4", era="both")
    add_enemy(6210, 416, "heavy", "s4_high_enforcer")
    add_core(6145, 496, "s4_core_h3")
    # High 1700s spire rooftop -> SECRET RELIC #2/3 (*PRESSED WILDFLOWER FROM HOME*)!
    add_solid(6375, 412, 6620, 436, "s4_high_spire_rooftop", era="both")
    add_relic(6495, 464, "s4_relic_2_wildflower")
    add_heal(6565, 464, "s4_high_heal")

    # --- EXTENDED LOW ROUTE: 1,320px INVERTED GRAVITY GAUNTLET (5320 .. 6640) ---
    add_solid(5320, 56, 6640, 80, "s4_low_floor")
    add_solid(5340, 236, 6620, 260, "s4_low_ceiling", is_ceiling=True)
    add_gravity_gate(5365, 80, 5435, 190, -1.0, "s4_low_flip_invert")
    add_arc_beam(5520, 80, 5542, 190, 0.0, "s4_low_beam_1")
    add_enemy(5660, 212, "heavy", "s4_low_enforcer", inverted=True)
    add_core(5660, 206, "s4_core_low1")
    add_arc_beam(5800, 80, 5822, 190, 1.1, "s4_low_beam_2")
    add_singularity(5960, 166, 150.0, 330.0, "s4_low_inv_orb")
    add_enemy(6010, 216, "assassin", "s4_low_inv_phantom", inverted=True)
    add_core(6010, 206, "s4_core_low2")
    add_arc_beam(6170, 80, 6192, 190, 2.0, "s4_low_beam_3")
    add_enemy(6330, 216, "mage", "s4_low_inv_weaver", inverted=True)
    add_turret(6470, 148, -1.0, "s4_low_turret")
    add_gravity_gate(6535, 80, 6605, 236, 1.0, "s4_low_flip_restore")

    # Rejoin Deck (6640 .. 6920, y = 140) -> CP #3 + Heal
    add_solid(6640, 116, 6920, 140, "s4_rejoin_deck")
    add_checkpoint(3, 6740, 140, "s4_cp3")
    add_heal(6830, 164, "s4_rejoin_heal")

    # =========================================================================
    # SECTOR 5 — CLOCKWORK RIFT ASCENT (6920 .. 7920, y = 140 -> 440)
    # =========================================================================
    add_solid(6920, 116, 7660, 140, "s5_tower_base")
    add_solid(7640, 140, 7668, 440, "s5_tower_right_wall")
    add_temporal_pulse(6980, 140, 7640, 520, 3.0, 0.8, "s5_clockwork_pulse_zone")

    add_oneway(7020, 206, 7180, 212, "s5_step1_2085", era="era2085")
    add_core(7100, 236, "s5_core_1")
    add_oneway(7200, 206, 7290, 212, "s5_anchor1_both", era="both")
    add_oneway(7320, 272, 7490, 278, "s5_step2_1700", era="era1700")
    add_core(7405, 302, "s5_core_2")
    add_oneway(7080, 336, 7270, 342, "s5_step3_2085", era="era2085")
    add_core(7175, 366, "s5_core_3")
    add_oneway(7300, 336, 7390, 342, "s5_anchor2_both", era="both")
    add_oneway(7420, 404, 7620, 410, "s5_step4_1700", era="era1700")
    add_core(7520, 434, "s5_core_4")
    add_oneway(7180, 428, 7350, 434, "s5_step4_alt_2085", era="era2085")

    add_solid(7640, 416, 7920, 440, "s5_crown_exit")
    add_chrono_bell(7735, 494, "s5_exit_bell")
    add_enemy(7825, 464, "light", "s5_crown_strider")

    # =========================================================================
    # SECTOR 6 — HALL OF ECHOES: MINI-GAUNTLET (7920 .. 9320, y = 440 -> 300)
    # =========================================================================
    add_slope(7920, 440, 8160, 300, "s6_echo_descent")
    add_core(8000, 420, "s6_core_d1")
    add_core(8085, 370, "s6_core_d2")

    add_solid(8160, 276, 9320, 300, "s6_echo_bridge")
    add_solid(8290, 476, 8820, 500, "s6_echo_ceiling", is_ceiling=True)
    add_gravity_gate(8315, 300, 8375, 410, -1.0, "s6_echo_flip_invert")
    add_gravity_gate(8740, 300, 8800, 476, 1.0, "s6_echo_flip_restore")
    add_chrono_bell(8505, 360, "s6_echo_bell")
    add_oneway(8390, 386, 8510, 392, "s6_cover_2085", era="era2085")
    add_oneway(8570, 386, 8690, 392, "s6_cover_1700", era="era1700")

    add_enemy(8415, 324, "heavy", "s6_echo_enforcer")
    add_enemy(8585, 454, "assassin", "s6_echo_phantom", inverted=True)
    add_enemy(8745, 324, "mage", "s6_echo_weaver")

    # Dual-Era Breakable Vault -> SECRET RELIC #3/3 (*LEVY'S FAMILY HOMESTEAD KEY*)!
    add_breakable(8865, 300, 8893, 384, 34.0, "s6_vault_bulkhead", era="both")
    add_oneway(8820, 404, 9060, 410, "s6_vault_bypass", era="both")
    add_relic(8970, 330, "s6_relic_3_homestead_key")
    add_core(8930, 330, "s6_core_vault1")
    add_core(9010, 330, "s6_core_vault2")

    add_checkpoint(4, 9155, 300, "s6_cp4")
    add_heal(9245, 324, "s6_cp4_heal")

    # =========================================================================
    # SECTOR 7 — EXPANDED LOW-G SINGULARITY VAULT (9320 .. 10540, y = 300)
    # Sweeping 1,060px Low-G Singularity arena across shattered 1700s debris
    # rooftops + twin interactive Overcharge Singularity Orbs!
    # =========================================================================
    add_solid(9315, 276, 9395, 300, "s7_entry_bridge")
    add_solid(9390, 276, 10340, 300, "s7_vault_deck")
    add_low_g(9330, 210, 10400, 680, 0.48, "s7_vault_lowg")
    add_chrono_bell(9865, 372, "s7_vault_chrono_bell")
    add_singularity(9540, 466, 170.0, 370.0, "s7_vault_well_l")
    add_singularity(10185, 466, 170.0, 370.0, "s7_vault_well_r")
    add_solid(10095, 300, 10135, 384, "s7_2085_alabaster_pillar_r", era="era2085")
    add_oneway(9445, 392, 9635, 398, "s7_2085_ledge_l", era="era2085")
    add_oneway(9725, 488, 9940, 494, "s7_1700_roof_high", era="era1700")
    add_oneway(9990, 408, 10240, 414, "s7_1700_roof_r", era="era1700")
    add_oneway(9575, 536, 9710, 542, "s7_1700_debris_spire_l", era="both")
    add_encounter(
        2,
        9370,
        300,
        10360,
        680,
        "THE SINGULARITY VAULT",
        "singularity_vault",
        9470.0,
        300.0,
        "s7_encounter_vault",
    )
    add_solid(10335, 276, 10405, 300, "s7_exit_bridge")
    add_solid(10400, 276, 10540, 300, "s7_exit_deck")
    add_heal(10470, 324, "s7_exit_heal")

    # =========================================================================
    # SECTOR 8 — THE TEMPORAL GATE & ARCHITECT'S THRONE (10540 .. 12080)
    # =========================================================================
    add_solid(10540, 276, 10760, 300, "s8_staging_deck")
    add_checkpoint(5, 10615, 300, "s8_cp5")
    add_heal(10695, 324, "s8_pre_boss_heal")

    add_slope(10760, 300, 11160, 360, "s8_temporal_staircase")
    add_core(10860, 344, "s8_core_st1")
    add_core(10960, 358, "s8_core_st2")
    add_core(11060, 374, "s8_core_st3")

    # ARCHITECT'S THRONE (11160 .. 11940, y = 360)
    add_solid(11160, 336, 11900, 360, "s8_throne_floor")
    add_solid(11140, 584, 11940, 608, "s8_throne_celestial_ceiling", is_ceiling=True)

    add_dynamic_boss_plat(0, (11310.0, 444.0), (11340.0, 496.0), (11305.0, 456.0), 132.0, "s8_boss_dyn_0")
    add_dynamic_boss_plat(1, (11750.0, 458.0), (11720.0, 496.0), (11755.0, 456.0), 132.0, "s8_boss_dyn_1")
    add_dynamic_boss_plat(2, (11495.0, 518.0), (11530.0, 434.0), (11530.0, 520.0), 140.0, "s8_boss_dyn_2")
    add_dynamic_boss_plat(3, (11645.0, 422.0), (11530.0, 526.0), (11530.0, 422.0), 124.0, "s8_boss_dyn_3")

    add_entity("BossSpawn", bevy_point_to_ldtk(11745, 470, 36), [], "s8_architect_spawn")
    add_encounter(
        3,
        11160,
        360,
        11920,
        620,
        "THE ARCHITECT",
        "architect_boss",
        11240.0,
        360.0,
        "s8_encounter_architect",
    )

    # Full-stage BlastZone spanning all 8 Sectors (airtight upper ceiling y = 820 & lower floor y = -180!)
    add_entity(
        "BlastZone",
        bevy_rect_to_ldtk(-360, -180, 12240, 820),
        [
            field_inst("arena_center_x", "Float", 11530.0, 550),
            field_inst("arena_center_y", "Float", 472.0, 551),
        ],
        "stage4_blast_zone",
    )

    # =========================================================================
    # RIFT GATES — paired cyan / gold portals (placed last so earlier entity iids stay stable).
    # Each pair stays inside one stretch between lockdowns: nothing here can carry Levy past
    # the Paradox Chamber (3420..4160), the Singularity Vault (9370..10360) or the boss gate.
    # Every exit is checked in open air and simulated to a safe landing by
    # `src/tests/rift_gates.rs`.
    #
    # Every pair is ONE-WAY (second playtest: a Plasma Blitz along the rejoin deck clipped the
    # gate Levy arrives at there and fired him back up to the relic spire). The ENTRY is the
    # spinning vortex; the EXIT (`exit_only`) is a compact arrival ring he can walk, fall or
    # dash through without being sent anywhere. Every trip leads east and lands where he can walk
    # on; the ENTRY's own exit fields are unused.
    # =========================================================================
    # Pair 1 "Rift Cache" (Sector 1): the first thing behind Levy at the spawn. The entry sits at
    # the street's left dead end; the exit ring floats high above the colonial balcony (out of
    # jump reach) and geysers him straight up through a hidden one-way cache ledge holding three
    # Cores. The way back is on foot: drop through the ledge or walk off its east end to the
    # street. Without the cache wall, holding left drifted him off the ledge's west end, back
    # down onto the street and into the entry again, forever.
    add_rift_gate(1, -292, 54, 30.0, 300.0, "rift1_entry_street_dead_end")
    add_rift_gate(1, -150, 270, 90.0, 560.0, "rift1_exit_cache_geyser", radius=16.0, exit_only=True)
    add_oneway(-235, 384, -65, 390, "rift1_cache_ledge", era="both")
    # The cache's west wall: taller than the geyser flight plus a double jump (feet <= ~490) and
    # than a jump + double jump off the ledge (feet <= ~537), so holding left keeps Levy on the
    # ledge instead of over the edge and back down into the entry.
    add_solid(-251, 384, -235, 560, "rift1_cache_wall", era="both")
    add_core(-205, 414, "rift1_cache_core_1")
    add_core(-150, 414, "rift1_cache_core_2")
    add_core(-95, 414, "rift1_cache_core_3")

    # Pair 2 "Rift Express" (Sector 4 fork hub): the entry hangs over the hub (a jump into it);
    # the exit ring is high in the sky above the R1/R2 gap, out of reach from the rooftops, and
    # fires Levy across the gap and down into the high route's Strider / Enforcer rooftops. If he
    # ever does reach the ring on foot, he just passes through it.
    add_rift_gate(2, 5262, 318, 0.0, 320.0, "rift2_entry_fork_hub")
    add_rift_gate(2, 5545, 700, -10.0, 600.0, "rift2_exit_sky_launch", radius=16.0, exit_only=True)
    # A one-way canopy just over the entry: a jump from the hub still goes up into it, but a
    # fall from above lands on the canopy, and walking off either end misses the disc. Without
    # it, steering west out of the sky ring with a double jump dropped Levy straight back into
    # the entry, again and again.
    add_oneway(5222, 350, 5302, 356, "rift2_entry_canopy", era="both")

    # Pair 3 "Spire Rift" (Sector 4 -> 5): the entry sits in the gap between rooftop 4 and the
    # relic spire, below rooftop level, where a missed jump on the high route (or a walk along
    # the low route's roof) falls into it; it delivers Levy to the west end of the rejoin deck,
    # just before CP #3, so the trip never skips the checkpoint. The arrival ring there fires him
    # gently east along the deck; dashing through it is harmless. (It used to run the other way:
    # a gate hanging over the deck past CP #3 fired anyone who clipped it back up to the spire.)
    add_rift_gate(3, 6322, 300, 76.0, 620.0, "rift3_entry_spire_gap")
    add_rift_gate(3, 6670, 176, 0.0, 150.0, "rift3_exit_rejoin_deck", radius=16.0, exit_only=True)

    return {
        "__header__": {
            "fileType": "LDtk Project JSON",
            "app": "LDtk",
            "doc": "https://ldtk.io/json",
            "schema": "https://ldtk.io/files/JSON_SCHEMA.json",
            "appAuthor": "Sebastien 'deepnight' Benard",
            "appVersion": "1.5.3",
            "url": "https://ldtk.io",
        },
        "iid": make_uuid("project"),
        "jsonVersion": "1.5.3",
        "appBuildId": 473703,
        "nextUid": next(UID),
        "identifierStyle": "Capitalize",
        "toc": [],
        "worldLayout": "Free",
        "worldGridWidth": 256,
        "worldGridHeight": 256,
        "defaultLevelWidth": LEVEL_W,
        "defaultLevelHeight": LEVEL_H,
        "defaultPivotX": 0,
        "defaultPivotY": 0,
        "defaultGridSize": GRID_SIZE,
        "defaultEntityWidth": 16,
        "defaultEntityHeight": 16,
        "bgColor": "#0E0918",
        "defaultLevelBgColor": "#140D22",
        "minifyJson": False,
        "externalLevels": False,
        "exportTiled": False,
        "simplifiedExport": False,
        "imageExportMode": "None",
        "exportLevelBg": True,
        "pngFilePattern": None,
        "backupOnSave": False,
        "backupLimit": 10,
        "backupRelPath": None,
        "levelNamePattern": "Level_%idx",
        "tutorialDesc": None,
        "customCommands": [],
        "flags": [],
        "defs": {
            "layers": [
                {
                    "__type": "Entities",
                    "identifier": "Entities",
                    "type": "Entities",
                    "uid": layer_uid,
                    "doc": None,
                    "uiColor": None,
                    "gridSize": GRID_SIZE,
                    "guideGridWid": 0,
                    "guideGridHei": 0,
                    "displayOpacity": 1,
                    "inactiveOpacity": 0.6,
                    "hideInList": False,
                    "hideFieldsWhenInactive": True,
                    "canSelectWhenInactive": True,
                    "renderInWorldView": True,
                    "pxOffsetX": 0,
                    "pxOffsetY": 0,
                    "parallaxFactorX": 0,
                    "parallaxFactorY": 0,
                    "parallaxScaling": True,
                    "requiredTags": [],
                    "excludedTags": [],
                    "autoTilesKilledByOtherLayerUid": None,
                    "uiFilterTags": [],
                    "useAsyncRender": False,
                    "intGridValues": [],
                    "intGridValuesGroups": [],
                    "autoRuleGroups": [],
                    "autoSourceLayerDefUid": None,
                    "tilesetDefUid": None,
                    "tilePivotX": 0,
                    "tilePivotY": 0,
                    "biomeFieldUid": None,
                }
            ],
            "entities": entity_defs,
            "tilesets": [],
            "enums": [],
            "externalEnums": [],
            "levelFields": [],
        },
        "levels": [
            {
                "identifier": "AegisPrime",
                "iid": make_uuid("level.aegis_prime.v1"),
                "uid": level_uid,
                "worldX": 0,
                "worldY": 0,
                "worldDepth": 0,
                "pxWid": LEVEL_W,
                "pxHei": LEVEL_H,
                "__bgColor": "#140D22",
                "bgColor": None,
                "useAutoIdentifier": False,
                "bgRelPath": None,
                "bgPos": None,
                "bgPivotX": 0.5,
                "bgPivotY": 0.5,
                "__smartColor": "#E11D48",
                "__bgPos": None,
                "externalRelPath": None,
                "fieldInstances": [],
                "layerInstances": [
                    {
                        "__identifier": "Entities",
                        "__type": "Entities",
                        "__cWid": LEVEL_W // GRID_SIZE,
                        "__cHei": LEVEL_H // GRID_SIZE,
                        "__gridSize": GRID_SIZE,
                        "__opacity": 1,
                        "__pxTotalOffsetX": 0,
                        "__pxTotalOffsetY": 0,
                        "__tilesetDefUid": None,
                        "__tilesetRelPath": None,
                        "iid": make_uuid("layer.entities.v1"),
                        "levelId": level_uid,
                        "layerDefUid": layer_uid,
                        "pxOffsetX": 0,
                        "pxOffsetY": 0,
                        "visible": True,
                        "optionalRules": [],
                        "intGridCsv": [],
                        "autoLayerTiles": [],
                        "seed": 208544,
                        "overrideTilesetUid": None,
                        "gridTiles": [],
                        "entityInstances": entities,
                    }
                ],
                "__neighbours": [],
            }
        ],
        "worlds": [],
        "dummyWorldIid": make_uuid("world"),
    }


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "assets" / "levels" / "stage4_aegis_prime.ldtk"
    data = build_aegis_prime()
    out.write_text(json.dumps(data, indent=2), encoding="utf-8")
    ents = data["levels"][0]["layerInstances"][0]["entityInstances"]
    counts: dict[str, int] = {}
    for e in ents:
        ident = e["__identifier"]
        counts[ident] = counts.get(ident, 0) + 1
    relics = sum(
        1
        for e in ents
        if e["__identifier"] == "Collectible"
        and any(f["__identifier"] == "kind" and f["__value"] == "relic" for f in e["fieldInstances"])
    )
    assert relics == 3, f"Expected 3 Secret Relics, found {relics}"
    print(f"Wrote {out} ({len(ents)} entities, {relics} Secret Relics)")
    for k in sorted(counts):
        print(f"  - {k}: {counts[k]}")


if __name__ == "__main__":
    main()
