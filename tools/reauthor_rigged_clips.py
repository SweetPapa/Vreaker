#!/usr/bin/env python3
"""Re-author Levy's moveset-v2 combat clips onto an EXISTING rigged `.glb`, without re-rigging.

Re-rigging re-skins the mesh and re-retargets every clip, so it drifts whenever the rigger changes.
Re-exporting the whole rig through Blender's glTF exporter also drifts (it re-splits mesh vertices
and perturbs rest transforms), which moves baked sprite pixels. So this entry point:
  1. imports the already-rigged GLB and (re)authors only the actions in
     `combat_anim_author.LEVY_MOVESET_V2_ACTIONS` on its armature,
  2. exports just those actions to a temporary GLB (rigger's exact glTF settings),
  3. splices those animations into a byte-preserving copy of the input GLB
     (`tools/gltf_append_animations.py`), replacing earlier copies of the same clips.
Every existing node, mesh, skin, material and animation stays byte-identical, so a re-bake leaves
every existing sprite frame pixel-identical.

Usage (headless):
    blender --background --python tools/reauthor_rigged_clips.py -- \
        --input raw_assets/characters/levy_rigged.glb \
        --out raw_assets/characters/levy_rigged.glb

Then bake as usual (see `tools/rig_and_bake_roster.py`, step 2).
"""

from __future__ import annotations

import argparse
import pathlib
import sys
import tempfile

import bpy

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import combat_anim_author  # noqa: E402
from gltf_append_animations import append_animations  # noqa: E402
from rig_character_blender import export_rigged_glb  # noqa: E402


def parse_args() -> argparse.Namespace:
    argv = sys.argv
    argv = argv[argv.index("--") + 1 :] if "--" in argv else []
    parser = argparse.ArgumentParser(description="Re-author moveset-v2 clips on an existing rigged GLB.")
    parser.add_argument("--input", required=True, type=pathlib.Path, help="Existing rigged .glb (e.g. levy_rigged.glb).")
    parser.add_argument("--out", required=True, type=pathlib.Path, help="Output .glb (may equal --input).")
    parser.add_argument("--preset", choices=["levy"], default="levy", help="Character preset (only Levy has v2 clips).")
    parser.add_argument("--height", type=float, default=None, help="Override H (defaults to the skinned body's rest height).")
    return parser.parse_args(argv)


def skinned_body_height(arm_obj: bpy.types.Object) -> float:
    """H as measured by the rigger: top of the skinned body mesh in rest pose (armature space)."""
    heights = [
        max((obj.matrix_local @ v.co).z for v in obj.data.vertices)
        for obj in bpy.data.objects
        if obj.type == "MESH" and obj.parent == arm_obj and obj.parent_type == "OBJECT" and len(obj.data.vertices) > 0
    ]
    if not heights:
        raise RuntimeError("No skinned body mesh parented to the armature; pass --height explicitly.")
    return max(heights)


def main() -> None:
    args = parse_args()
    if not args.input.exists():
        raise FileNotFoundError(f"Missing rigged GLB: {args.input}")

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(args.input.resolve()))
    armatures = [o for o in bpy.data.objects if o.type == "ARMATURE"]
    if len(armatures) != 1:
        raise RuntimeError(f"Expected exactly one armature in {args.input}, found {len(armatures)}")
    arm_obj = armatures[0]
    if "smear_bone" not in arm_obj.data.bones:
        raise RuntimeError("Rig has no `smear_bone`; it was not produced by rig_character_blender.py")

    H = args.height if args.height is not None else skinned_body_height(arm_obj)
    print(f"[reauthor] input={args.input} H={H:.4f} actions={len(bpy.data.actions)}", flush=True)

    created = combat_anim_author.author_levy_moveset_v2(arm_obj, H)

    # Export ONLY the freshly authored actions; the base rig is never re-exported.
    for act in list(bpy.data.actions):
        if act.name not in created:
            bpy.data.actions.remove(act, do_unlink=True)
    with tempfile.TemporaryDirectory(prefix="vbreaker_reauthor_") as tmp:
        tmp_glb = pathlib.Path(tmp) / "new_clips.glb"
        export_rigged_glb(arm_obj, tmp_glb)
        added = append_animations(args.input.resolve(), tmp_glb, args.out.resolve(), created)
    print(f"[reauthor] wrote {len(added)} clips into {args.out}", flush=True)


if __name__ == "__main__":
    main()
