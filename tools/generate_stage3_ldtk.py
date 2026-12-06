#!/usr/bin/env python3
"""Generates `assets/levels/stage3_orbital_spire.ldtk` — *STAGE 3: THE ORBITAL SPIRE*.

8-Sector sky-piercing 2085 Directorate orbital transit elevator & storm-wracked solar arrays
(~10,200px playable) showcasing three deterministic 60 Hz mechanics (`WindZone`, `MagRail`,
`ElevatorShaft`), strict dark-storm-indigo vs bright-titanium/gold vs electric-violet contrast,
3 hidden 1700s Keepsakes, 2 Lockdown Arenas, and the open-air Spire Summit rival duel vs VEX-9!

  - Sector 1: Sky-Dock Apron (-320 .. 960, y=20)
              Boarding apron, cracked Breakable Bulkhead, first MagRail chasm + gentle Updraft intro.
  - Sector 2: Solar Array Crossing (960 .. 2260, y=20 -> 140)
              Tilted solar collector slopes, cyclic Crosswinds (2.5s ON / 1.5s OFF), 2 Wall Turrets,
              high Updraft Solar Mast holding SECRET RELIC #1/3 (*WEATHERED TIN CUP*), CP #1.
  - Sector 3: Lockdown Arena #1 — "THE CAPACITOR DECK" (2260 .. 2980, y=140)
              720px arena with 3 Smash platforms + twin side Updraft WindZones, 2 fast waves -> CP #2 + Heal.
  - Sector 4: Mag-Rail Expressway & Storm Fork (3200 .. 4960, y=140)
              Extended MagRail sky chasm splitting into High Route (chained Updrafts + Breakable Vault
              holding SECRET RELIC #2/3 *HAND-CARVED WOODEN HORSE*) vs Low Route (Maintenance Conduit
              with Timed Arc Beams + Slag Enforcer) -> CP #3 + Heal.
  - Sector 5: Cyclone Turbine Shaft (4960 .. 6160, y=140 -> 340 -> 140)
              Vertical wall-jump climb through cyclic Updrafts & Crosswinds, moving lift, Arc Weaver
              crown guards, sweeping solar chute down to Elevator Boarding Dock -> CP #4.
  - Sector 6: The Orbital Ascent — Rising Combat Lift (6160 .. 7180, y=140 -> 480)
              Wide multi-platform rising ElevatorShaft with open side sky blast zones, 2 airborne/mobile
              combat waves, optional side balcony holding SECRET RELIC #3/3 (*WORN LEATHER JOURNAL*),
              and Disembark Deck.
  - Sector 7: High-Voltage Concourse — Lockdown Arena #2 (7180 .. 8280, y=480 -> 340)
              4-platform arena with twin inward MagRail edges, elite wave -> Full 0% Heal -> CP #5.
  - Sector 8: Lightning Bridge & Spire Summit — Boss VEX-9 (8280 .. 9860, y=340)
              Storm-lit MagRail sky leap -> CP #6 + Full Heal -> Open-air Battlefield Spire Summit
              with 3 Smash platforms & open-sky blast zones for *DIRECTORATE ACE: VEX-9*!
"""

from __future__ import annotations

import json
import math
import uuid
from pathlib import Path
from typing import Any

LEVEL_W = 10600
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
    return str(uuid.uuid5(uuid.NAMESPACE_DNS, f"velocity-breaker.orbital-spire.v1.{seed}"))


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


def build_orbital_spire() -> dict[str, Any]:
    entity_specs = [
        ("PlayerSpawn", "#33E0FF"),
        ("SolidBlock", "#CBD5E1"),
        ("Slope", "#EAB308"),
        ("BoostPad", "#A855F7"),
        ("JumpPad", "#FACC15"),
        ("WindZone", "#E0F2FE"),
        ("MagRail", "#C084FC"),
        ("ElevatorShaft", "#F59E0B"),
        ("ArenaTransitHazard", "#F59E0B"),
        ("CheckpointBeacon", "#38BDF8"),
        ("Collectible", "#FDE047"),
        ("BreakableWall", "#A855F7"),
        ("TimedHazardBeam", "#D946EF"),
        ("LightningStrikeHazard", "#E879F9"),
        ("OneWayPlatform", "#FACC15"),
        ("MovingPlatform", "#94A3B8"),
        ("SpikeHazard", "#C084FC"),
        ("WallTurret", "#6366F1"),
        ("EnemySpawn", "#FB7185"),
        ("EncounterZone", "#9333EA"),
        ("BossSpawn", "#C084FC"),
        ("BlastZone", "#7C3AED"),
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

    def add_solid(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        assert x1 > x0 and y1 > y0, f"Invalid solid {tag}: ({x0},{y0})..({x1},{y1})"
        add_entity("SolidBlock", bevy_rect_to_ldtk(x0, y0, x1, y1), [], tag)

    def add_oneway(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        add_entity("OneWayPlatform", bevy_rect_to_ldtk(x0, y0, x1, y1), [], tag)

    def add_moving(
        x0: float,
        y0: float,
        x1: float,
        y1: float,
        travel_x: float,
        travel_y: float,
        speed: float,
        tag: str,
    ) -> None:
        add_entity(
            "MovingPlatform",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("travel_x", "Float", float(travel_x), 520),
                field_inst("travel_y", "Float", float(travel_y), 521),
                field_inst("speed", "Float", float(speed), 522),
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

    def add_wind(
        x0: float,
        y0: float,
        x1: float,
        y1: float,
        dir_x: float,
        dir_y: float,
        force: float,
        on_secs: float,
        off_secs: float,
        phase: float,
        tag: str,
    ) -> None:
        add_entity(
            "WindZone",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("dir_x", "Float", float(dir_x), 700),
                field_inst("dir_y", "Float", float(dir_y), 701),
                field_inst("force", "Float", float(force), 702),
                field_inst("on_secs", "Float", float(on_secs), 703),
                field_inst("off_secs", "Float", float(off_secs), 704),
                field_inst("phase", "Float", float(phase), 705),
            ],
            tag,
        )

    def add_elevator(
        shaft_id: int,
        x0: float,
        start_y: float,
        x1: float,
        end_y: float,
        speed: float,
        tag: str,
    ) -> None:
        # Rectangle spans the full deck width at start_y (16px thick) with explicit end_y & speed fields
        add_entity(
            "ElevatorShaft",
            bevy_rect_to_ldtk(x0, start_y - 16.0, x1, start_y),
            [
                field_inst("shaft_id", "Int", shaft_id, 720),
                field_inst("end_y", "Float", float(end_y), 721),
                field_inst("speed", "Float", float(speed), 722),
            ],
            tag,
        )

    def add_transit_hazard(
        x0: float,
        x1: float,
        lane_y: float,
        speed: float,
        initial_delay: float,
        tag: str,
    ) -> None:
        add_entity(
            "ArenaTransitHazard",
            bevy_rect_to_ldtk(x0, lane_y - 10.0, x1, lane_y + 10.0),
            [
                field_inst("speed", "Float", float(speed), 730),
                field_inst("initial_delay", "Float", float(initial_delay), 731),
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

    def add_arc_beam(x0: float, y0: float, x1: float, y1: float, phase: float, tag: str) -> None:
        add_entity(
            "TimedHazardBeam",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("phase", "Float", float(phase), 645)],
            tag,
        )

    def add_lightning(
        x: float,
        floor_y: float,
        phase: float = 0.0,
        idle_secs: float = 3.1,
        zone_triggered: bool = False,
        tag: str = "lightning",
    ) -> None:
        add_entity(
            "LightningStrikeHazard",
            bevy_rect_to_ldtk(x - 22.0, floor_y, x + 22.0, floor_y + 270.0),
            [
                field_inst("phase", "Float", float(phase), 740),
                field_inst("idle_secs", "Float", float(idle_secs), 741),
                field_inst("zone_triggered", "Bool", bool(zone_triggered), 742),
            ],
            tag,
        )

    def add_breakable(x0: float, y0: float, x1: float, y1: float, hp: float, tag: str) -> None:
        add_entity(
            "BreakableWall",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("hp", "Float", float(hp), 640)],
            tag,
        )

    def add_spikes(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        add_entity("SpikeHazard", bevy_rect_to_ldtk(x0, y0, x1, y1), [], tag)

    def add_turret(x: float, y: float, facing: float, tag: str) -> None:
        add_entity(
            "WallTurret",
            bevy_point_to_ldtk(x, y, 20),
            [field_inst("facing", "Float", float(facing), 530)],
            tag,
        )

    def add_enemy(x: float, y: float, archetype: str, tag: str) -> None:
        add_entity(
            "EnemySpawn",
            bevy_point_to_ldtk(x, y, 24),
            [field_inst("archetype", "String", archetype, 540)],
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
    # SECTOR 1 — EXPOSED EXTERIOR SKY-DOCK CATWALK (-320 .. 960, y=112 -> 20)
    # Opens directly on an exposed storm-battered sky-dock pier with immediate
    # MagRail + storm Updraft launch and live platform lightning strikes!
    # =========================================================================
    add_entity("PlayerSpawn", bevy_point_to_ldtk(-240, 136, 24), [], "spawn")
    add_solid(-336, 92, -310, 178, "s1_sky_dock_rail_l")
    # Narrow exposed exterior sky-dock catwalk suspended over storm clouds (y = 112)
    add_solid(-310, 92, 42, 112, "s1_exposed_sky_dock")
    add_oneway(-210, 184, -100, 190, "s1_dock_catwalk")
    add_core(-155, 214, "s1_core_1")

    # Immediate Mag-Rail launch (-115 .. 38) -> roaring storm Updraft WindZone over Sky Chasm!
    add_mag_rail(-115, 112, 38, 124, 1.0, 783.0, "s1_intro_magrail")
    add_wind(72, 20, 196, 305, 0.0, 1.0, 1520.0, 0.0, 0.0, 0.0, "s1_intro_updraft")
    add_solid(108, 94, 168, 114, "s1_chasm_safety")
    add_core(92, 192, "s1_core_arc1")
    add_core(142, 216, "s1_core_arc2")
    add_core(194, 192, "s1_core_arc3")

    # Exterior Spire Storm Apron (255 .. 575, y = 84) with Live Platform Lightning #1!
    add_solid(255, 60, 575, 84, "s1_storm_apron")
    add_enemy(355, 108, "light", "s1_dock_strider_1")
    add_lightning(395, 84, phase=0.8, idle_secs=3.0, zone_triggered=False, tag="s1_lightning_1")
    add_breakable(450, 84, 478, 158, 26.0, "s1_dock_bulkhead")
    add_oneway(415, 178, 535, 184, "s1_bulkhead_bypass")
    add_heal(515, 108, "s1_dock_heal")
    add_core(515, 208, "s1_core_2")

    # Fast drop chute onto Lower Spire Deck (630 .. 960, y = 20) + Zone-Triggered Lightning #2!
    add_slope(560, 84, 655, 20, "s1_apron_drop_slope")
    add_solid(630, -4, 960, 20, "s1_landing_deck")
    add_enemy(740, 44, "light", "s1_landing_strider")
    add_lightning(805, 20, phase=0.0, idle_secs=2.9, zone_triggered=True, tag="s1_lightning_2")
    add_oneway(780, 102, 910, 108, "s1_landing_perch")
    add_enemy(845, 132, "mage", "s1_landing_weaver")

    # =========================================================================
    # SECTOR 2 — SOLAR ARRAY CROSSING (960 .. 2260, y = 20 -> 140)
    # =========================================================================
    # Tilted Solar Collector Panel A (960,20 -> 1180,90, +17.6 deg)
    add_slope(960, 20, 1180, 90, "s2_solar_slope_a")
    add_core(1035, 76, "s2_core_sa1")
    add_core(1115, 102, "s2_core_sa2")

    add_solid(1180, 66, 1370, 90, "s2_solar_pad_1")
    add_enemy(1290, 114, "assassin", "s2_solar_phantom")
    add_lightning(1270, 90, phase=0.5, idle_secs=3.1, zone_triggered=False, tag="s2_lightning_1")

    # Cyclic Crosswind Gap (2.5s ON / 1.5s OFF) across suspended solar panels
    add_wind(1370, 50, 1630, 280, -1.0, 0.0, 860.0, 2.5, 1.5, 0.0, "s2_cyclic_headwind")
    add_solid(1435, 74, 1565, 98, "s2_solar_catwalk")
    add_core(1500, 134, "s2_core_wind1")

    add_solid(1620, 66, 1900, 90, "s2_solar_pad_2")
    add_lightning(1745, 90, phase=0.0, idle_secs=3.0, zone_triggered=True, tag="s2_lightning_2")
    add_solid(1868, 178, 1898, 260, "s2_turret_pylon_1")  # 88px walk-under clearance
    add_turret(1858, 208, -1.0, "s2_turret_1")
    add_enemy(1775, 114, "light", "s2_solar_strider")

    # HIGH SOLAR MAST -> SECRET RELIC #1/3 (*WEATHERED TIN CUP*)!
    add_wind(1640, 90, 1735, 360, 0.0, 1.0, 1700.0, 0.0, 0.0, 0.0, "s2_mast_updraft")
    add_oneway(1745, 272, 1925, 278, "s2_solar_mast_deck")
    add_relic(1835, 304, "s2_relic_1_tin_cup")
    add_core(1785, 304, "s2_core_mast1")
    add_core(1885, 304, "s2_core_mast2")

    # Tilted Solar Panel B (1900,90 -> 2080,140) with cyclic Tailwind boost!
    add_slope(1900, 90, 2080, 140, "s2_solar_slope_b")
    add_wind(1900, 100, 2120, 290, 1.0, 0.0, 780.0, 2.5, 1.5, 1.2, "s2_cyclic_tailwind")
    add_core(1990, 148, "s2_core_sb1")

    add_solid(2080, 116, 2260, 140, "s2_cp1_deck")
    add_solid(2224, 240, 2254, 326, "s2_turret_pylon_2")  # 100px walk-under clearance
    add_turret(2214, 270, -1.0, "s2_turret_2")
    add_checkpoint(1, 2165, 140, "s2_cp1")

    # =========================================================================
    # SECTOR 3 — LOCKDOWN ARENA #1: "THE CAPACITOR DECK" (2260 .. 3200, y=140)
    # High-altitude Mute-City transit arena: asymmetric landing pads, side updrafts,
    # and a telegraphed horizontal Sky-Shuttle flyby streaking across mid-stage!
    # =========================================================================
    add_solid(2260, 116, 2980, 140, "s3_capacitor_deck")
    add_oneway(2360, 214, 2515, 220, "s3_arena_pad_l")
    add_oneway(2735, 196, 2885, 202, "s3_arena_pad_r")
    add_oneway(2580, 310, 2730, 316, "s3_arena_antenna_top")
    add_wind(2276, 140, 2350, 355, 0.0, 1.0, 1680.0, 0.0, 0.0, 0.0, "s3_arena_updraft_l")
    add_wind(2890, 140, 2964, 355, 0.0, 1.0, 1680.0, 0.0, 0.0, 0.0, "s3_arena_updraft_r")
    add_transit_hazard(2275, 2965, 256.0, 520.0, 2.2, "s3_arena_sky_shuttle")
    add_encounter(
        1,
        2260,
        140,
        2980,
        480,
        "THE CAPACITOR DECK",
        "spire_capacitor",
        2360.0,
        140.0,
        "s3_encounter_capacitor",
    )
    add_solid(2980, 116, 3200, 140, "s3_exit_deck")
    add_checkpoint(2, 3070, 140, "s3_cp2")
    add_heal(3145, 164, "s3_exit_heal")

    # =========================================================================
    # SECTOR 4 — MAG-RAIL EXPRESSWAY & STORM FORK (3200 .. 4960, y = 140)
    # =========================================================================
    add_solid(3200, 116, 3560, 140, "s4_magrail_runway")
    add_mag_rail(3270, 140, 3548, 152, 1.0, 783.0, "s4_express_magrail")
    # Massive 280px open-air Sky Chasm (3560 .. 3840) with center safety updraft!
    add_wind(3650, 60, 3750, 310, 0.0, 1.0, 1460.0, 0.0, 0.0, 0.0, "s4_chasm_updraft")
    add_solid(3665, 124, 3735, 148, "s4_chasm_safety")
    add_core(3615, 210, "s4_core_leap1")
    add_core(3700, 240, "s4_core_leap2")
    add_core(3785, 210, "s4_core_leap3")

    # Storm Fork Hub (3840 .. 4040)
    add_solid(3840, 116, 4040, 140, "s4_fork_hub")
    add_enemy(3930, 164, "light", "s4_fork_strider")
    add_lightning(3920, 140, phase=1.1, idle_secs=3.0, zone_triggered=False, tag="s4_lightning_hub")

    # --- HIGH ROUTE: STORM SKYWAY (y = 304) -> SECRET RELIC #2/3 (*HAND-CARVED WOODEN HORSE*) ---
    add_wind(3950, 140, 4040, 370, 0.0, 1.0, 1740.0, 0.0, 0.0, 0.0, "s4_high_updraft_1")
    add_oneway(4060, 298, 4255, 304, "s4_high_catwalk_1")
    add_enemy(4160, 328, "assassin", "s4_high_phantom")
    add_core(4120, 336, "s4_core_high1")
    add_wind(4270, 220, 4360, 415, 0.0, 1.0, 1680.0, 0.0, 0.0, 0.0, "s4_high_updraft_2")
    add_core(4315, 368, "s4_core_high2")
    add_solid(4380, 280, 4710, 304, "s4_high_vault_deck")
    add_lightning(4440, 304, phase=0.6, idle_secs=2.9, zone_triggered=False, tag="s4_lightning_skyway")
    add_breakable(4485, 304, 4513, 384, 32.0, "s4_high_vault_bulkhead")
    add_relic(4580, 332, "s4_relic_2_wooden_horse")
    add_heal(4645, 332, "s4_high_vault_heal")

    # --- LOW ROUTE: ENCLOSED MAINTENANCE CONDUIT (y = 140) ---
    add_solid(4040, 116, 4720, 140, "s4_low_conduit_floor")
    add_solid(4140, 248, 4380, 272, "s4_low_conduit_ceil")
    add_arc_beam(4215, 140, 4237, 248, 0.0, "s4_low_arc_1")
    add_core(4310, 176, "s4_core_low1")
    add_arc_beam(4395, 140, 4417, 248, 1.4, "s4_low_arc_2")
    add_enemy(4525, 164, "heavy", "s4_low_enforcer")
    add_enemy(4625, 164, "mage", "s4_low_weaver")

    # Rejoin Deck (4720 .. 4960) -> CP #3 + Heal
    add_solid(4720, 116, 4960, 140, "s4_rejoin_deck")
    add_checkpoint(3, 4815, 140, "s4_cp3")
    add_heal(4895, 164, "s4_rejoin_heal")

    # =========================================================================
    # SECTOR 5 — CYCLONE TURBINE SHAFT (4960 .. 6350, y = 140 -> 340 -> 140)
    # =========================================================================
    add_solid(4960, 116, 5380, 140, "s5_shaft_base")
    add_solid(5112, 248, 5140, 440, "s5_shaft_wall_left")   # 108px doorway beneath
    add_solid(5360, 140, 5388, 340, "s5_shaft_wall_right")
    add_spikes(5318, 140, 5358, 152, "s5_shaft_corner_spikes")

    # Roaring vertical cyclic Updraft + crosswind + moving lift + wall-jump sightlines!
    add_wind(5165, 140, 5330, 385, 0.0, 1.0, 1660.0, 2.8, 1.2, 0.0, "s5_turbine_updraft")
    add_wind(5140, 215, 5360, 305, -1.0, 0.0, 740.0, 2.2, 1.6, 0.8, "s5_turbine_crosswind")
    add_moving(5205, 195, 5285, 201, 0.0, 118.0, 1.75, "s5_turbine_lift")
    add_oneway(5144, 244, 5212, 250, "s5_shaft_shelf_l")
    add_oneway(5272, 334, 5356, 340, "s5_shaft_shelf_top")
    add_core(5245, 224, "s5_core_shaft1")
    add_core(5245, 286, "s5_core_shaft2")
    add_core(5245, 346, "s5_core_shaft3")

    # Turbine Crown Deck (5360 .. 5680, y = 340)
    add_solid(5360, 316, 5680, 340, "s5_crown_deck")
    add_enemy(5485, 364, "mage", "s5_crown_weaver")
    add_enemy(5585, 364, "assassin", "s5_crown_phantom")
    add_core(5535, 412, "s5_core_crown")

    # Fast Solar Descent Chute (5680,340 -> 6000,140, -32.0 deg) -> Elevator Boarding Dock
    add_slope(5680, 340, 6000, 140, "s5_descent_chute")
    add_core(5765, 316, "s5_core_ch1")
    add_core(5860, 256, "s5_core_ch2")
    add_core(5945, 204, "s5_core_ch3")

    add_solid(6000, 116, 6350, 140, "s5_elevator_dock")
    add_checkpoint(4, 6105, 140, "s5_cp4")
    add_heal(6195, 164, "s5_dock_heal")
    add_enemy(6275, 164, "light", "s5_dock_strider")

    # =========================================================================
    # SECTOR 6 — THE ORBITAL ASCENT: RISING COMBAT LIFT (6350 .. 7180, y=140->480)
    # =========================================================================
    # Wide 380px Rising Multi-Platform Transit Elevator (6370 .. 6750, start_y=140 -> end_y=480)
    # Open sky blast zones on BOTH left & right once airborne so you can Smash bots into the storm!
    add_elevator(1, 6370.0, 140.0, 6750.0, 480.0, 38.0, "s6_orbital_elevator")
    add_core(6560, 230, "s6_core_elev1")
    add_core(6560, 340, "s6_core_elev2")
    add_core(6560, 450, "s6_core_elev3")

    # Optional Left Side Maintenance Balcony -> SECRET RELIC #3/3 (*WORN LEATHER JOURNAL*)!
    add_oneway(6145, 418, 6310, 424, "s6_secret_balcony")
    add_relic(6225, 450, "s6_relic_3_leather_journal")
    add_core(6180, 450, "s6_core_balc1")
    add_wind(6275, 260, 6360, 510, 0.0, 1.0, 1680.0, 0.0, 0.0, 0.0, "s6_balcony_return_updraft")

    # Top Disembark Deck (6770 .. 7100, y = 480)
    add_solid(6770, 456, 7100, 480, "s6_disembark_deck")
    add_heal(6900, 504, "s6_disembark_heal")
    add_enemy(7015, 504, "light", "s6_disembark_strider")

    # =========================================================================
    # SECTOR 7 — HIGH-VOLTAGE CONCOURSE: LOCKDOWN ARENA #2 (7100 .. 8280)
    # =========================================================================
    # Descent Ramp (7100,480 -> 7340,340, -30.2 deg)
    add_slope(7100, 480, 7340, 340, "s7_concourse_ramp")
    add_core(7180, 464, "s7_core_r1")
    add_core(7265, 414, "s7_core_r2")

    # 760px Lockdown Arena #2: Asymmetric transit bay + left MagRail + side Updraft + Sky-Shuttle flyby!
    add_solid(7340, 316, 8100, 340, "s7_concourse_deck")
    add_solid(7845, 340, 8080, 388, "s7_arena_transit_bay_r")
    add_mag_rail(7362, 340, 7488, 352, 1.0, 740.0, "s7_arena_magrail_l")
    add_wind(7355, 340, 7428, 540, 0.0, 1.0, 1660.0, 0.0, 0.0, 0.0, "s7_arena_updraft_l")
    add_oneway(7445, 424, 7600, 430, "s7_arena_gantry_l")
    add_oneway(7675, 502, 7835, 508, "s7_arena_gantry_top")
    add_transit_hazard(7355, 8085, 456.0, 560.0, 2.0, "s7_arena_sky_shuttle")
    add_encounter(
        2,
        7340,
        340,
        8100,
        660,
        "HIGH-VOLTAGE SKY-BARGE",
        "spire_concourse",
        7440.0,
        340.0,
        "s7_encounter_concourse",
    )
    add_solid(8100, 316, 8280, 340, "s7_exit_deck")
    add_checkpoint(5, 8190, 340, "s7_cp5")

    # =========================================================================
    # SECTOR 8 — LIGHTNING BRIDGE & SPIRE SUMMIT: BOSS VEX-9 (8280 .. 9860)
    # =========================================================================
    add_solid(8280, 316, 8580, 340, "s8_bridge_launch")
    add_lightning(8430, 340, phase=0.4, idle_secs=2.8, zone_triggered=False, tag="s8_lightning_approach_1")
    add_mag_rail(8335, 340, 8568, 352, 1.0, 783.0, "s8_bridge_magrail")
    # Storm-lit Lightning Bridge Sky Leap (8580 .. 8820, 240px) + Updraft
    add_wind(8655, 220, 8755, 480, 0.0, 1.0, 1500.0, 0.0, 0.0, 0.0, "s8_bridge_updraft")
    add_solid(8670, 326, 8740, 350, "s8_bridge_safety")
    add_core(8630, 410, "s8_core_br1")
    add_core(8705, 432, "s8_core_br2")
    add_core(8780, 410, "s8_core_br3")

    # Pre-Boss Staging Deck -> CP #6 + Full Heal + crackling Summit storm bolt!
    add_solid(8820, 316, 9100, 340, "s8_staging_deck")
    add_lightning(8865, 340, phase=0.0, idle_secs=2.9, zone_triggered=True, tag="s8_lightning_summit")
    add_checkpoint(6, 8935, 340, "s8_cp6")
    add_heal(9025, 364, "s8_pre_boss_heal")

    # OPEN-AIR SPIRE SUMMIT (9100 .. 9840, y = 340) — Battlefield 3-Platform Rival Duel vs VEX-9!
    # Main arena floor is 100% solid SolidRect across the entire entry & summit deck (9095 .. 9790)
    # so tapping Down on the arena edge can NEVER drop Levy into the storm abyss!
    add_solid(9095, 316, 9155, 340, "s8_summit_entry_bridge")
    add_solid(9150, 316, 9790, 340, "s8_summit_deck")
    # Battlefield Tri-Platform Formation
    add_oneway(9230, 424, 9365, 430, "s8_boss_plat_l")
    add_oneway(9575, 424, 9710, 430, "s8_boss_plat_r")
    add_oneway(9400, 500, 9540, 506, "s8_boss_plat_top")
    add_entity("BossSpawn", bevy_point_to_ldtk(9645, 364, 32), [], "s8_vex9_spawn")
    add_encounter(
        3,
        9100,
        340,
        9840,
        740,
        "DIRECTORATE ACE: VEX-9",
        "vex9_boss",
        9180.0,
        340.0,
        "s8_encounter_vex9",
    )

    # Full-stage BlastZone spanning all 8 Sectors with generous +1100 sky headroom
    # and open-sky side Ring-Out past x=10040 on the Spire Summit!
    add_entity(
        "BlastZone",
        bevy_rect_to_ldtk(-360, -180, 10040, 1100),
        [
            field_inst("arena_center_x", "Float", 9470.0, 550),
            field_inst("arena_center_y", "Float", 440.0, 551),
        ],
        "stage3_blast_zone",
    )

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
        "bgColor": "#0A0918",
        "defaultLevelBgColor": "#110F26",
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
                "identifier": "TheOrbitalSpire",
                "iid": make_uuid("level.orbital_spire.v1"),
                "uid": level_uid,
                "worldX": 0,
                "worldY": 0,
                "worldDepth": 0,
                "pxWid": LEVEL_W,
                "pxHei": LEVEL_H,
                "__bgColor": "#110F26",
                "bgColor": None,
                "useAutoIdentifier": False,
                "bgRelPath": None,
                "bgPos": None,
                "bgPivotX": 0.5,
                "bgPivotY": 0.5,
                "__smartColor": "#A855F7",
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
                        "seed": 208533,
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
    out = Path(__file__).resolve().parent.parent / "assets" / "levels" / "stage3_orbital_spire.ldtk"
    data = build_orbital_spire()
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
        and any(f["__value"] == "relic" for f in e["fieldInstances"])
    )
    assert relics == 3, f"Expected exactly 3 Secret Relics, got {relics}"
    print(f"Generated {out} ({len(ents)} entities across 8 Sectors, {LEVEL_W}x{LEVEL_H})")
    print("Breakdown:", dict(sorted(counts.items())))


if __name__ == "__main__":
    main()
