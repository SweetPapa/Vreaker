"""Writes an LDtk 1.5.3 project in the same shape as the hand-written stage generators
(`tools/generate_stage*_ldtk.py`): one level, one Entities layer, rectangles in world space."""

from __future__ import annotations

import math
import uuid
from dataclasses import dataclass
from typing import Any

from .engine import TILE, ldtk_frame, loader_schema

PALETTE = {
    "PlayerSpawn": "#33E0FF",
    "SolidBlock": "#F5F2EB",
    "Slope": "#EAB308",
    "OneWayPlatform": "#FACC15",
    "SpikeHazard": "#E11D48",
    "CheckpointBeacon": "#38BDF8",
    "Collectible": "#FDE047",
    "BreakableWall": "#FB923C",
    "EnemySpawn": "#FB7185",
    "EncounterZone": "#BE123C",
    "BlastZone": "#9F1239",
    "WallTurret": "#F59E0B",
}


@dataclass
class WorldEntity:
    """An entity in Bevy world pixels (+Y up) with already-typed fields."""

    ident: str
    min_x: float
    min_y: float
    max_x: float
    max_y: float
    fields: list[tuple[str, str, Any]]  # (name, LDtk type, value)
    tag: str

    @property
    def center(self) -> tuple[float, float]:
        return (self.min_x + self.max_x) * 0.5, (self.min_y + self.max_y) * 0.5


def _uuid(level_id: str, seed: str) -> str:
    return str(uuid.uuid5(uuid.NAMESPACE_DNS, f"velocity-breaker.designed.{level_id}.{seed}"))


def _to_ldtk_rect(e: WorldEntity) -> tuple[int, int, int, int]:
    f = ldtk_frame()
    w = int(round(e.max_x - e.min_x))
    h = int(round(e.max_y - e.min_y))
    lx = int(round(e.min_x - f.origin_x))
    ly = int(round(f.level_height - (e.max_y - f.origin_y)))
    return lx, ly, max(w, 1), max(h, 1)


def _entity_def(ident: str, uid: int) -> dict[str, Any]:
    return {
        "identifier": ident, "doc": None, "tags": [], "exportToToc": False,
        "allowOutOfBounds": True, "uid": uid, "width": 16, "height": 16,
        "resizableX": True, "resizableY": True, "minWidth": None, "maxWidth": None,
        "minHeight": None, "maxHeight": None, "keepAspectRatio": False,
        "tileOpacity": 1.0, "fillOpacity": 0.45, "lineOpacity": 1.0, "hollow": False,
        "color": PALETTE.get(ident, "#94A3B8"), "renderMode": "Rectangle", "showName": True,
        "tilesetId": None, "tileRenderMode": "FitInside", "tileRect": None, "uiTileRect": None,
        "nineSliceBorders": [], "maxCount": 0, "limitScope": "PerLevel",
        "limitBehavior": "MoveLastOne", "pivotX": 0.0, "pivotY": 0.0, "fieldDefs": [],
    }


def build_project(level_id: str, entities: list[WorldEntity]) -> dict[str, Any]:
    frame = ldtk_frame()
    idents = sorted(loader_schema())
    next_uid = 1
    def_uids: dict[str, int] = {}
    defs = []
    for ident in idents:
        def_uids[ident] = next_uid
        defs.append(_entity_def(ident, next_uid))
        next_uid += 1
    layer_uid, level_uid = next_uid, next_uid + 1
    next_uid += 2

    max_x = max(e.max_x for e in entities)
    level_w = int(math.ceil((max_x - frame.origin_x + 128) / 256.0) * 256)
    level_h = int(frame.level_height)

    instances = []
    field_uid = 9000
    for i, e in enumerate(entities):
        lx, ly, w, h = _to_ldtk_rect(e)
        fields = []
        for name, ftype, value in e.fields:
            fields.append({"__identifier": name, "__type": ftype, "__value": value,
                           "__tile": None, "defUid": field_uid, "realEditorValues": []})
            field_uid += 1
        instances.append({
            "__identifier": e.ident, "__grid": [lx // TILE, ly // TILE], "__pivot": [0.0, 0.0],
            "__tags": [], "__tile": None, "__smartColor": PALETTE.get(e.ident, "#94A3B8"),
            "__worldX": lx, "__worldY": ly, "iid": _uuid(level_id, f"ent.{i}.{e.tag}"),
            "width": w, "height": h, "defUid": def_uids[e.ident], "px": [lx, ly],
            "fieldInstances": fields,
        })

    layer = {
        "__type": "Entities", "identifier": "Entities", "type": "Entities", "uid": layer_uid,
        "doc": None, "uiColor": None, "gridSize": TILE, "guideGridWid": 0, "guideGridHei": 0,
        "displayOpacity": 1, "inactiveOpacity": 0.6, "hideInList": False,
        "hideFieldsWhenInactive": True, "canSelectWhenInactive": True, "renderInWorldView": True,
        "pxOffsetX": 0, "pxOffsetY": 0, "parallaxFactorX": 0, "parallaxFactorY": 0,
        "parallaxScaling": True, "requiredTags": [], "excludedTags": [],
        "autoTilesKilledByOtherLayerUid": None, "uiFilterTags": [], "useAsyncRender": False,
        "intGridValues": [], "intGridValuesGroups": [], "autoRuleGroups": [],
        "autoSourceLayerDefUid": None, "tilesetDefUid": None, "tilePivotX": 0, "tilePivotY": 0,
        "biomeFieldUid": None,
    }
    return {
        "__header__": {
            "fileType": "LDtk Project JSON", "app": "LDtk", "doc": "https://ldtk.io/json",
            "schema": "https://ldtk.io/files/JSON_SCHEMA.json",
            "appAuthor": "Sebastien 'deepnight' Benard", "appVersion": "1.5.3",
            "url": "https://ldtk.io",
        },
        "iid": _uuid(level_id, "project"), "jsonVersion": "1.5.3", "appBuildId": 473703,
        "nextUid": next_uid, "identifierStyle": "Capitalize", "toc": [], "worldLayout": "Free",
        "worldGridWidth": 256, "worldGridHeight": 256, "defaultLevelWidth": level_w,
        "defaultLevelHeight": level_h, "defaultPivotX": 0, "defaultPivotY": 0,
        "defaultGridSize": TILE, "defaultEntityWidth": 16, "defaultEntityHeight": 16,
        "bgColor": "#0E0918", "defaultLevelBgColor": "#140D22", "minifyJson": False,
        "externalLevels": False, "exportTiled": False, "simplifiedExport": False,
        "imageExportMode": "None", "exportLevelBg": True, "pngFilePattern": None,
        "backupOnSave": False, "backupLimit": 10, "backupRelPath": None,
        "levelNamePattern": "Level_%idx", "tutorialDesc": None, "customCommands": [], "flags": [],
        "defs": {"layers": [layer], "entities": defs, "tilesets": [], "enums": [],
                 "externalEnums": [], "levelFields": []},
        "levels": [{
            "identifier": "".join(p.capitalize() for p in level_id.split("_")),
            "iid": _uuid(level_id, "level"), "uid": level_uid, "worldX": 0, "worldY": 0,
            "worldDepth": 0, "pxWid": level_w, "pxHei": level_h, "__bgColor": "#140D22",
            "bgColor": None, "useAutoIdentifier": False, "bgRelPath": None, "bgPos": None,
            "bgPivotX": 0.5, "bgPivotY": 0.5, "__smartColor": "#E11D48", "__bgPos": None,
            "externalRelPath": None, "fieldInstances": [],
            "layerInstances": [{
                "__identifier": "Entities", "__type": "Entities", "__cWid": level_w // TILE,
                "__cHei": level_h // TILE, "__gridSize": TILE, "__opacity": 1,
                "__pxTotalOffsetX": 0, "__pxTotalOffsetY": 0, "__tilesetDefUid": None,
                "__tilesetRelPath": None, "iid": _uuid(level_id, "layer"), "levelId": level_uid,
                "layerDefUid": layer_uid, "pxOffsetX": 0, "pxOffsetY": 0, "visible": True,
                "optionalRules": [], "intGridCsv": [], "autoLayerTiles": [], "seed": 208544,
                "overrideTilesetUid": None, "gridTiles": [], "entityInstances": instances,
            }],
            "__neighbours": [],
        }],
        "worlds": [], "dummyWorldIid": _uuid(level_id, "world"),
    }
