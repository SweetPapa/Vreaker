#!/usr/bin/env python3
"""Splice named animations from one `.glb` into another, leaving every existing byte of the
target untouched (nodes, meshes, skins, materials, images and existing animations).

Used by `tools/reauthor_rigged_clips.py`: re-exporting a whole rig through Blender's glTF exporter
re-splits mesh vertices and perturbs rest transforms by ~1e-7, which shifts baked sprite pixels.
Appending only the new animation data keeps every existing clip pixel-identical.

Channel targets are remapped by node name. Animations in the target with the same names are
replaced; their data must sit at the tail of the buffer (as written by a previous run of this
tool), so it is truncated cleanly instead of being left behind as orphaned bytes.

Stdlib only, so it runs inside Blender's Python or standalone:
    python3 tools/gltf_append_animations.py --base rig.glb --source anims.glb --out rig.glb
"""

from __future__ import annotations

import argparse
import copy
import json
import struct
from pathlib import Path
from typing import Any

GLB_MAGIC = 0x46546C67  # b"glTF"
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942


def read_glb(path: Path) -> tuple[dict[str, Any], bytearray]:
    data = path.read_bytes()
    magic, version, _length = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC or version != 2:
        raise ValueError(f"{path} is not a glTF 2.0 binary")
    offset = 12
    doc: dict[str, Any] | None = None
    binary = bytearray()
    while offset < len(data):
        chunk_len, chunk_type = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8 : offset + 8 + chunk_len]
        if chunk_type == CHUNK_JSON:
            doc = json.loads(chunk.decode("utf-8"))
        elif chunk_type == CHUNK_BIN and not binary:
            binary = bytearray(chunk)
        offset += 8 + chunk_len
    if doc is None:
        raise ValueError(f"{path} has no JSON chunk")
    if len(doc.get("buffers", [])) > 1:
        raise ValueError(f"{path}: only single-buffer GLBs are supported")
    if doc.get("buffers"):
        del binary[doc["buffers"][0]["byteLength"] :]  # drop chunk padding
    return doc, binary


def write_glb(path: Path, doc: dict[str, Any], binary: bytearray) -> None:
    buffers = doc.get("buffers") or [{}]
    buffers[0]["byteLength"] = len(binary)
    doc["buffers"] = buffers[:1]
    json_bytes = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    json_bytes += b" " * (-len(json_bytes) % 4)
    bin_bytes = bytes(binary) + b"\x00" * (-len(binary) % 4)
    total = 12 + 8 + len(json_bytes) + 8 + len(bin_bytes)
    out = bytearray(struct.pack("<III", GLB_MAGIC, 2, total))
    out += struct.pack("<II", len(json_bytes), CHUNK_JSON) + json_bytes
    out += struct.pack("<II", len(bin_bytes), CHUNK_BIN) + bin_bytes
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(bytes(out))


def _accessors_of(anim: dict[str, Any]) -> set[int]:
    return {s[k] for s in anim["samplers"] for k in ("input", "output")}


def _remove_tail_animations(doc: dict[str, Any], binary: bytearray, names: set[str]) -> int:
    """Removes animations named in `names`; their accessors/bufferViews/bytes must be the tail."""
    anims = doc.get("animations", [])
    doomed = [a for a in anims if a.get("name") in names]
    if not doomed:
        return 0
    keep = [a for a in anims if a.get("name") not in names]
    acc_rm = set().union(*(_accessors_of(a) for a in doomed))
    first_acc = min(acc_rm)
    accessors = doc["accessors"]
    views = doc["bufferViews"]
    tail_accs = set(range(first_acc, len(accessors)))
    bv_rm = {accessors[i]["bufferView"] for i in tail_accs}
    first_bv = min(bv_rm)
    still_used = set().union(*(_accessors_of(a) for a in keep)) if keep else set()
    cut = min(views[i].get("byteOffset", 0) for i in bv_rm)
    keep_end = max((v.get("byteOffset", 0) + v["byteLength"] for v in views[:first_bv]), default=0)
    if (
        acc_rm != tail_accs
        or still_used & tail_accs
        or bv_rm != set(range(first_bv, len(views)))
        or cut < keep_end
    ):
        raise RuntimeError(
            "Animations to replace are not at the tail of the buffer; re-run from the original rig GLB."
        )
    del accessors[first_acc:]
    del views[first_bv:]
    del binary[cut:]
    doc["animations"] = keep
    return len(doomed)


def append_animations(base: Path, source: Path, out: Path, names: list[str]) -> list[str]:
    doc, binary = read_glb(base)
    src, src_bin = read_glb(source)

    node_index: dict[str, int] = {}
    for i, node in enumerate(doc.get("nodes", [])):
        name = node.get("name")
        if name in node_index:
            raise RuntimeError(f"Duplicate node name in base GLB: {name}")
        node_index[name] = i

    wanted = set(names)
    replaced = _remove_tail_animations(doc, binary, wanted)
    accessors = doc.setdefault("accessors", [])
    views = doc.setdefault("bufferViews", [])
    animations = doc.setdefault("animations", [])
    acc_map: dict[int, int] = {}

    def copy_accessor(src_idx: int) -> int:
        if src_idx in acc_map:
            return acc_map[src_idx]
        acc = copy.deepcopy(src["accessors"][src_idx])
        if "sparse" in acc:
            raise RuntimeError("Sparse animation accessors are not supported")
        view = src["bufferViews"][acc["bufferView"]]
        start = view.get("byteOffset", 0)
        chunk = src_bin[start : start + view["byteLength"]]
        binary.extend(b"\x00" * (-len(binary) % 4))  # keep every view 4-byte aligned
        new_view = {k: v for k, v in view.items() if k not in ("buffer", "byteOffset")}
        new_view.update({"buffer": 0, "byteOffset": len(binary)})
        binary.extend(chunk)
        views.append(new_view)
        acc["bufferView"] = len(views) - 1
        accessors.append(acc)
        acc_map[src_idx] = len(accessors) - 1
        return acc_map[src_idx]

    src_nodes = src.get("nodes", [])
    added: list[str] = []
    for anim in src.get("animations", []):
        if anim.get("name") not in wanted:
            continue
        new_anim = copy.deepcopy(anim)
        for sampler in new_anim["samplers"]:
            sampler["input"] = copy_accessor(sampler["input"])
            sampler["output"] = copy_accessor(sampler["output"])
        for channel in new_anim["channels"]:
            src_name = src_nodes[channel["target"]["node"]].get("name")
            if src_name not in node_index:
                raise RuntimeError(f"Animation '{anim['name']}' targets node '{src_name}' missing from base GLB")
            channel["target"]["node"] = node_index[src_name]
        animations.append(new_anim)
        added.append(anim["name"])

    missing = wanted - set(added)
    if missing:
        raise RuntimeError(f"Source GLB lacks animations: {sorted(missing)}")
    write_glb(out, doc, binary)
    print(f"[gltf_append] {base} + {len(added)} animations (replaced {replaced}) -> {out}", flush=True)
    return added


def main() -> None:
    parser = argparse.ArgumentParser(description="Append named animations from one GLB into another.")
    parser.add_argument("--base", required=True, type=Path)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--names", nargs="+", required=True, help="Animation names to copy from --source.")
    args = parser.parse_args()
    append_animations(args.base, args.source, args.out, args.names)


if __name__ == "__main__":
    main()
