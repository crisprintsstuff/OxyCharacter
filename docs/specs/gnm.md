# Optional GNM Shape workspace

**Window → GNM workspace** shows the workspace immediately. It starts off.
The preference lives in the user folder and persists independently of projects.
Enabling it leaves the current document intact.

Choose a local [v4.0 NPZ](https://huggingface.co/google/gnm-v4/tree/main/v4_0).
After the unsaved-changes prompt, a successful import opens a separate,
untitled character. Head and OpenXR Head are standalone models. Choose Body
(preview) for a connected character. Cancel or an invalid archive leaves
the previous character in place. File → New returns to the startup base.

Browse Identity and Expression by name. Enter a value or drag the slider.
Use **Edited only**, reset a channel or use **Reset shape** to clear both lists. Numbered
components can affect several features. OpenXR expressions use 0–1,
ordinary components use −3 to 3 and skeletal controls have per-bone ranges.

Use the group menu to narrow the list. Labels come from the model's
channel names. **Other** includes unrecognized names. Search works
within the group and each page shows up to 24 controls. **Vary identity**
randomizes up to eight identity controls in the selected group, including
those hidden by search or **Edited only**. It leaves expressions alone.
Undo restores the previous shape.

**Presets** saves both control lists to a new JSON file in the user
folder under `gnm-presets/`. Give each preset a unique name. The file
contains the model variant, archive fingerprint and named coefficients.
It contains no geometry or local path. Choose a name from the menu to
replace both lists in one undoable step. The same model must be linked.
An incompatible, corrupt or out-of-range preset leaves the character intact.

**Clay preview** gives the visible regions a uniform colour. It resets
on disable or document replacement and has no effect on saves or exports.
For standalone heads either frame command centres the current surface,
even if only the saved snapshot is available.

## Pose a linked Body

Open **Pose**, select a control and move the X, Y and Z sliders to rotate
it in local degrees. An asterisk marks a rotated control. **Show skeleton**
displays the hierarchy and highlights the selected joint. Use **Reset joint**
or **Reset pose** to clear rotations. Shape edits, variations and presets
keep the pose. Rotations are undoable. Head variants have no Pose tab.

Body uses 64 control joints. The optional 24 twist helpers are omitted, so
large twists can pinch the surface. Rotations have no anatomical constraints.
Static export bakes the result. For a scripted pose, pass a rotation once per
joint. Put `--report` immediately after the output path for JSON containing
world joint positions in metres and maximum four-weight reduction error.

```sh
oxy gnm export gnm_body.npz bent.glb --report --rotate right_elbow=60,0,0 --rotate left_arm=0,0,35
```

## Export a rig or facial blendshapes

**Export static GLB** saves the visible mesh. With the archive linked,
open **Export** and select either or both of the following options.

- **Include Body rig** keeps the 64 controls editable. The GLB opens
  posed and the shaped rest pose is its bind pose. Up to four influences
  per vertex are retained and normalized. For an exact snapshot with
  every source influence, use static export.
- **Blendshapes** lets you search the model's expression names. Check
  individual targets, including ones currently at zero, or use **Select
  edited** to replace the selection with the current nonzero expressions.
  The limit is 68. **All OpenXR** selects all 68 native channels on OpenXR
  Head. Body and standard Head keep their own signed components. **Clear**
  removes the selection without changing your expression.

Choose **Export editable GLB**. Identity and unselected expressions are
baked into the base. Each material region has the same ordered targets
and initial weights. Apply changes to all regions together. For a posed
Body with blendshapes, include the rig or reset the pose first. A Head
has no skeleton. These export choices reset when changing documents
or disabling the workspace. Save the project to keep editing the full recipe.

Use `oxy gnm info MODEL.npz --channels` to find exact expression names.
Repeat `--blendshape` for a subset or use `--openxr` for the OpenXR Head
set. Write to a new path each time.

```sh
oxy gnm export gnm_body.npz rig.glb --rigged --rotate right_elbow=60,0,0 --expression left_eye_region_000=0.65 --blendshape left_eye_region_000
oxy gnm export gnm_openxr_head.npz xr.glb --openxr
```

Check the initial expression in the receiving app. In Godot 4.7.2,
`GLTFDocument.generate_scene` can leave blendshape values at zero even
when `GLTFMesh.blend_weights` has the file's defaults. Apply those weights
to each corresponding mesh instance if needed.

## Save and recover

Saving embeds the evaluated surface and settings in an .oxyc v3 project
at rest. A posed Body requires v4 to preserve rotations. Reset pose before
saving a separate v3 copy if an older GNM editor needs to open it.
The project omits the model archive and its path.
Reopen, choose **Relink model…** and select the same file to resume editing.
A renamed file works. Changing the archive bytes, even by repacking it,
changes its fingerprint. An unsuccessful relink leaves the saved mesh intact.

Disabling the workspace releases the live model. Keep using Undo, Redo,
Save As and **Export static GLB** on the current snapshot. Disabling never
discards the controls or changes the project on disk. Re-enable and relink
to continue. Export to a new path. The GLB has separate meshes for populated
UV tiles and simple materials. Cornea geometry is included but masked out
in the viewport and GLB until transparent materials are supported.
Neither GLB mode includes skin textures or animation clips.
Starter presets, wardrobe, plugin execution and sculpt transfer are unavailable
on this base. See [ADR 0022](../adr/0022-optional-gnm-workspace.md).
