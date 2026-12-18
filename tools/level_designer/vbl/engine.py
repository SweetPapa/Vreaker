"""Facts about the game read straight from the Rust source, so the tools never drift from it.

- Physics constants come from `PhysicsConfig::default()` in `src/physics/mod.rs`.
- The LDtk entity vocabulary (identifiers and typed fields) comes from `hydrate_ldtk_entities`
  in `src/level/mod.rs`.
- The LDtk coordinate frame comes from the `LDTK_*` constants in `src/level/mod.rs`.
"""

from __future__ import annotations

import math
import re
from dataclasses import dataclass
from functools import cache
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
TILE = 16

_FIELD_KIND = {"float": "Float", "int": "Int", "bool": "Bool", "string": "String"}


def _read(rel: str) -> str:
    return (REPO / rel).read_text(encoding="utf-8")


@cache
def physics_defaults() -> dict[str, float]:
    src = _read("src/physics/mod.rs")
    m = re.search(r"impl Default for PhysicsConfig \{.*?Self \{(.*?)\}\s*\}\s*\}", src, re.S)
    if not m:
        raise RuntimeError("PhysicsConfig::default() not found in src/physics/mod.rs")
    return {k: float(v) for k, v in re.findall(r"(\w+):\s*(-?[\d.]+)", m.group(1))}


@cache
def player_half_extents() -> tuple[float, float]:
    src = _read("src/physics/mod.rs")
    m = re.search(r"PLAYER_FOOT_HALF_EXTENTS: Vec2 = Vec2::new\(([\d.]+), ([\d.]+)\)", src)
    return (float(m.group(1)), float(m.group(2))) if m else (10.0, 18.0)


@dataclass(frozen=True)
class RiftGateRules:
    """`RiftGate` placement constants from `src/physics/geometry.rs`."""

    default_radius: float
    min_radius: float
    max_radius: float
    exit_clearance: float


@cache
def rift_gate_rules() -> RiftGateRules:
    src = _read("src/physics/geometry.rs")
    radius = re.search(r"pub const DEFAULT_RADIUS: f32 = ([\d.]+);", src)
    clamp = re.search(r"radius: radius\.clamp\(([\d.]+), ([\d.]+)\)", src)
    clearance = re.search(r"pub const RIFT_EXIT_CLEARANCE: f32 = ([\d.]+);", src)
    if not (radius and clamp and clearance):
        raise RuntimeError("RiftGate constants not found in src/physics/geometry.rs")
    return RiftGateRules(
        float(radius.group(1)), float(clamp.group(1)), float(clamp.group(2)), float(clearance.group(1))
    )


@dataclass(frozen=True)
class LdtkFrame:
    level_height: float
    origin_x: float
    origin_y: float

    @property
    def world_min_y(self) -> float:
        return self.origin_y

    @property
    def world_max_y(self) -> float:
        return self.origin_y + self.level_height


@cache
def ldtk_frame() -> LdtkFrame:
    src = _read("src/level/mod.rs")

    def const(name: str) -> float:
        m = re.search(rf"pub const {name}: f32 = (-?[\d.]+);", src)
        if not m:
            raise RuntimeError(f"{name} not found in src/level/mod.rs")
        return float(m.group(1))

    return LdtkFrame(const("LDTK_LEVEL_HEIGHT"), const("LDTK_ORIGIN_X"), const("LDTK_ORIGIN_Y"))


@cache
def loader_schema() -> dict[str, dict[str, str]]:
    """Every LDtk identifier the loader hydrates, with the type of each field it reads."""
    src = _read("src/level/mod.rs")
    start = src.index("fn hydrate_ldtk_entities")
    end = src.index("\nfn ", start + 10)
    body = src[start:end]
    parts = re.split(r'\n\s*"(\w+)" => \{', body)
    schema: dict[str, dict[str, str]] = {}
    for i in range(1, len(parts), 2):
        fields: dict[str, str] = {}
        for kind, name in re.findall(r'(float|int|bool|string)_field\(inst, "(\w+)"', parts[i + 1]):
            fields[name] = _FIELD_KIND[kind]
        schema[parts[i]] = fields
    return schema


@cache
def encounter_presets() -> set[str]:
    src = _read("src/level/mod.rs")
    start = src.index("fn build_encounter_waves")
    end = src.index("\nfn ", start + 10)
    return set(re.findall(r'\n\s*"(\w+)" => \(', src[start:end]))


ARCHETYPES = {
    "light": "LightStriker",
    "heavy": "HeavyBrawler",
    "assassin": "ShadowAssassin",
    "mage": "ArcaneZoner",
}


@dataclass(frozen=True)
class Metrics:
    """Movement envelope in tiles, from the physics constants (ballistics only)."""

    gravity: float
    jump_v: float
    air_jump_v: float
    wall_jump_vy: float
    run: float
    sprint: float
    coyote: float

    @property
    def jump_height_tiles(self) -> float:
        return self.jump_v**2 / (2 * self.gravity) / TILE

    @property
    def double_jump_height_tiles(self) -> float:
        return (self.jump_v**2 + self.air_jump_v**2) / (2 * self.gravity) / TILE

    def single_jump_reach_tiles(self, rise_tiles: float, speed: float) -> float | None:
        """Horizontal tiles covered by a full jump that lands `rise_tiles` higher (or lower if
        negative), at constant horizontal `speed`. None if the height is out of reach."""
        h = rise_tiles * TILE
        disc = self.jump_v**2 - 2 * self.gravity * h
        if disc < 0:
            return None
        t = (self.jump_v + math.sqrt(disc)) / self.gravity
        return (speed * (t + self.coyote)) / TILE

    def double_jump_reach_tiles(self, rise_tiles: float, speed: float) -> float | None:
        """Jump, air jump at the apex, land `rise_tiles` higher."""
        h1 = self.jump_v**2 / (2 * self.gravity)
        t1 = self.jump_v / self.gravity
        h = rise_tiles * TILE - h1
        disc = self.air_jump_v**2 - 2 * self.gravity * h
        if disc < 0:
            return None
        t2 = (self.air_jump_v + math.sqrt(disc)) / self.gravity
        return (speed * (t1 + t2 + self.coyote)) / TILE


@cache
def metrics() -> Metrics:
    p = physics_defaults()
    return Metrics(
        gravity=p["gravity"],
        jump_v=p["jump_velocity"],
        air_jump_v=p["double_jump_velocity"],
        wall_jump_vy=p["wall_jump_vy"],
        run=p["run_max_speed"],
        sprint=p["sprint_max_speed"],
        coyote=p["coyote_time"],
    )
