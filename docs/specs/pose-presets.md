# Reusable pose presets

In the **Pose** workspace, set a built-in pose and adjust the joints. Use
**Save pose…** to give the result a name. The inspector switches to **Saved**
and shows the new preset. Choose it on a compatible character to replace
the current pose. Undo and redo change the whole pose in one step.

Saved poses are available after restarting and when switching projects.
You can remove a preset from its context menu. A project keeps the pose it
has already applied. To share a preset, copy its `.oxypose` file into the
other installation’s user `poses/` folder and restart the editor.

Presets store a built-in starting pose and bone-local rotations. Compatible
characters solve the starting pose for their own proportions. Expressions,
gaze, clothing and export settings remain independent.

## Finding and mirroring bones

The **Bone** picker filters by bone name. For imported avatars it also
matches readable labels such as **Left Upper Arm**. Type part of a name or
several words, then click a result or press Enter to choose the first match.
Selecting a bone also highlights it in the viewport.

**Mirror pose** swaps paired left and right rotations on the default rig
and on supported imported avatar rigs. It reflects center joints in place
and preserves unpaired side joints. The whole mirror is one undo step.
