# Capture shape as a morph

In the Morph workspace, **Capture shape…** saves the current body shape as a
named slider under **Custom › Captured**. The slider starts at zero so
capturing leaves the character exactly as it was. From a fresh default
character, setting the slider to one reproduces the shape. Intermediate
values blend between the two. Pose, expression, look and wardrobe stay
independent.

The editor saves the slider to the local morph library. A saved project
embeds the target when its slider is in use, so another installation can
open that project without the library. The existing glTF blendshape export
can include captured morphs.

## Character authoring gaps

| Workflow | OxyCharacter today | Next gap |
|---|---|---|
| Body shaping and reuse | Live body and face sliders, rig refitting, sculpt round-trip | Save authored shapes as sliders in this change. Direct viewport region shaping remains open. |
| Clothing authoring | Built-in wardrobe, importable packages, fitting, skin weights and hide-under | Streamline importing a loose OBJ garment, reviewing its fit and saving it to the library. Add local controls for intersections and layering. |
| Pose authoring | Rig overlay, direct bone rotation, pose mirroring and project storage | Save and apply authored poses independently of projects. |
| Surface authoring | Procedural skin layers, eye controls and texture bake | Import and edit local detail layers such as makeup or scars. |
| Production export | Rigged glTF, facial blendshapes and material textures | Add LODs, texture atlases and engine presets under M7. |
