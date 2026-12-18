#!/usr/bin/env python3
"""Generates `assets/levels/cryo_conduit.ldtk` — *FULL STAGE 2: THE CRYO CONDUIT*.

A dramatically different, larger (~15,200px playable, +58% longer than Stage 1),
multi-elevation, higher-difficulty 10-Sector Mega Man X x Sonic x Smash flagship stage:

  - Sector 1:  ORBITAL AIRLOCK & GLACIAL PLUNGE (-320 .. 1240, y=340 -> 40)
               High-altitude drop-in, immediate Forge-meltable Cryo Bulkhead,
               massive two-stage Mirror-Ice Alpine Plunge across a sniper canyon, CP #1.
  - Sector 2:  SUPERCONDUCTOR GLIDEWAY & NITROGEN TRENCHES (1240 .. 2640)
               High-speed Mirror-Ice ski-crest ramp + catwalk overpass, timed cryo-vent islands,
               and a Hidden Sub-Trench Ice Vault (y=-52) guarding SECRET RELIC #1/3
               (*WEATHERED POWDER HORN*) with an escape spring launcher.
  - Sector 3:  LOCKDOWN ARENA #1 — "SERVER FARM ALPHA" (2640 .. 3340, y=40)
               700px arena with sunken central icicle pit, 4 Smash platforms & corner springs,
               2 aggressive ambush waves -> CP #2 + Heal.
  - Sector 4:  THE ZIG-ZAG CRYO CHILLER CHIMNEY (3560 .. 4620, y=40 -> 500)
               460px vertical 3-tier switchback fortress with dual vertical lifts,
               3 cross-firing wall turrets, staggered cryo-vents, and summit guards -> CP #3.
  - Sector 5:  THE FROZEN SKY ARCHIPELAGO (4620 .. 6580, y=500 -> 260)
               Floating Mirror-Ice sky islands, diagonal oscillating gondolas, and an
               elevated High Frost Skyway Vault guarding SECRET RELIC #2/3 (*SARAH'S HANDKERCHIEF*)
               -> CP #4.
  - Sector 6:  LOCKDOWN ARENA #2 — "SUB-ZERO COOLANT BRIDGE" (6580 .. 7300, y=260)
               720px elevated arena with twin live staggered Cryo-Vents & 4 catwalks -> CP #5.
  - Sector 7:  THE GREAT CRYO SPLIT (7520 .. 9880) — 2,360px Dual-Altitude Divergence!
               UPPER: Overclocked Conduit Roof (y=378, high-speed boost gaps & long ski descent).
               LOWER: Permafrost Catacombs (y=-20, twin reinforced Forge-meltable Cryo Bulkheads
               guarding SECRET RELIC #3/3 *WOODEN CAVALRY TOY* + turret vault) -> CP #6.
  - Sector 8:  HYPER-VELOCITY CRYO EXPRESSWAY (9880 .. 11520, y=200 -> 120)
               Downhill super-slope into boosted Mirror-Ice tiered overpass, 220px boosted
               abyss leap, 3-beat Cryo-Vent sprint + overhead turret -> CP #7.
  - Sector 9:  LOCKDOWN ARENA #3 — "ABSOLUTE ZERO VAULT" (11520 .. 12280, y=120)
               760px 5-platform 3-WAVE elite endurance gauntlet -> Full 0% Repair!
  - Sector 10A: PERMAFROST ASCENT & SANCTUM BRIDGE (12280 .. 14080, y=120 -> 260)
               Uphill ice ramp, Bulkhead #6, twin synchronized abyss lifts, Royal Guard, CP #8 + Heal.
  - Sector 10B: BOSS SANCTUM — "SUB-ZERO WARDEN: BOREALIS" (14080 .. 14840, y=260)
               Grand 760px Diamond-Platform Mirror-Ice Sanctum + twin corner springs for Borealis!
"""

from __future__ import annotations

import json
import math
import uuid
from pathlib import Path
from typing import Any

LEVEL_W = 20400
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
    return str(uuid.uuid5(uuid.NAMESPACE_DNS, f"velocity-breaker.cryo-conduit.v2.{seed}"))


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


def build_cryo_conduit() -> dict[str, Any]:
    entity_specs = [
        ("PlayerSpawn", "#33E0FF"),
        ("SolidBlock", "#38BDF8"),
        ("Slope", "#67E8F9"),
        ("BoostPad", "#00F5FF"),
        ("JumpPad", "#7DD3FC"),
        ("CheckpointBeacon", "#38BDF8"),
        ("Collectible", "#FDE047"),
        ("BreakableWall", "#60A5FA"),
        ("TimedHazardBeam", "#22D3EE"),
        ("OneWayPlatform", "#93C5FD"),
        ("CollapsingPlatform", "#BAE6FD"),
        ("MovingPlatform", "#2DD4BF"),
        ("SpikeHazard", "#38BDF8"),
        ("WallTurret", "#6366F1"),
        ("EnemySpawn", "#FB7185"),
        ("EncounterZone", "#0EA5E9"),
        ("BossSpawn", "#38BDF8"),
        ("BlastZone", "#A855F7"),
        ("SnowmobileSpawn", "#F59E0B"),
        ("SnowmobileDismountZone", "#F97316"),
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

    def add_solid(x0: float, y0: float, x1: float, y1: float, tag: str, icy: bool = False) -> None:
        assert x1 > x0 and y1 > y0, f"Invalid solid {tag}: ({x0},{y0})..({x1},{y1})"
        fields = [field_inst("icy", "Bool", True, 650)] if icy else []
        add_entity("SolidBlock", bevy_rect_to_ldtk(x0, y0, x1, y1), fields, tag)

    def add_oneway(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        add_entity("OneWayPlatform", bevy_rect_to_ldtk(x0, y0, x1, y1), [], tag)

    def add_collapsing(x0: float, y0: float, x1: float, y1: float, tag: str) -> None:
        add_entity("CollapsingPlatform", bevy_rect_to_ldtk(x0, y0, x1, y1), [], tag)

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

    def add_boost(x0: float, y0: float, x1: float, y1: float, target_speed: float, dir_x: float, tag: str) -> None:
        add_entity(
            "BoostPad",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("target_speed", "Float", float(target_speed), 510),
                field_inst("dir_x", "Float", float(dir_x), 511),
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

    def add_vent(x0: float, y0: float, x1: float, y1: float, phase: float, tag: str) -> None:
        add_entity(
            "TimedHazardBeam",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [field_inst("phase", "Float", float(phase), 645)],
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

    def add_checkpoint(cp_id: int, x: float, floor_y: float, tag: str, snowmobile: bool = False) -> None:
        fields: list[dict[str, Any]] = [field_inst("checkpoint_id", "Int", cp_id, 620)]
        if snowmobile:
            fields.append(field_inst("snowmobile_checkpoint", "Bool", True, 621))
        add_entity(
            "CheckpointBeacon",
            bevy_rect_to_ldtk(x - 10, floor_y, x + 10, floor_y + 44),
            fields,
            tag,
        )

    def add_snowmobile_spawn(x: float, floor_y: float, tag: str) -> None:
        add_entity(
            "SnowmobileSpawn",
            bevy_rect_to_ldtk(x - 36, floor_y, x + 36, floor_y + 38),
            [],
            tag,
        )

    def add_snowmobile_dismount(
        x0: float,
        y0: float,
        x1: float,
        y1: float,
        eject_vx: float,
        eject_vy: float,
        tag: str,
    ) -> None:
        add_entity(
            "SnowmobileDismountZone",
            bevy_rect_to_ldtk(x0, y0, x1, y1),
            [
                field_inst("eject_vx", "Float", float(eject_vx), 660),
                field_inst("eject_vy", "Float", float(eject_vy), 661),
            ],
            tag,
        )

    def add_slope(x0: float, y0: float, x1: float, y1: float, tag: str, icy: bool = True) -> None:
        angle_deg = abs(math.degrees(math.atan2(y1 - y0, x1 - x0)))
        assert angle_deg <= 38.0, f"Slope {tag} too steep ({angle_deg:.1f} deg > 38 deg)"
        min_x, max_x = min(x0, x1), max(x0, x1)
        min_y, max_y = min(y0, y1), max(y0, y1)
        fields = [
            field_inst("start_x", "Float", float(x0), 501),
            field_inst("start_y", "Float", float(y0), 502),
            field_inst("end_x", "Float", float(x1), 503),
            field_inst("end_y", "Float", float(y1), 504),
        ]
        if icy:
            fields.append(field_inst("icy", "Bool", True, 650))
        add_entity(
            "Slope",
            bevy_rect_to_ldtk(min_x, min_y, max_x, max(max_y, min_y + 8)),
            fields,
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
    # SECTOR 1 — DOWNHILL SNOWY MOUNTAIN RIDGE OPENING (-320 .. 1240, y=390 -> 40)
    # Zero generic flat warmup runway! Levy starts atop a high alpine snow ridge
    # feeding immediately into a steep downhill snow-and-ice plunge past patrol
    # bots, hitting a natural cliff kicker ramp over an alpine ravine!
    # =========================================================================
    add_entity("PlayerSpawn", bevy_point_to_ldtk(-230, 412, 24), [], "spawn")
    add_solid(-340, 320, -304, 640, "s1_ridge_left_crag")
    add_solid(-304, 366, -170, 390, "s1_summit_launch_crest")

    # Immediate steep Downhill Snowy-Ice Ridge Slope A (-170,390 -> 150,230, -26.6 deg!)
    add_slope(-170, 390, 150, 230, "s1_ridge_plunge_slope_a", icy=True)
    add_core(-95, 384, "s1_core_pa1")
    add_core(-15, 344, "s1_core_pa2")
    add_core(65, 304, "s1_core_pa3")
    add_enemy(35, 314, "light", "s1_ridge_scout_1")

    # Snowy Alpine Trough + Boost -> Natural Cliff Kicker Ramp over the Alpine Ravine!
    add_solid(150, 206, 280, 230, "s1_ridge_trough", icy=True)
    add_boost(168, 230, 244, 242, 530.0, 1.0, "s1_ridge_boost")
    add_enemy(235, 254, "light", "s1_ridge_scout_2")
    # Natural upward cliff kicker ramp (280,230 -> 420,290, +23.2 deg)
    add_slope(280, 230, 420, 290, "s1_cliff_kicker_ramp", icy=True)
    add_core(360, 294, "s1_core_kicker")

    # Alpine Ravine Leap (420 .. 610) with high core arc + optional sniper cliff perch!
    add_core(480, 324, "s1_core_ravine_1")
    add_core(545, 336, "s1_core_ravine_2")
    add_solid(495, 358, 655, 382, "s1_ravine_cliff_perch")
    add_heal(545, 408, "s1_ravine_heal")
    add_enemy(610, 404, "mage", "s1_ravine_weaver")

    # Second Steep Alpine Mountain Descent (610,210 -> 980,40, -24.7 deg) -> Snowy Base Trail
    add_slope(610, 210, 980, 40, "s1_ridge_plunge_slope_b", icy=True)
    add_core(695, 204, "s1_core_pb1")
    add_core(795, 158, "s1_core_pb2")
    add_core(895, 112, "s1_core_pb3")
    add_solid(980, 16, 1240, 40, "s1_base_trail_floor")
    # Optional Forge-Diamond thermal tutorial: shatter the Ice Barricade or hop the timber bridge!
    add_breakable(1030, 40, 1058, 112, 24.0, "s1_cryo_bulkhead_1")
    add_oneway(1000, 134, 1096, 140, "s1_bulkhead_bypass")
    add_core(1048, 164, "s1_core_bypass")
    add_enemy(1110, 64, "assassin", "s1_intake_phantom")
    add_enemy(1165, 64, "light", "s1_intake_strider")
    add_checkpoint(1, 1205, 40, "s1_cp1")

    # =========================================================================
    # SECTOR 2 — SUPERCONDUCTOR GLIDEWAY & NITROGEN TRENCHES (1240 .. 2640)
    # =========================================================================
    # Replaced Sonic loop with crisp Mirror-Ice ski-crest ramp + upper catwalk traversal!
    add_solid(1240, 16, 1460, 40, "s2_glide_runway_in", icy=True)
    add_boost(1320, 40, 1430, 52, 540.0, 1.0, "s2_glide_boost")
    add_slope(1460, 40, 1580, 104, "s2_glide_ramp_up", icy=True)
    add_solid(1580, 80, 1660, 104, "s2_glide_crest", icy=True)
    add_oneway(1530, 174, 1670, 180, "s2_glide_high_catwalk")
    add_core(1600, 206, "s2_core_crest_high")
    add_slope(1660, 104, 1760, 40, "s2_glide_ramp_down", icy=True)
    add_solid(1740, 16, 1820, 40, "s2_glide_landing", icy=True)
    add_core(1710, 96, "s2_core_glide_exit")
    add_enemy(1780, 64, "heavy", "s2_loop_enforcer")

    # Nitrogen Trench 1 (1820 .. 1930) -> Cryo-Vent Island (1930 .. 2140)
    add_core(1875, 92, "s2_core_trench1")
    add_solid(1930, 16, 2140, 40, "s2_vent_island", icy=True)
    add_vent(2015, 40, 2037, 152, 0.0, "s2_island_vent")
    add_oneway(1965, 118, 2105, 124, "s2_island_overpass")
    add_enemy(2065, 148, "mage", "s2_island_weaver")

    # Nitrogen Trench 2 (2140 .. 2260) -> Split Deck + Hidden Sub-Trench Relic Vault!
    add_core(2200, 92, "s2_core_trench2")
    add_solid(2260, 16, 2640, 40, "s2_upper_bridge", icy=True)
    add_vent(2380, 40, 2402, 152, 1.4, "s2_bridge_vent")
    add_enemy(2480, 64, "assassin", "s2_bridge_phantom")
    add_enemy(2565, 64, "light", "s2_bridge_strider")

    # HIDDEN SUB-TRENCH VAULT (y=-52, 68px clearance beneath y=16 upper bridge) -> RELIC #1/3!
    add_solid(2165, -72, 2500, -52, "s2_subtrench_floor", icy=True)
    add_solid(2500, -72, 2528, 16, "s2_subtrench_backwall")
    add_breakable(2305, -52, 2333, 16, 28.0, "s2_subtrench_icewall")
    add_relic(2400, -24, "s2_relic_1_powder_horn")
    add_core(2452, -24, "s2_subtrench_core")
    add_jump_pad(2185, -52, 2227, -42, 630.0, "s2_subtrench_escape_spring")
    add_oneway(2165, -6, 2235, 0, "s2_subtrench_step")

    # =========================================================================
    # SECTOR 3 — LOCKDOWN ARENA #1: "SERVER FARM ALPHA" (2640 .. 3560, y=40)
    # Asymmetric icy cliff/overhang layout with Collapsing Ice Ledges & slick frost!
    # =========================================================================
    add_solid(2640, 16, 2890, 40, "s3_arena_left", icy=True)
    add_solid(2656, 40, 2806, 98, "s3_arena_icy_cliff_l", icy=True)
    add_solid(2890, -24, 3090, 0, "s3_arena_pit_floor")
    add_spikes(2940, 0, 3040, 12, "s3_arena_pit_spikes")
    add_solid(3090, 16, 3340, 40, "s3_arena_right", icy=True)
    add_collapsing(2895, 68, 3080, 76, "s3_arena_collapse_bridge")
    add_collapsing(3095, 148, 3250, 156, "s3_arena_collapse_overhang_r")
    add_oneway(2745, 186, 2905, 192, "s3_arena_cliff_overhang_l")
    add_jump_pad(3276, 40, 3316, 50, 560.0, "s3_arena_spring_r")
    add_encounter(
        1,
        2640,
        40,
        3340,
        360,
        "SERVER FARM ALPHA",
        "cryo_server_farm",
        2740.0,
        40.0,
        "s3_encounter_1",
    )
    add_solid(3340, 16, 3560, 40, "s3_exit_deck")
    add_checkpoint(2, 3425, 40, "s3_cp2")
    add_heal(3495, 64, "s3_exit_heal")

    # =========================================================================
    # SECTOR 4 — GLACIER RIDGE EXPRESSWAY (3560 .. 11560, ~7,700px RIDEABLE!)
    # FULL 20–25 SECOND SIGNATURE PLAYABLE 2085 SNOWMOBILE SET-PIECE!
    # 4 legs of rolling alpine downhill speedways, 4 dramatic cliff-ramp chasm
    # jumps, 4 patrol drone packs to plow through, 5 breakable ice barricades,
    # spiked boulder slaloms, mid-course Snowmobile Checkpoint #3B, high-skill
    # upper ramp arc for SECRET RELIC #2/3 (*SARAH'S HANDKERCHIEF*), and a
    # dramatic cliff-kicker vault where the unmanned snowmobile rockets forward
    # and explodes through the climax ice barricade!
    # =========================================================================
    # --- LEG 1 (3560 .. 5260): Staging Pad, Barricade Smash #1, Chasm #1 & Slalom ---
    add_solid(3560, 16, 4040, 40, "s4_snowmobile_staging_pad")
    add_checkpoint(3, 3610, 40, "s4_cp3_snowmobile", snowmobile=True)
    add_snowmobile_spawn(3680, 40, "s4_snowmobile_mount")
    add_core(3820, 74, "s4_sm_core_1")
    add_core(3910, 74, "s4_sm_core_2")
    add_core(4000, 74, "s4_sm_core_3")

    # Rising Snow Ridge & Breakable Ice Barricade #1 (4040,40 -> 4280,120, +18.4 deg)
    add_slope(4040, 40, 4280, 120, "s4_sm_ramp_1", icy=False)
    add_breakable(4130, 70, 4158, 164, 24.0, "s4_sm_ice_barricade_1")
    add_core(4215, 134, "s4_sm_core_lip1")

    # Glacier Ravine Jump #1 (4280 .. 4500) -> Downhill Ice Landing Chute (4500 .. 4820)
    add_core(4355, 188, "s4_sm_ravine1_c1")
    add_core(4425, 198, "s4_sm_ravine1_c2")
    add_slope(4500, 110, 4820, 60, "s4_sm_landing_chute", icy=True)
    add_enemy(4650, 110, "light", "s4_sm_drone_1")
    add_enemy(4755, 92, "light", "s4_sm_drone_2")
    add_core(4700, 118, "s4_sm_chute_core")

    # Alpine Hazard Slalom #1: Spiked Boulders + Patrol Drone + Ice Barricade #2 (4820 .. 5260, y=60)
    add_solid(4820, 36, 5260, 60, "s4_sm_slalom_deck")
    add_spikes(4925, 60, 4972, 74, "s4_sm_spikes_1")
    add_core(4948, 126, "s4_sm_hop_core_1")
    add_enemy(5038, 84, "light", "s4_sm_drone_3")
    add_spikes(5098, 60, 5142, 74, "s4_sm_spikes_2")
    add_core(5120, 126, "s4_sm_hop_core_2")
    add_breakable(5202, 60, 5232, 148, 28.0, "s4_sm_ice_barricade_2")

    # --- LEG 2 (5260 .. 7680): Downhill Glacier Speedway, Chasm #2 & Upper Keepsake Arc! ---
    # Rolling Downhill Ice Speedway (5260,60 -> 5680,-20, -10.8 deg) + Drone Pack #2!
    add_slope(5260, 60, 5680, -20, "s4_sm_downhill_speedway_2", icy=True)
    add_boost(5290, 48, 5360, 60, 580.0, 1.0, "s4_sm_speedway2_boost")
    add_enemy(5460, 44, "light", "s4_sm_pack2_drone_1")
    add_enemy(5555, 26, "light", "s4_sm_pack2_drone_2")
    add_enemy(5645, 10, "light", "s4_sm_pack2_drone_3")
    add_core(5505, 58, "s4_sm_speedway2_c1")
    add_core(5600, 40, "s4_sm_speedway2_c2")

    # Alpine Kicker Ramp #2 (5680,-20 -> 5960,112, +25.2 deg) -> Glacier Chasm Jump #2 (5960 .. 6220)!
    add_slope(5680, -20, 5960, 112, "s4_sm_kicker_ramp_2", icy=True)
    add_core(5850, 96, "s4_sm_kicker2_lead")
    add_core(6040, 186, "s4_sm_chasm2_arc1")
    add_core(6130, 198, "s4_sm_chasm2_arc2")

    # Snowy Landing Descent (6220,104 -> 6580,50) + Ice Barricade #3 + Drone
    add_slope(6220, 104, 6580, 50, "s4_sm_landing_slope_2", icy=False)
    add_breakable(6340, 74, 6368, 168, 28.0, "s4_sm_ice_barricade_3")
    add_enemy(6480, 90, "light", "s4_sm_slope2_drone")
    add_core(6425, 118, "s4_sm_slope2_core")

    # Slalom Deck #2: Spiked Boulders + Patrol Drone (6580 .. 7080, y=50)
    add_solid(6580, 26, 7080, 50, "s4_sm_slalom_deck_2")
    add_spikes(6705, 50, 6752, 64, "s4_sm_spikes_3")
    add_core(6728, 116, "s4_sm_hop_core_3")
    add_enemy(6820, 74, "light", "s4_sm_slalom2_drone")
    add_spikes(6910, 50, 6956, 64, "s4_sm_spikes_4")
    add_core(6933, 116, "s4_sm_hop_core_4")

    # High-Skill Upper Ramp Jump Arc -> SECRET RELIC #2/3 (*SARAH'S HANDKERCHIEF*)!
    # The arc that reaches the keepsake starts with a jump in the first 40 % of the kicker
    # (x 7080..7150); a jump at the lip sails 60-80 px over it. Breadcrumb cores trace that early
    # arc from mid-ramp to the ridge so a rider sees where to go before flying past
    # (src/tests/cryo_breadcrumbs.rs rides it on this geometry, with and without Turbo).
    add_slope(7080, 50, 7260, 152, "s4_sm_relic_kicker", icy=True)
    add_boost(7085, 50, 7152, 64, 595.0, 1.0, "s4_sm_kicker_boost")
    add_core(7210, 186, "s4_sm_kicker_trail_1")
    add_core(7260, 214, "s4_sm_kicker_trail_2")
    add_core(7312, 232, "s4_sm_upper_arc_1")
    add_core(7370, 250, "s4_sm_kicker_trail_3")

    # UPPER HIGH-SKILL SKY-BRIDGE (7370 .. 7640, y=214): an early jump off the kicker lands on it,
    # collecting the keepsake.
    add_solid(7370, 192, 7640, 214, "s4_sm_high_relic_ridge", icy=True)
    add_core(7430, 248, "s4_sm_relic_lead")
    add_relic(7505, 250, "s4_relic_2_handkerchief")
    add_heal(7575, 248, "s4_sm_relic_heal")

    # LOWER SAFE EXPRESSWAY ROUTE (7310 .. 7680, y=80) + Mid-Course Snowmobile Checkpoint #3B!
    add_solid(7310, 56, 7680, 80, "s4_sm_lower_expressway")
    add_enemy(7430, 104, "light", "s4_sm_lower_drone")
    add_core(7485, 118, "s4_sm_lower_core")
    add_spikes(7532, 80, 7574, 94, "s4_sm_lower_spikes")
    add_checkpoint(9, 7620, 80, "s4_cp3b_snowmobile_mid", snowmobile=True)

    # --- LEG 3 (7680 .. 9920): Glacial Canyon Plunge, Chasm #3, Barricades #4 & #5, Drone Pack #3 ---
    # Sweeping Canyon Plunge (7680,80 -> 8120,0, -10.3 deg) + Drone Pack #3 + Barricade #4!
    add_slope(7680, 80, 8120, 0, "s4_sm_canyon_plunge_3", icy=True)
    add_enemy(7830, 76, "light", "s4_sm_pack3_drone_1")
    add_enemy(7940, 56, "light", "s4_sm_pack3_drone_2")
    add_breakable(7990, 16, 8018, 112, 28.0, "s4_sm_ice_barricade_4")
    add_enemy(8065, 32, "light", "s4_sm_pack3_drone_3")
    add_core(7885, 88, "s4_sm_canyon3_c1")

    # Canyon Floor Boost Deck (8120 .. 8460, y=0) -> Steep Glacier Kicker #3 (8460,0 -> 8720,118)
    add_solid(8120, -24, 8460, 0, "s4_sm_canyon_deck_3", icy=True)
    add_boost(8180, 0, 8255, 12, 600.0, 1.0, "s4_sm_canyon3_boost")
    add_spikes(8320, 0, 8368, 14, "s4_sm_spikes_5")
    add_core(8344, 68, "s4_sm_hop_core_5")
    add_slope(8460, 0, 8720, 118, "s4_sm_kicker_ramp_3", icy=True)
    add_core(8625, 110, "s4_sm_kicker3_lead")

    # Glacier Chasm Jump #3 (8720 .. 8980, 260px sky leap!) -> Alpine Mesa (8980 .. 9460, y=100)
    add_core(8805, 194, "s4_sm_chasm3_arc1")
    add_core(8895, 206, "s4_sm_chasm3_arc2")
    add_solid(8980, 76, 9460, 100, "s4_sm_alpine_mesa_3")
    add_enemy(9115, 124, "light", "s4_sm_mesa_drone_1")
    add_enemy(9235, 124, "light", "s4_sm_mesa_drone_2")
    add_spikes(9315, 100, 9360, 114, "s4_sm_spikes_6")
    add_core(9338, 168, "s4_sm_hop_core_6")
    add_breakable(9405, 100, 9435, 192, 30.0, "s4_sm_ice_barricade_5")

    # Rolling Ridge Plunge #4 (9460,100 -> 9920,40, -7.4 deg) + Drone Duo
    add_slope(9460, 100, 9920, 40, "s4_sm_ridge_plunge_4", icy=True)
    add_enemy(9660, 96, "light", "s4_sm_plunge4_drone_1")
    add_enemy(9800, 78, "light", "s4_sm_plunge4_drone_2")
    add_core(9730, 110, "s4_sm_plunge4_c1")

    # --- LEG 4 (9920 .. 11560): Summit Chasm Jump #4, Drone Pack #4 & Heroic Eject-Crash! ---
    add_slope(9920, 40, 10180, 150, "s4_sm_kicker_ramp_4", icy=True)
    add_boost(9935, 44, 10005, 58, 595.0, 1.0, "s4_sm_kicker4_boost")
    add_core(10260, 224, "s4_sm_chasm4_arc1")
    add_core(10345, 232, "s4_sm_chasm4_arc2")

    # Pre-Summit Alpine Runway (10430 .. 10820, y=110) + Drone Pack #4 + Spiked Boulder
    add_solid(10430, 86, 10820, 110, "s4_sm_presummit_deck")
    add_enemy(10555, 134, "light", "s4_sm_pack4_drone_1")
    add_enemy(10655, 134, "light", "s4_sm_pack4_drone_2")
    add_spikes(10730, 110, 10775, 124, "s4_sm_spikes_7")
    add_core(10752, 178, "s4_sm_hop_core_7")

    # Final Sweeping Mountain Climb & Dramatic Cliff Kicker Dismount (10820 .. 11560)
    add_slope(10820, 110, 11100, 210, "s4_sm_final_climb", icy=False)
    add_core(10920, 174, "s4_sm_climb_c1")
    add_core(11020, 210, "s4_sm_climb_c2")
    add_solid(11100, 186, 11220, 210, "s4_sm_final_runway", icy=True)
    add_enemy(11155, 234, "light", "s4_sm_final_drone")
    # Dramatic Cliff Kicker Ramp (11220,210 -> 11320,266, +29.2 deg!)
    add_slope(11220, 210, 11320, 266, "s4_sm_cliff_dismount_kicker", icy=True)
    # Dismount trigger vaults Levy in a heroic flip while the unmanned snowmobile rockets forward!
    add_snowmobile_dismount(11280, 232, 11348, 368, 245.0, 470.0, "s4_sm_dismount_zone")
    add_core(11375, 344, "s4_sm_vault_arc_1")
    add_core(11425, 356, "s4_sm_vault_arc_2")

    # Glacier Summit Landing Deck (11430 .. 11560, y=260) — Unmanned Snowmobile explodes through Barricade!
    add_solid(11430, 236, 11560, 260, "s4_sm_landing_deck")
    add_breakable(11436, 260, 11468, 356, 44.0, "s4_sm_climax_ice_barricade")
    add_checkpoint(4, 11500, 260, "s5_cp4", snowmobile=False)
    add_heal(11535, 284, "s4_sm_exit_heal")

    # Shift offset for Sectors 6–10B following the expanded 3x Snowmobile course!
    S = 4980

    # =========================================================================
    # SECTOR 6 — LOCKDOWN ARENA #2: "SUB-ZERO COOLANT BRIDGE" (11560 .. 12500)
    # Asymmetric cryo cliff ridge + Collapsing Ice Overhangs + staggered Cryo-Vents!
    # =========================================================================
    add_solid(6580 + S, 236, 7300 + S, 260, "s6_arena_deck", icy=True)
    add_solid(6604 + S, 260, 6785 + S, 308, "s6_arena_ridge_l", icy=True)
    add_vent(6845 + S, 260, 6865 + S, 352, 0.0, "s6_arena_vent_l")
    add_vent(7135 + S, 260, 7155 + S, 352, 1.7, "s6_arena_vent_r")
    add_oneway(6665 + S, 396, 6825 + S, 402, "s6_arena_overhang_l")
    add_collapsing(6885 + S, 344, 7045 + S, 352, "s6_arena_collapse_mid")
    add_collapsing(7095 + S, 404, 7255 + S, 412, "s6_arena_collapse_r")
    add_encounter(
        2,
        6580 + S,
        260,
        7300 + S,
        590,
        "SUB-ZERO COOLANT BRIDGE",
        "cryo_coolant_bridge",
        6680.0 + S,
        260.0,
        "s6_encounter_2",
    )
    add_solid(7300 + S, 236, 7520 + S, 260, "s6_exit_deck")
    add_checkpoint(5, 7390 + S, 260, "s6_cp5")
    add_heal(7460 + S, 284, "s6_exit_heal")

    # =========================================================================
    # SECTOR 7 — THE GREAT CRYO SPLIT (12500 .. 14860) — 2,360px DUAL-ALTITUDE!
    # =========================================================================
    add_solid(7520 + S, 236, 7760 + S, 260, "s7_fork_hub", icy=True)
    add_jump_pad(7630 + S, 260, 7674 + S, 270, 600.0, "s7_spring_to_roof")

    # --- UPPER ROUTE: OVERCLOCKED CONDUIT ROOF (y=378) ---
    add_solid(7760 + S, 356, 8180 + S, 378, "s7_roof_1", icy=True)
    add_vent(7890 + S, 378, 7912 + S, 488, 0.0, "s7_roof_vent1")
    add_vent(8030 + S, 378, 8052 + S, 488, 1.2, "s7_roof_vent2")
    add_enemy(8085 + S, 402, "assassin", "s7_roof_phantom")
    add_boost(8100 + S, 378, 8170 + S, 390, 550.0, 1.0, "s7_roof_boost")
    add_oneway(8230 + S, 372, 8300 + S, 378, "s7_roof_gap_safety")
    add_core(8265 + S, 434, "s7_core_roof_gap")

    add_solid(8350 + S, 356, 8920 + S, 378, "s7_roof_2", icy=True)
    add_spikes(8420 + S, 378, 8480 + S, 390, "s7_roof_spikes1")
    add_spikes(8740 + S, 378, 8800 + S, 390, "s7_roof_spikes2")
    add_oneway(8470 + S, 456, 8730 + S, 462, "s7_roof_catwalk")
    add_core(8540 + S, 486, "s7_core_roof_cat")
    add_enemy(8600 + S, 486, "mage", "s7_roof_weaver")
    add_enemy(8620 + S, 402, "heavy", "s7_roof_enforcer")

    # Long Exhilarating Mirror-Ice Roof Descent
    add_slope(8920 + S, 378, 9430 + S, 200, "s7_roof_descent", icy=True)
    add_core(9040 + S, 360, "s7_core_rd1")
    add_core(9180 + S, 310, "s7_core_rd2")
    add_core(9320 + S, 260, "s7_core_rd3")

    # --- LOWER ROUTE: PERMAFROST CATACOMBS (y=-20) -> SECRET RELIC #3/3! ---
    add_solid(7780 + S, 40, 7960 + S, 60, "s7_catacomb_entry", icy=True)
    add_slope(7960 + S, 60, 8140 + S, -20, "s7_catacomb_drop_slope", icy=True)
    add_core(8050 + S, 46, "s7_core_cat_drop")
    add_solid(8140 + S, -44, 9130 + S, -20, "s7_catacomb_hall", icy=True)
    add_spikes(8230 + S, -20, 8300 + S, -8, "s7_catacomb_spikes")
    add_oneway(8235 + S, 36, 8295 + S, 42, "s7_catacomb_spike_hop")
    add_enemy(8420 + S, 4, "heavy", "s7_cat_enforcer")
    add_enemy(8510 + S, 4, "light", "s7_cat_strider")
    add_oneway(8380 + S, 72, 8560 + S, 78, "s7_cat_perch")
    add_enemy(8465 + S, 96, "mage", "s7_cat_weaver")

    # Twin Reinforced Forge-Meltable Cryo Bulkheads sealing the Catacomb Vault!
    add_solid(8610 + S, 72, 8910 + S, 96, "s7_cat_vault_ceiling")
    add_breakable(8610 + S, -20, 8640 + S, 72, 36.0, "s7_cat_bulkhead_1")
    add_vent(8718 + S, -20, 8740 + S, 70, 0.8, "s7_cat_vault_vent")
    add_turret(8806 + S, 36, -1.0, "s7_cat_vault_turret")
    add_breakable(8820 + S, -20, 8848 + S, 72, 38.0, "s7_cat_bulkhead_2")
    add_relic(8935 + S, 8, "s7_relic_3_cavalry_toy")
    add_heal(8990 + S, 8, "s7_cat_vault_heal")
    add_core(9040 + S, 8, "s7_cat_vault_core")

    # Catacomb Escape Ascent -> solid stone ledges over pit so tapping Down never drops Levy!
    add_jump_pad(9070 + S, -20, 9114 + S, -10, 640.0, "s7_cat_escape_spring")
    add_solid(9150 + S, 84, 9270 + S, 106, "s7_cat_escape_mid")
    add_solid(9300 + S, 178, 9430 + S, 200, "s7_cat_escape_top")

    # Rejoin Hub (y=200)
    add_solid(9430 + S, 176, 9880 + S, 200, "s7_rejoin_hub")
    add_checkpoint(6, 9690 + S, 200, "s7_cp6")
    add_heal(9780 + S, 224, "s7_rejoin_heal")

    # =========================================================================
    # SECTOR 8 — HYPER-VELOCITY CRYO EXPRESSWAY
    # =========================================================================
    add_slope(9880 + S, 200, 10240 + S, 120, "s8_super_slope", icy=True)
    add_core(9980 + S, 206, "s8_core_s1")
    add_core(10090 + S, 182, "s8_core_s2")
    add_core(10190 + S, 160, "s8_core_s3")

    add_solid(10240 + S, 96, 10740 + S, 120, "s8_express_runway", icy=True)
    add_boost(10280 + S, 120, 10390 + S, 132, 560.0, 1.0, "s8_express_boost_in")
    add_oneway(10415 + S, 194, 10555 + S, 200, "s8_express_tier1")
    add_oneway(10530 + S, 256, 10650 + S, 262, "s8_express_tier2")
    add_core(10590 + S, 286, "s8_core_express_high")
    add_boost(10645 + S, 120, 10725 + S, 132, 580.0, 1.0, "s8_express_boost_out")

    # 220px Boosted Nitrogen Abyss -> solid safety island (never drop-through over pit!)
    add_solid(10815 + S, 142, 10895 + S, 166, "s8_abyss_safety")
    add_core(10790 + S, 226, "s8_core_ab1")
    add_core(10855 + S, 244, "s8_core_ab2")
    add_core(10920 + S, 226, "s8_core_ab3")

    # 3-Beat Cryo-Vent & Turret Sprint Deck (y=120)
    add_solid(10960 + S, 96, 11520 + S, 120, "s8_sprint_deck", icy=True)
    add_vent(11075 + S, 120, 11097 + S, 232, 0.0, "s8_sprint_vent1")
    add_oneway(11115 + S, 198, 11195 + S, 204, "s8_sprint_perch1")
    add_enemy(11155 + S, 228, "assassin", "s8_sprint_phantom")
    add_vent(11220 + S, 120, 11242 + S, 232, 1.0, "s8_sprint_vent2")
    add_oneway(11260 + S, 198, 11340 + S, 204, "s8_sprint_perch2")
    add_core(11300 + S, 228, "s8_core_sprint")
    add_vent(11365 + S, 120, 11387 + S, 232, 2.0, "s8_sprint_vent3")
    add_enemy(11420 + S, 144, "heavy", "s8_sprint_enforcer")
    add_solid(11495 + S, 220, 11520 + S, 320, "s8_turret_bulkhead")  # 100px walk-under clearance!
    add_turret(11485 + S, 250, -1.0, "s8_sprint_turret")
    add_checkpoint(7, 11465 + S, 120, "s8_cp7")

    # =========================================================================
    # SECTOR 9 — LOCKDOWN ARENA #3: "ABSOLUTE ZERO VAULT"
    # Asymmetric glacial dais on right + overhanging Collapsing Ice Ledges!
    # =========================================================================
    add_solid(11520 + S, 96, 12280 + S, 120, "s9_vault_deck", icy=True)
    add_solid(12040 + S, 120, 12255 + S, 174, "s9_vault_glacial_dais_r", icy=True)
    add_oneway(11585 + S, 202, 11735 + S, 208, "s9_p_left_overhang")
    add_collapsing(11775 + S, 248, 11945 + S, 256, "s9_collapse_mid")
    add_collapsing(11955 + S, 326, 12125 + S, 334, "s9_collapse_high_r")
    add_oneway(11655 + S, 312, 11790 + S, 318, "s9_p_high_l")
    add_jump_pad(11544 + S, 120, 11584 + S, 130, 580.0, "s9_spring_l")
    add_encounter(
        3,
        11520 + S,
        120,
        12280 + S,
        460,
        "ABSOLUTE ZERO VAULT",
        "cryo_vault",
        11625.0 + S,
        120.0,
        "s9_encounter_3",
    )

    # =========================================================================
    # SECTOR 10A — PERMAFROST ASCENT & SANCTUM BRIDGE
    # =========================================================================
    add_slope(12280 + S, 120, 12560 + S, 220, "s10a_ascent_ramp", icy=True)
    add_core(12380 + S, 186, "s10a_core_r1")
    add_core(12480 + S, 222, "s10a_core_r2")

    add_solid(12560 + S, 196, 12960 + S, 220, "s10a_vanguard_deck", icy=True)
    add_breakable(12700 + S, 220, 12730 + S, 300, 36.0, "s10a_bulkhead_6")
    add_heal(12775 + S, 244, "s10a_vanguard_heal")
    add_enemy(12835 + S, 244, "heavy", "s10a_vanguard_enforcer")
    add_enemy(12910 + S, 244, "mage", "s10a_vanguard_weaver")

    # Final Synchronized Abyss Crossing
    add_moving(13010 + S, 218, 13090 + S, 224, 100.0, 22.0, 1.65, "s10a_lift_a")
    add_core(13095 + S, 268, "s10a_core_la")
    add_solid(13190 + S, 216, 13280 + S, 240, "s10a_abyss_pillar", icy=True)
    add_enemy(13235 + S, 264, "assassin", "s10a_pillar_phantom")
    add_core(13235 + S, 308, "s10a_core_pillar")
    add_moving(13315 + S, 238, 13395 + S, 244, 100.0, 20.0, 1.75, "s10a_lift_b")
    add_core(13400 + S, 286, "s10a_core_lb")

    # Sanctum Approach Bridge (y=260)
    add_solid(13480 + S, 236, 14080 + S, 260, "s10a_sanctum_bridge", icy=True)
    add_vent(13600 + S, 260, 13622 + S, 370, 0.4, "s10a_bridge_vent")
    add_enemy(13710 + S, 284, "heavy", "s10a_royal_enforcer")
    add_enemy(13795 + S, 284, "assassin", "s10a_royal_phantom")
    add_checkpoint(8, 13900 + S, 260, "s10a_cp8")
    add_heal(13995 + S, 284, "s10a_pre_boss_heal")

    # =========================================================================
    # SECTOR 10B — OPEN-AIR FROZEN GLACIER AMPHITHEATER / SUMMIT CRATER:
    #              "SUB-ZERO WARDEN: BOREALIS" (open winter sky!)
    # =========================================================================
    add_solid(14080 + S, 236, 14840 + S, 260, "s10b_sanctum_deck", icy=True)
    add_solid(14840 + S, 236, 14896 + S, 540, "s10b_crater_rim_r")
    add_solid(14896 + S, 236, 14952 + S, 430, "s10b_crater_outer_crag_r")
    add_oneway(14170 + S, 336, 14295 + S, 342, "s10b_boss_pl")
    add_oneway(14625 + S, 336, 14750 + S, 342, "s10b_boss_pr")
    add_oneway(14410 + S, 326, 14510 + S, 332, "s10b_boss_pmid")
    add_oneway(14385 + S, 412, 14535 + S, 418, "s10b_boss_ptop")
    add_jump_pad(14106 + S, 260, 14148 + S, 270, 580.0, "s10b_boss_spring_l")
    add_jump_pad(14772 + S, 260, 14814 + S, 270, 580.0, "s10b_boss_spring_r")
    add_entity("BossSpawn", bevy_point_to_ldtk(14675 + S, 294, 32), [], "s10b_boss_spawn")
    add_encounter(
        4,
        14080 + S,
        260,
        14840 + S,
        640,
        "SUB-ZERO WARDEN: BOREALIS",
        "borealis_boss",
        14180.0 + S,
        260.0,
        "s10b_encounter_borealis",
    )

    # Full-stage BlastZone spanning all 10 Sectors with generous +1100 sky headroom
    add_entity(
        "BlastZone",
        bevy_rect_to_ldtk(-360, -180, 14980 + S, 1100),
        [
            field_inst("arena_center_x", "Float", 14460.0 + S, 550),
            field_inst("arena_center_y", "Float", 360.0, 551),
        ],
        "stage2_blast_zone",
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
        "bgColor": "#081020",
        "defaultLevelBgColor": "#0B162C",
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
                "identifier": "TheCryoConduit",
                "iid": make_uuid("level.cryo_conduit.v2"),
                "uid": level_uid,
                "worldX": 0,
                "worldY": 0,
                "worldDepth": 0,
                "pxWid": LEVEL_W,
                "pxHei": LEVEL_H,
                "__bgColor": "#0B162C",
                "bgColor": None,
                "useAutoIdentifier": False,
                "bgRelPath": None,
                "bgPos": None,
                "bgPivotX": 0.5,
                "bgPivotY": 0.5,
                "__smartColor": "#38BDF8",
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
                        "iid": make_uuid("layer.entities.v2"),
                        "levelId": level_uid,
                        "layerDefUid": layer_uid,
                        "pxOffsetX": 0,
                        "pxOffsetY": 0,
                        "visible": True,
                        "optionalRules": [],
                        "intGridCsv": [],
                        "autoLayerTiles": [],
                        "seed": 208522,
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
    out = Path(__file__).resolve().parent.parent / "assets" / "levels" / "cryo_conduit.ldtk"
    data = build_cryo_conduit()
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
    print(f"Generated {out} ({len(ents)} entities across 10 Sectors, {LEVEL_W}x{LEVEL_H})")
    print("Breakdown:", dict(sorted(counts.items())))


if __name__ == "__main__":
    main()
