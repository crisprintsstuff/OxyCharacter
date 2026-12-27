# 0024 — Export a linked GNM rig and selected facial blendshapes

**Proposed · 2026-12-27**

## Decision

Keep the [optional workspace](0022-optional-gnm-workspace.md) off by
default. A static GLB always uses the committed surface. Requesting a rig
or selecting expression names opts into reconstruction from the matching
local archive. Export options belong to the current session and clear on
disable or document replacement. They never change the recipe, history,
project version or offline recovery.

## Geometry and limits

1. Evaluate the current ground plane once. Bake identity and unselected
   expressions into the rest mesh. Zero only the selected coefficients
   and export their original position deltas and current default weights.
   Preserve source names and order on every populated tile, including
   targets that move no vertices there. Use the same seam map for
   positions, base normals, deltas and skin influences.
2. Reuse the [Body evaluator](0023-gnm-body.md) for identity-dependent
   joint positions and bone-aligned world frames. Invert the shaped rest
   transforms as affine matrices. Write local transforms for the current
   pose so skinning happens once, after morphing. Require the rig for
   editable expressions on a posed Body. A standalone Head has no rig.
3. Use the existing four-influence glTF skin. The editor and static export
   retain every weight. The CLI report measures the largest positional
   difference for the requested pose. Strong rotations can increase it.
4. Allow up to 68 expressions, enough for the full v4.0 OpenXR Head.
   Keep native signed components on the other models. Do not infer
   mappings between model families or starter expressions. Limit dense
   target storage after seam splitting to 64 MiB and the GLB to 96 MiB.
   Reject invalid requests before writing. Use the shared sparse writer
   and atomic new-file export.

## Verification

[Export checks](../TESTING.md#editable-gnm-export) compare GLB reader
results at the saved pose, at rest and with a changed expression. Check
importer behavior separately from file validity. Only synthetic fixtures
run in ordinary CI. Keep original models and resulting files outside Git.
