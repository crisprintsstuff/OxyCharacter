# 0023 — Pose a linked GNM Body and preserve its surface offline

**Proposed · 2026-12-27**

## Decision

Use the 64 control joints from Body v4.0. The reference is Google's
[NumPy Shape implementation](https://github.com/google/GNM/tree/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape)
with `without_helper_joints()`. The editor and CLI share the Rust evaluator.
The [optional workspace](0022-optional-gnm-workspace.md) stays off by default.
Only a linked Body with a complete control skeleton gets pose controls.
Heads and shape-only archives retain the previous workflow. Reject a partial
or malformed rig when loading a shape, before replacing the open character.

## Geometry

1. Decode the ordered joint names, parents, template pivots, identity basis,
   bone-aligned orientation matrices and collapsed skin weights. Check
   hierarchy, dimensions, finite values, right-handed frames and unit weight
   sums. Ignore the separate deformation helper arrays.
2. Evaluate the rest surface from identity and expression. Evaluate joint
   pivots including both eyes from the same identity coefficients alone.
   Translate both by the rest surface's floor offset before posing. A bent
   knee must not move the entire character back to the ground.
3. Use one auxiliary pivot per control and its authored world bind rotation.
   A control rotates at its pivot. Its matrix comes directly from the model,
   including for leaf joints. The skeleton overlay connects parent and child
   positions. Keep this rig private to the model so starter rig operations
   cannot regenerate orientations from joint directions or pose twice.
4. Apply bone-local XYZ degrees using the existing oxy-rig offset and forward
   kinematics routines. Skin in source vertex order with the posed transform
   times the inverse shaped bind transform. Preserve all nonzero influences.
   For vertices with more than four, store the complete list alongside the
   reduced weights and measure their positional difference. Recompute normals
   from the posed mesh before render splitting or export.

## Project and export

The immutable document snapshot holds the recipe, nonzero named rotations
and posed surface together. Only a nonempty Body pose writes .oxyc v4.
The new `gnm_pose` map stores local XYZ degrees separately from starter
pose offsets and shape presets. Version 3 loads with an empty map. Clearing
all rotations writes v3 again. Versions 1 and 2 keep their existing writers.
Readers predating v4 reject a posed file before dropping its rotations.

As in v3, the embedded .oxyb contains the evaluated surface and UVs. No rig
arrays, archive or model path are embedded. A disabled or unlinked session
can view, resave and export that surface. Relinking checks archive identity,
replays both shape and pose and verifies the surface before enabling edits.
The GLB bakes the pose. Editable skeleton export, 88-joint twist helpers,
pose limits, foot locking and inverse kinematics are separate work.

## Verification

See [the Body comparison](../TESTING.md#8-optional-gnm-workspace).
Check all 64 world positions and all indexed vertex and UV corners against
the reference, including combined rotations and non-neutral identity. Test
undo, disable, restart and relink. Inspect the posed GLB with the Khronos
validator and a second reader. Keep the model and derived files outside Git.
