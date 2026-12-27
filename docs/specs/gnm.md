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
Use **Edited only**, reset a channel or reset both lists together. Numbered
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

Saving embeds the evaluated surface and settings in an .oxyc v3 project.
Older editors cannot open it. The project omits the model archive and its path.
Reopen, choose **Relink model…** and select the same file to resume editing.
A renamed file works. Changing the archive bytes, even by repacking it,
changes its fingerprint. An unsuccessful relink leaves the saved mesh intact.

Disabling the workspace releases the live model. Keep using Undo, Redo,
Save As and **Export static GLB** on the current snapshot. Disabling never
discards the controls or changes the project on disk. Re-enable and relink
to continue. Export to a new path. The GLB has separate meshes for populated
UV tiles and simple materials. Cornea geometry is included but masked out
in the viewport and GLB until transparent materials are supported.
The GLB has no skin textures, rig or animation.
Starter presets, wardrobe, plugin execution and sculpt transfer are unavailable
on this base. See [ADR 0022](../adr/0022-optional-gnm-workspace.md).
